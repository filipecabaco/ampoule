//! Terminal modes for the guest: `ampoule_os.tcgetattr` and `ampoule_os.tcsetattr`.
//!
//! An app that draws a TUI (prim_tty's raw mode, `:shell.start_interactive({:noshell, :raw})`)
//! turns off the terminal's line editing and echo. Only the runtime's own stdin, stdout and stderr
//! qualify, and only when they are a terminal; anything else is ENOTTY, as on a pipe. The guest
//! sees Linux's `struct termios` (engine/ampoule-os/include/compat/termios.h): the flags in the
//! tables below are mapped to the host's values both ways; the host's other settings (speeds,
//! control modes but character size and parity, special characters with no Linux counterpart)
//! are never changed.
//!
//! The first change to a terminal records its mode before it; that mode is put back however the
//! process ends: exit(3) (a normal exit, a trap, a signal the runtime turns into an exit), or a
//! panic. Only SIGKILL and the like leave the terminal as the guest set it.

use std::os::fd::{BorrowedFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use rustix::termios::{ControlModes, InputModes, LocalModes, OptionalActions, OutputModes, SpecialCodeIndex, Termios};
use wasmtime::{Caller, Linker};

use crate::errno;
use crate::kernel::{Kernel, Kind};
use crate::mem::R;
use crate::Ctx;

/// The guest's struct termios: four u32 flag words, c_line, c_cc[32], then the two speeds.
const SIZE: u32 = 60;
const CC: u32 = 17;
const NCCS: usize = 32;
const ISPEED: u32 = 52;
const OSPEED: u32 = 56;
/// What cfgetispeed/cfgetospeed report; the host's speed is left alone.
const B38400: u32 = 0o17;

const INPUT: &[(u32, InputModes)] = &[
    (0o1, InputModes::IGNBRK),
    (0o2, InputModes::BRKINT),
    (0o4, InputModes::IGNPAR),
    (0o10, InputModes::PARMRK),
    (0o20, InputModes::INPCK),
    (0o40, InputModes::ISTRIP),
    (0o100, InputModes::INLCR),
    (0o200, InputModes::IGNCR),
    (0o400, InputModes::ICRNL),
    (0o2000, InputModes::IXON),
    (0o4000, InputModes::IXANY),
    (0o10000, InputModes::IXOFF),
    (0o20000, InputModes::IMAXBEL),
    (0o40000, InputModes::IUTF8),
];

const OUTPUT: &[(u32, OutputModes)] =
    &[(0o1, OutputModes::OPOST), (0o4, OutputModes::ONLCR), (0o10, OutputModes::OCRNL), (0o20, OutputModes::ONOCR), (0o40, OutputModes::ONLRET)];

const LOCAL: &[(u32, LocalModes)] = &[
    (0o1, LocalModes::ISIG),
    (0o2, LocalModes::ICANON),
    (0o10, LocalModes::ECHO),
    (0o20, LocalModes::ECHOE),
    (0o40, LocalModes::ECHOK),
    (0o100, LocalModes::ECHONL),
    (0o200, LocalModes::NOFLSH),
    (0o400, LocalModes::TOSTOP),
    (0o1000, LocalModes::ECHOCTL),
    (0o2000, LocalModes::ECHOPRT),
    (0o4000, LocalModes::ECHOKE),
    (0o100000, LocalModes::IEXTEN),
];

/// Character size (CSIZE) and parity: what cfmakeraw sets among the control modes.
const G_CSIZE: u32 = 0o60;
const G_PARENB: u32 = 0o400;
const SIZES: [(u32, ControlModes); 4] = [(0, ControlModes::CS5), (0o20, ControlModes::CS6), (0o40, ControlModes::CS7), (0o60, ControlModes::CS8)];

/// c_cc: the guest's index, the host's.
const SPECIAL: &[(usize, SpecialCodeIndex)] = &[
    (0, SpecialCodeIndex::VINTR),
    (1, SpecialCodeIndex::VQUIT),
    (2, SpecialCodeIndex::VERASE),
    (3, SpecialCodeIndex::VKILL),
    (4, SpecialCodeIndex::VEOF),
    (5, SpecialCodeIndex::VTIME),
    (6, SpecialCodeIndex::VMIN),
    (8, SpecialCodeIndex::VSTART),
    (9, SpecialCodeIndex::VSTOP),
    (10, SpecialCodeIndex::VSUSP),
    (11, SpecialCodeIndex::VEOL),
    (12, SpecialCodeIndex::VREPRINT),
    (13, SpecialCodeIndex::VDISCARD),
    (14, SpecialCodeIndex::VWERASE),
    (15, SpecialCodeIndex::VLNEXT),
    (16, SpecialCodeIndex::VEOL2),
];
const G_VTIME: usize = 5;
const G_VMIN: usize = 6;

/// A disabled special character: 0 on Linux (the guest's), 0xff on macOS.
#[cfg(target_os = "linux")]
const HOST_VDISABLE: u8 = 0;
#[cfg(not(target_os = "linux"))]
const HOST_VDISABLE: u8 = 0xff;

/// The guest's termios, as plain data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guest {
    pub iflag: u32,
    pub oflag: u32,
    pub cflag: u32,
    pub lflag: u32,
    pub cc: [u8; NCCS],
}

