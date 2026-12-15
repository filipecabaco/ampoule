//! The run's private directory on the host, `$TMPDIR/ampoule-<pid>-<random>` (or another base when
//! the app can write the system temp directory, see `create`). It is made fresh
//! for each run (it must not exist yet), mode 0700, and is checked to be owned by the user running
//! ampoule before anything is put in it. In it:
//!
//! - `tmp/`: the guest's /tmp, unless `--tmp` names another directory.
//! - `rt/`: the runtime's own files, which the guest sees read-only at /tmp/.ampoule: the overlay
//!   config, inetrc, /etc/hosts' source, crypto.beam and the programs extracted from priv/ (see
//!   `shipped`). Each is created new, never through an existing name.
//! - `lock`: held for the life of the process.
//!
//! `tmp/` and `rt/` are siblings, so nothing the app does in /tmp reaches the runtime's files,
//! whatever name it uses. The directory is removed at exit unless the VM left a crash dump in
//! `tmp/`; one left by a runtime that was killed is removed by the next run (`sweep`).

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};

use crate::hostfs::{within, Id};

/// Where a run's files go on the host.
pub struct RunDir {
    /// The guest's /tmp.
    pub tmp: PathBuf,
    /// The guest's /tmp/.ampoule: the runtime's files, read-only to the guest.
    pub rt: PathBuf,
}

const PREFIX: &str = "ampoule-";
static OWNED: OnceLock<PathBuf> = OnceLock::new();
static LOCK: OnceLock<std::fs::File> = OnceLock::new();

/// Make the run's directory, in the first of the system temp directory, `$XDG_RUNTIME_DIR` and
/// `~/.cache/ampoule/run` that is not inside one of `writable`, the host directories the app can
/// write (an app run from /tmp with `$PWD` mounted, say): its files must be out of the app's reach.
/// `tmp` is `--tmp`, kept as is.
pub fn create(tmp: Option<&Path>, writable: &[&Path]) -> Result<RunDir> {
    let base = base(writable);
    sweep(&base);
    let dir = fresh(&base)?;
    // Locked before it has the name `sweep` looks for, so no other run ever sees it unlocked.
    let lock = new_file(&dir.join("lock.new"))?;
    lock.try_lock().context("locking the run directory")?;
    std::fs::rename(dir.join("lock.new"), dir.join("lock"))?;
    // Held, never released, for the life of the process: the kernel drops it however it ends.
    let _ = LOCK.set(lock);
    if OWNED.set(dir.clone()).is_ok() {
        // Every way the guest ends the process (proc_exit, a trap, a raised signal) goes
        // through exit(3), so this runs whichever thread ends it.
        // SAFETY: registers a plain `extern "C" fn` that only touches statics set before it.
        unsafe { libc::atexit(remove_owned) };
    }
    let rt = dir.join("rt");
    std::fs::DirBuilder::new().mode(0o700).create(&rt)?;
    let tmp = match tmp {
        Some(t) => {
            std::fs::create_dir_all(t)?;
            t.canonicalize()?
        },
        None => {
            let t = dir.join("tmp");
            std::fs::DirBuilder::new().mode(0o700).create(&t)?;
            t
        },
    };
    Ok(RunDir { tmp, rt })
}

/// Where the run's directory goes (see `create`). When every candidate is inside a writable mount,
/// the system temp directory, which `check_mounts` then refuses with what to do instead.
fn base(writable: &[&Path]) -> PathBuf {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir());
    let home_cache = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/ampoule/run"));
    pick(&[Some(std::env::temp_dir()), runtime_dir, home_cache].into_iter().flatten().collect::<Vec<_>>(), writable)
}

/// The first of `candidates` (the first is the fallback) outside every one of `writable`, made if
/// it does not exist yet.
fn pick(candidates: &[PathBuf], writable: &[&Path]) -> PathBuf {
    let roots: Vec<Id> = writable.iter().filter_map(|p| Id::of_path(p)).collect();
    candidates
        .iter()
        .find(|c| !within(c, &roots) && (c.is_dir() || std::fs::DirBuilder::new().recursive(true).mode(0o700).create(c).is_ok()))
        .unwrap_or(&candidates[0])
        .clone()
}

/// A new directory in `base` that nobody else can have prepared: a name with a random part, which
/// must not exist yet, then checked to be a directory of ours that nobody else can write.
fn fresh(base: &Path) -> Result<PathBuf> {
    let pid = std::process::id();
    for _ in 0..16 {
        let dir = base.join(format!("{PREFIX}{pid}-{:08x}", random() as u32));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                check_private(&dir)?;
                return Ok(dir.canonicalize()?);
            },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("creating {}", dir.display())),
        }
    }
    bail!("no private directory could be made in {}", base.display())
}

fn random() -> u64 {
    use std::hash::BuildHasher;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    // RandomState is seeded from the OS's random source.
    std::collections::hash_map::RandomState::new().hash_one(nanos)
}

/// `dir` is a directory (not a symlink to one) owned by this user, that only this user can use.
fn check_private(dir: &Path) -> Result<()> {
    let m = std::fs::symlink_metadata(dir)?;
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    if !m.is_dir() || m.uid() != me || m.mode() & 0o077 != 0 {
        bail!("{} is not a private directory of this user's", dir.display());
    }
    Ok(())
}

