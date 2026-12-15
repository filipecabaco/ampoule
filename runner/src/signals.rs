//! Host signals for the guest.
//!
//! Signals cannot reach code running in wasm, so the runtime takes them on a dedicated thread and
//! writes them into ERTS's signal-dispatcher pipe (registered by the guest through
//! `ampoule_os.signal_fd`), as ERTS's own signal handler would on a native build. From there OTP
//! handles them as usual:
//!
//! - SIGTERM and SIGINT become the guest's SIGTERM: `init:stop()`, a clean shutdown of the release.
//!   A second one, or a VM still running after the stop timeout, ends the process at once.
//! - SIGQUIT becomes the guest's SIGQUIT: `erlang:halt()`.
//! - SIGWINCH and SIGCONT become the guest's, for prim_tty to redraw at the new window size and
//!   to put its terminal mode back after a stop (Ctrl+Z, `fg`). Only once the guest has asked
//!   about a terminal (tty.rs): an app on pipes never sees them. They never end the process.
//!
//! Before the guest has registered its pipe (early boot, or an engine without the import), a signal
//! ends the process immediately, as it did before the VM started.

use std::sync::Arc;
use std::time::Duration;

use crate::kernel::Kernel;

/// wasi-libc's signal numbers (Linux's), which ERTS was compiled with.
const GUEST_SIGQUIT: i32 = 3;
pub const GUEST_SIGTERM: i32 = 15;
const GUEST_SIGCONT: i32 = 18;
const GUEST_SIGWINCH: i32 = 28;

const HANDLED: [libc::c_int; 5] = [libc::SIGTERM, libc::SIGINT, libc::SIGQUIT, libc::SIGWINCH, libc::SIGCONT];

/// The guest's number for a signal that only informs the guest, never stops it.
fn advisory(sig: libc::c_int) -> Option<i32> {
    match sig {
        libc::SIGWINCH => Some(GUEST_SIGWINCH),
        libc::SIGCONT => Some(GUEST_SIGCONT),
        _ => None,
    }
}

/// The handled signals, blocked in the calling thread and so in every thread it starts afterwards:
/// call before the VM's threads exist, so only `spawn`'s thread receives them.
pub fn block() -> libc::sigset_t {
    let set = mask(&HANDLED);
    // A signal whose default is to be ignored is dropped even while blocked on macOS, so sigwait
    // would never see it: give these a handler, which never runs while they are blocked.
    for s in [libc::SIGWINCH, libc::SIGCONT] {
        // SAFETY: installs a handler that does nothing.
        unsafe { libc::signal(s, never as *const () as libc::sighandler_t) };
    }
    set
}

/// `sigs`, blocked in the calling thread and so in every thread it starts afterwards.
pub fn mask(sigs: &[libc::c_int]) -> libc::sigset_t {
    // SAFETY: sigset_t is plain data, initialised by sigemptyset before use. Raw libc: rustix
    // offers signal masks only in its unstable runtime module.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for &s in sigs {
            libc::sigaddset(&mut set, s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    }
}

extern "C" fn never(_: libc::c_int) {}

/// Start the thread that forwards `set`'s signals to the guest.
pub fn spawn(kernel: Arc<Kernel>, set: libc::sigset_t, stop_timeout: Duration) -> std::io::Result<()> {
    std::thread::Builder::new().name("beam-signals".into()).spawn(move || forward(&kernel, &set, stop_timeout))?;
    Ok(())
}

fn forward(k: &Kernel, set: &libc::sigset_t, stop_timeout: Duration) {
    let mut stopping = false;
    loop {
        let mut sig: libc::c_int = 0;
        // SAFETY: `set` was built by `block`; sigwait writes one int.
        if unsafe { libc::sigwait(set, &mut sig) } != 0 {
            continue;
        }
        if inform(k, sig) {
            continue;
        }
        let guest = if sig == libc::SIGQUIT { GUEST_SIGQUIT } else { GUEST_SIGTERM };
        if stopping || !deliver(k, guest) {
            exit(sig, "exiting");
        }
        if guest == GUEST_SIGTERM {
            stopping = true;
            std::thread::spawn(move || {
                std::thread::sleep(stop_timeout);
                exit(sig, &format!("still running {}s after it, exiting", stop_timeout.as_secs()));
            });
        }
    }
}

/// Pass on a signal that only informs the guest (SIGWINCH, SIGCONT), when it uses a terminal;
/// false for the others.
fn inform(k: &Kernel, sig: libc::c_int) -> bool {
    let Some(guest) = advisory(sig) else { return false };
    if crate::tty::used() {
        deliver(k, guest);
    }
    true
}

/// Write `guest_sig` to the guest's dispatcher pipe; false when there is none yet.
pub fn deliver(k: &Kernel, guest_sig: i32) -> bool {
    let Some(fd) = k.signal_pipe.get().and_then(|e| e.fd().ok()) else { return false };
    let bytes = guest_sig.to_le_bytes();
    rustix::io::write(fd, &bytes) == Ok(bytes.len())
}

fn exit(sig: libc::c_int, what: &str) -> ! {
    let name = match sig {
        libc::SIGTERM => "SIGTERM",
        libc::SIGINT => "SIGINT",
        libc::SIGQUIT => "SIGQUIT",
        _ => "signal",
    };
    eprintln!("ampoule: {name}: {what}");
    // exit(3), not a signal death, so the private /tmp is cleaned up (see main::private_tmp).
    std::process::exit(128 + sig)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Kind;

    #[test]
    fn window_size_changes_reach_a_guest_using_its_terminal_only() {
        let engine = wasmtime::Engine::new(&crate::engine::config(crate::engine::Mode::Startup)).unwrap();
        let memory = wasmtime::SharedMemory::new(&engine, wasmtime::MemoryType::shared(1, 1)).unwrap();
        let k = Kernel::new(crate::mem::Mem::new(memory), Vec::new(), Vec::new(), Vec::new(), Default::default());
        let (rx, tx) = rustix::pipe::pipe().unwrap();
        rustix::fs::fcntl_setfl(&rx, rustix::fs::OFlags::NONBLOCK).unwrap();
        let fd = k.insert(Kind::Pipe(tx)).unwrap();
        let _ = k.signal_pipe.set(k.get(fd).unwrap());
        let read = || {
            let mut b = [0u8; 4];
            rustix::io::read(&rx, &mut b).ok().map(|_| i32::from_le_bytes(b))
        };

        // Not advisory: left to the caller, which stops the guest.
        assert!(!inform(&k, libc::SIGTERM));
        if !crate::tty::used() {
            assert!(inform(&k, libc::SIGWINCH));
            assert_eq!(read(), None, "no terminal in use: nothing for the guest");
        }
        crate::tty::mark_used();
        assert!(inform(&k, libc::SIGWINCH));
        assert_eq!(read(), Some(GUEST_SIGWINCH));
        assert!(inform(&k, libc::SIGCONT));
        assert_eq!(read(), Some(GUEST_SIGCONT));
    }
}