/// The host's mode as the guest sees it.
pub fn to_guest(t: &Termios) -> Guest {
    let iflag = bits(INPUT, |h| t.input_modes.contains(h));
    let oflag = bits(OUTPUT, |h| t.output_modes.contains(h));
    let lflag = bits(LOCAL, |h| t.local_modes.contains(h));
    let size = t.control_modes & ControlModes::CSIZE;
    let mut cflag = SIZES.iter().find(|(_, h)| *h == size).map_or(0o60, |(g, _)| *g);
    if t.control_modes.contains(ControlModes::PARENB) {
        cflag |= G_PARENB;
    }
    let mut cc = [0u8; NCCS];
    for (g, h) in SPECIAL {
        let v = t.special_codes[*h];
        cc[*g] = if *g != G_VMIN && *g != G_VTIME && v == HOST_VDISABLE { 0 } else { v };
    }
    Guest { iflag, oflag, cflag, lflag, cc }
}

/// The guest bits of the host flags `has` reports set.
fn bits<F: Copy>(pairs: &[(u32, F)], has: impl Fn(F) -> bool) -> u32 {
    pairs.iter().filter(|(_, h)| has(*h)).fold(0, |acc, (g, _)| acc | g)
}

/// `host` with the guest's settings applied; everything the guest cannot express stays.
pub fn apply(host: &Termios, g: &Guest) -> Termios {
    let mut t = host.clone();
    for (bit, h) in INPUT {
        t.input_modes.set(*h, g.iflag & bit != 0);
    }
    for (bit, h) in OUTPUT {
        t.output_modes.set(*h, g.oflag & bit != 0);
    }
    for (bit, h) in LOCAL {
        t.local_modes.set(*h, g.lflag & bit != 0);
    }
    let size = SIZES.iter().find(|(s, _)| *s == g.cflag & G_CSIZE).map_or(ControlModes::CS8, |(_, h)| *h);
    t.control_modes = (t.control_modes - ControlModes::CSIZE) | size;
    t.control_modes.set(ControlModes::PARENB, g.cflag & G_PARENB != 0);
    for (gi, h) in SPECIAL {
        let v = g.cc[*gi];
        t.special_codes[*h] = if *gi != G_VMIN && *gi != G_VTIME && v == 0 { HOST_VDISABLE } else { v };
    }
    t
}

/// Whether two host modes agree on everything the guest can set.
fn same(a: &Termios, b: &Termios) -> bool {
    a.input_modes == b.input_modes
        && a.output_modes == b.output_modes
        && a.local_modes == b.local_modes
        && a.control_modes == b.control_modes
        && SPECIAL.iter().all(|(_, h)| a.special_codes[*h] == b.special_codes[*h])
}

/// Set once the guest has asked about a terminal: only then do window-size and continue signals
/// go to it (signals.rs).
static USED: AtomicBool = AtomicBool::new(false);