fn new_file(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(path)
}

/// Write a new file of the runtime's: refused if anything, a symlink included, has its name.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    new_file(path).and_then(|mut f| f.write_all(bytes)).with_context(|| format!("writing {}", path.display()))
}

extern "C" fn remove_owned() {
    if let Some(dir) = OWNED.get() {
        if let Some(dump) = remove_unless_crashed(dir) {
            eprintln!("ampoule: crash dump kept at {}", dump.display());
        }
    }
}

/// Remove a run's directory unless the VM left a crash dump in it; returns the dump's path then.
/// (`erl_crash.dump` at the top is where runtimes before `tmp/` and `rt/` left it.)
fn remove_unless_crashed(dir: &Path) -> Option<PathBuf> {
    if let Some(dump) = [dir.join("tmp/erl_crash.dump"), dir.join("erl_crash.dump")].into_iter().find(|d| d.symlink_metadata().is_ok()) {
        return Some(dump);
    }
    let _ = std::fs::remove_dir_all(dir);
    None
}

/// Remove the directories of runs that died without exiting (killed by a signal): this user's,
/// whose lock nobody holds. The lock, not the pid, decides, because pids are per PID namespace.
fn sweep(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    // SAFETY: geteuid has no preconditions.
    let me = unsafe { libc::geteuid() };
    for e in entries.flatten() {
        let name = e.file_name();
        let ours = name.to_str().and_then(|n| n.strip_prefix(PREFIX)).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        let dir = e.path();
        if !ours || !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && m.uid() == me) {
            continue;
        }
        // `.ampoule/lock` is where runtimes before this layout kept it.
        let open = |p: PathBuf| std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(p);
        let Ok(lock) = open(dir.join("lock")).or_else(|_| open(dir.join(".ampoule/lock"))) else { continue };
        if lock.try_lock().is_ok() {
            remove_unless_crashed(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::TestDir;

    #[test]
    fn a_run_directory_is_new_and_private() {
        let t = TestDir::new("rundir-fresh");
        let (a, b) = (fresh(&t.0).unwrap(), fresh(&t.0).unwrap());
        assert_ne!(a, b);
        let m = std::fs::symlink_metadata(&a).unwrap();
        assert!(m.is_dir() && m.mode() & 0o777 == 0o700);
    }

    #[test]
    fn the_run_directory_goes_where_the_app_cannot_write() {
        let t = TestDir::new("rundir-base");
        let (system, other) = (t.0.join("system"), t.0.join("home/.cache/ampoule/run"));
        std::fs::create_dir(&system).unwrap();
        let candidates = [system.clone(), other.clone()];
        assert_eq!(pick(&candidates, &[]), system);
        // An app run from the system temp directory with $PWD mounted read-write.
        assert_eq!(pick(&candidates, &[&system]), other);
        assert!(other.is_dir());
        // Nowhere else to go: the system one, which check_mounts refuses.
        assert_eq!(pick(&candidates, &[&t.0]), system);
    }

    #[test]
    fn a_directory_others_can_use_is_not_private() {
        let t = TestDir::new("rundir-shared");
        let dir = t.0.join("d");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(check_private(&dir).is_ok());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert!(check_private(&dir).is_err());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&dir, t.0.join("link")).unwrap();
        assert!(check_private(&t.0.join("link")).is_err());
    }

    #[test]
    fn runtime_files_are_never_written_through_an_existing_name() {
        let t = TestDir::new("rundir-new");
        let victim = t.0.join("victim");
        std::fs::write(&victim, b"mine").unwrap();
        std::os::unix::fs::symlink(&victim, t.0.join("inetrc")).unwrap();
        assert!(write_new(&t.0.join("inetrc"), b"theirs").is_err());
        assert!(write_new(&victim, b"theirs").is_err());
        assert_eq!(std::fs::read(&victim).unwrap(), b"mine");
        write_new(&t.0.join("fresh"), b"ok").unwrap();
        assert_eq!(std::fs::read(t.0.join("fresh")).unwrap(), b"ok");
    }

    #[test]
    fn the_sweep_removes_unlocked_runs_but_keeps_crash_dumps_and_live_runs() {
        let t = TestDir::new("rundir-sweep");
        let run = |name: &str| {
            let d = t.0.join(name);
            std::fs::create_dir_all(d.join("tmp")).unwrap();
            std::fs::write(d.join("lock"), b"").unwrap();
            d
        };
        let (dead, crashed, live, other) = (run("ampoule-1-aa"), run("ampoule-2-bb"), run("ampoule-3-cc"), run("ampoule-test-x"));
        std::fs::write(crashed.join("tmp/erl_crash.dump"), b"dump").unwrap();
        let held = std::fs::OpenOptions::new().write(true).open(live.join("lock")).unwrap();
        held.lock().unwrap();
        // The layout before rt/ and tmp/.
        let old = t.0.join("ampoule-4");
        std::fs::create_dir_all(old.join(".ampoule")).unwrap();
        std::fs::write(old.join(".ampoule/lock"), b"").unwrap();
        sweep(&t.0);
        assert!(!dead.exists() && !old.exists());
        assert!(crashed.exists() && live.exists() && other.exists());
    }
}