pub fn used() -> bool {
    USED.load(Ordering::Relaxed)
}

#[cfg(test)]
pub fn mark_used() {
    USED.store(true, Ordering::Relaxed);
}

/// The host fd behind a guest fd, if it is the runtime's own stdin/stdout/stderr and a terminal.
fn terminal(k: &Kernel, fd: i32) -> R<RawFd> {
    let e = k.get(fd)?;
    let Kind::Stdio(raw) = e.kind else { return Err(errno::NOTTY) };
    // SAFETY: the runtime's own stdio stays open for the life of the process.
    let host = unsafe { BorrowedFd::borrow_raw(raw) };
    if !rustix::termios::isatty(host) {
        return Err(errno::NOTTY);
    }
    USED.store(true, Ordering::Relaxed);
    Ok(raw)
}

fn get(k: &Kernel, fd: i32, out: u32) -> R<()> {
    let raw = terminal(k, fd)?;
    // SAFETY: as in `terminal`.
    let t = rustix::termios::tcgetattr(unsafe { BorrowedFd::borrow_raw(raw) }).map_err(errno::rx)?;
    k.mem.write(out, &encode(&to_guest(&t)))
}

fn set(k: &Kernel, fd: i32, action: i32, from: u32) -> R<()> {
    let action = match action {
        0 => OptionalActions::Now,
        1 => OptionalActions::Drain,
        2 => OptionalActions::Flush,
        _ => return Err(errno::INVAL),
    };
    let raw = terminal(k, fd)?;
    let g = decode(&k.mem.read(from, SIZE)?);
    set_host(raw, action, &g)
}

fn set_host(raw: RawFd, action: OptionalActions, g: &Guest) -> R<()> {
    // SAFETY: the caller's fd, a stdio fd that stays open.
    let fd = unsafe { BorrowedFd::borrow_raw(raw) };
    let now = rustix::termios::tcgetattr(fd).map_err(errno::rx)?;
    let want = apply(&now, g);
    // Nothing to change (ERTS sets the mode it read at boot again when it exits): no call, so an
    // app in a background job is not stopped by SIGTTOU for it.
    if same(&now, &want) {
        return Ok(());
    }
    remember(raw, &now);
    rustix::termios::tcsetattr(fd, action, &want).map_err(errno::rx)
}

/// The modes terminals had before the guest first changed them, by device, in the order recorded.
static SAVED: Mutex<Vec<(u64, RawFd, Termios)>> = Mutex::new(Vec::new());

// st_rdev is i32 on macOS and u64 on Linux, so the cast is needed on one of them.
#[allow(clippy::unnecessary_cast)]
fn device(fd: RawFd) -> u64 {
    // SAFETY: as in `set_host`.
    rustix::fs::fstat(unsafe { BorrowedFd::borrow_raw(fd) }).map(|st| st.st_rdev as u64).unwrap_or(fd as u64)
}

fn remember(raw: RawFd, before: &Termios) {
    let dev = device(raw);
    let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if saved.iter().any(|(d, _, _)| *d == dev) {
        return;
    }
    saved.push((dev, raw, before.clone()));
    drop(saved);
    static HOOKS: Once = Once::new();
    HOOKS.call_once(|| {
        // SAFETY: registers a plain `extern "C" fn` that only touches statics.
        unsafe { libc::atexit(restore_at_exit) };
        // The release build aborts on a panic, which skips atexit.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
    });
}

extern "C" fn restore_at_exit() {
    restore();
}

/// Put every terminal the guest changed back the way it was.
pub fn restore() {
    // Held only to record a mode, which neither panics nor exits.
    let saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if saved.is_empty() {
        return;
    }
    // A background job restoring its terminal would be stopped by SIGTTOU at exit.
    // SAFETY: changing a disposition while exiting; nothing else in the runtime uses SIGTTOU.
    unsafe { libc::signal(libc::SIGTTOU, libc::SIG_IGN) };
    // Latest first: one terminal can be reached under two devices (the pty and /dev/tty), and the
    // mode recorded under the second is already the guest's. The first recorded is the original.
    for (_, raw, t) in saved.iter().rev() {
        // SAFETY: as in `set_host`.
        let _ = rustix::termios::tcsetattr(unsafe { BorrowedFd::borrow_raw(*raw) }, OptionalActions::Now, t);
    }
}

fn encode(g: &Guest) -> [u8; SIZE as usize] {
    let mut b = [0u8; SIZE as usize];
    for (i, v) in [g.iflag, g.oflag, g.cflag, g.lflag].into_iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    b[CC as usize..CC as usize + NCCS].copy_from_slice(&g.cc);
    b[ISPEED as usize..ISPEED as usize + 4].copy_from_slice(&B38400.to_le_bytes());
    b[OSPEED as usize..OSPEED as usize + 4].copy_from_slice(&B38400.to_le_bytes());
    b
}

fn decode(b: &[u8]) -> Guest {
    let word = |i: usize| u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
    let mut cc = [0u8; NCCS];
    cc.copy_from_slice(&b[CC as usize..CC as usize + NCCS]);
    Guest { iflag: word(0), oflag: word(1), cflag: word(2), lflag: word(3), cc }
}

pub fn add(linker: &mut Linker<Ctx>) -> anyhow::Result<()> {
    let m = "ampoule_os";
    linker.func_wrap(m, "tcgetattr", |c: Caller<'_, Ctx>, fd: i32, out: i32| -> i32 {
        let k = crate::k(&c);
        crate::net::ret(get(k, fd, out as u32).map(|()| 0))
    })?;
    linker.func_wrap(m, "tcsetattr", |c: Caller<'_, Ctx>, fd: i32, action: i32, from: i32| -> i32 {
        let k = crate::k(&c);
        crate::net::ret(set(k, fd, action, from as u32).map(|()| 0))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::{Mode, OFlags};
    use rustix::pty::OpenptFlags;
    use std::os::fd::{AsRawFd, OwnedFd};

    /// The tests that record modes in SAVED, which `restore` replays in full, one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn pty() -> (OwnedFd, OwnedFd) {
        let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        rustix::pty::grantpt(&master).unwrap();
        rustix::pty::unlockpt(&master).unwrap();
        let name = rustix::pty::ptsname(&master, Vec::new()).unwrap();
        let terminal = rustix::fs::open(name, OFlags::RDWR | OFlags::NOCTTY, Mode::empty()).unwrap();
        (master, terminal)
    }

    fn kernel() -> Kernel {
        let engine = wasmtime::Engine::new(&crate::engine::config(crate::engine::Mode::Startup)).unwrap();
        let memory = wasmtime::SharedMemory::new(&engine, wasmtime::MemoryType::shared(1, 1)).unwrap();
        Kernel::new(crate::mem::Mem::new(memory), Vec::new(), Vec::new(), Vec::new(), Default::default())
    }

    #[test]
    fn a_fresh_terminal_reads_as_linux_canonical_mode() {
        let (_master, terminal) = pty();
        let g = to_guest(&rustix::termios::tcgetattr(&terminal).unwrap());
        // ICANON, ECHO, ISIG and IEXTEN, with Linux's numbers whatever the host's.
        assert_eq!(g.lflag & 0o100013, 0o100013);
        assert_eq!(g.iflag & 0o400, 0o400, "ICRNL");
        assert_eq!(g.oflag & 0o5, 0o5, "OPOST|ONLCR");
        assert_eq!(g.cc[0], 3, "VINTR is ^C");
    }

    #[test]
    fn raw_mode_round_trips_through_the_guest_layout() {
        let (_master, terminal) = pty();
        let before = rustix::termios::tcgetattr(&terminal).unwrap();
        let mut g = decode(&encode(&to_guest(&before)));
        // What prim_tty's tty_init does for raw input.
        g.iflag &= !(0o40 | 0o400);
        g.lflag &= !(0o2 | 0o10);
        g.oflag &= !0o1;
        g.cc[G_VMIN] = 1;
        g.cc[G_VTIME] = 0;
        g.cc[0] = 0; // VINTR disabled
        let host = apply(&before, &g);
        assert!(!host.local_modes.intersects(LocalModes::ICANON | LocalModes::ECHO));
        assert!(host.local_modes.contains(LocalModes::ISIG), "untouched flags stay");
        assert!(!host.input_modes.contains(InputModes::ICRNL));
        assert!(!host.output_modes.contains(OutputModes::OPOST));
        assert_eq!(host.special_codes[SpecialCodeIndex::VINTR], HOST_VDISABLE);
        assert_eq!(host.special_codes[SpecialCodeIndex::VMIN], 1);
        // Speeds and the rest of the control modes are the host's.
        assert_eq!(host.control_modes - ControlModes::CSIZE - ControlModes::PARENB, before.control_modes - ControlModes::CSIZE - ControlModes::PARENB);
        assert_eq!(host.input_speed(), before.input_speed());
        assert_eq!(to_guest(&host), g);
    }

    #[test]
    fn only_the_runtimes_own_terminal_can_be_set() {
        let k = kernel();
        let (_master, opened) = pty();
        let file = k.insert(Kind::File { fd: opened, ro: false }).unwrap();
        assert_eq!(terminal(&k, file).unwrap_err(), errno::NOTTY, "a terminal the guest opened itself");
        let pipe = rustix::pipe::pipe().unwrap().0;
        let pipe = k.insert(Kind::Pipe(pipe)).unwrap();
        assert_eq!(terminal(&k, pipe).unwrap_err(), errno::NOTTY);
        assert_eq!(set(&k, file, 9, 0).unwrap_err(), errno::INVAL);
    }

    #[test]
    fn a_terminal_recorded_under_two_devices_gets_its_first_mode_back() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (_master, terminal) = pty();
        let raw = terminal.as_raw_fd();
        let original = rustix::termios::tcgetattr(&terminal).unwrap();
        let mut g = to_guest(&original);
        g.lflag &= !(0o2 | 0o10);
        let changed = apply(&original, &g);
        rustix::termios::tcsetattr(&terminal, OptionalActions::Now, &changed).unwrap();
        // As when stdin is /dev/tty and stdout the pty: the second record holds the guest's mode.
        SAVED.lock().unwrap().extend([(u64::MAX - 1, raw, original.clone()), (u64::MAX, raw, changed)]);

        restore();
        let after = rustix::termios::tcgetattr(&terminal).unwrap();
        assert_eq!(to_guest(&after), to_guest(&original));
        SAVED.lock().unwrap().retain(|(_, r, _)| *r != raw);
    }

    #[test]
    fn stdio_on_a_terminal_is_set_and_restored() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let k = kernel();
        let (_master, terminal) = pty();
        let raw = terminal.as_raw_fd();
        let fd = k.insert(Kind::Stdio(raw)).unwrap();
        let before = rustix::termios::tcgetattr(&terminal).unwrap();

        get(&k, fd, 0).unwrap();
        assert!(used());
        let mut g = decode(&k.mem.read(0, SIZE).unwrap());
        g.lflag &= !(0o2 | 0o10);
        k.mem.write(0, &encode(&g)).unwrap();
        set(&k, fd, 0, 0).unwrap();
        let raw_mode = rustix::termios::tcgetattr(&terminal).unwrap();
        assert!(!raw_mode.local_modes.intersects(LocalModes::ICANON | LocalModes::ECHO));

        // A second change does not replace the mode recorded before the first.
        g.lflag &= !0o1;
        k.mem.write(0, &encode(&g)).unwrap();
        set(&k, fd, 0, 0).unwrap();

        restore();
        let after = rustix::termios::tcgetattr(&terminal).unwrap();
        // macOS sets PENDIN itself on going back to canonical mode.
        assert_eq!(after.local_modes - LocalModes::PENDIN, before.local_modes - LocalModes::PENDIN);
        assert_eq!(to_guest(&after), to_guest(&before));
        SAVED.lock().unwrap().retain(|(_, r, _)| *r != raw);
    }
}
