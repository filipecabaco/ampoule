//! Host-backed paths, resolved without leaving the guest's namespace.
//!
//! Each host mount is opened once, when the runtime starts (`Root`): a directory is held open, a
//! file by its open parent directory and its name. A guest path inside a mount is walked one
//! component at a time from that directory with `openat(O_NOFOLLOW)`, never from the mount's host
//! path again, so nothing renamed or replaced on the host afterwards changes what a mount is. A
//! symlink met on the way is read and resolved as a *guest* path (an absolute target is relative to
//! the guest's "/", a relative one to the link's guest directory), so a link to "/" in /tmp means
//! the guest's root, never the host's. The result is an open parent directory plus the final name,
//! and every operation on it is an `*at()` call that does not follow a final symlink. Holding a
//! directory fd at each step also means a component swapped for a symlink mid-walk is seen as a
//! link, not followed.

use std::ffi::CString;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use rustix::fs::{AtFlags, FileType, Mode, OFlags};

use crate::errno;
use crate::mem::R;

/// A host mount's root, opened when the runtime starts.
pub enum Root {
    /// A directory, held open.
    Dir(OwnedFd),
    /// A file: its directory, held open, and its name there, never followed if it is a symlink.
    File { parent: OwnedFd, name: CString },
}

impl Root {
    /// Open the host path `path`, chosen by the user or the runtime. Symlinks in it are followed
    /// now, once; the file or directory found is the one the mount means from then on.
    pub fn open(path: &Path) -> std::io::Result<Root> {
        let real = path.canonicalize()?;
        if real.is_dir() {
            return Ok(Root::Dir(open_trusted(&real, OFlags::DIRECTORY)?));
        }
        let (Some(parent), Some(name)) = (real.parent(), real.file_name()) else { return Err(std::io::ErrorKind::NotFound.into()) };
        let name = CString::new(name.as_bytes())?;
        let parent = open_trusted(parent, OFlags::DIRECTORY)?;
        rustix::fs::statat(&parent, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(Root::File { parent, name })
    }

    /// The device and inode of the mount's directory or file.
    pub fn id(&self) -> R<Id> {
        let st = match self {
            Root::Dir(fd) => rustix::fs::fstat(fd),
            Root::File { parent, name } => rustix::fs::statat(parent, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW),
        }
        .map_err(errno::rx)?;
        Ok(Id::of_stat(&st))
    }
}

fn open_trusted(path: &Path, flags: OFlags) -> std::io::Result<OwnedFd> {
    Ok(rustix::fs::open(path, OFlags::RDONLY | OFlags::CLOEXEC | flags, Mode::empty())?)
}

/// A file's identity on the host: its device and inode. Two paths name the same file when their
/// identities match, however differently they are spelled (case, Unicode normalization, links).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id {
    dev: u64,
    ino: u64,
}

impl Id {
    // The field types differ between macOS and Linux: no-op casts on one, needed on the other.
    #[allow(clippy::unnecessary_cast)]
    pub fn of_stat(st: &rustix::fs::Stat) -> Id {
        Id { dev: st.st_dev as u64, ino: st.st_ino as u64 }
    }

    /// The identity of the file at `p`, following symlinks.
    pub fn of_path(p: &Path) -> Option<Id> {
        std::fs::metadata(p).ok().map(|m| Id { dev: m.dev(), ino: m.ino() })
    }
}

/// Whether `p`, or a directory it lies in, is one of `roots`: `p` with symlinks resolved as far as it
/// exists, compared by identity, not by spelling.
pub fn within(p: &Path, roots: &[Id]) -> bool {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let p = resolved(&p);
    p.ancestors().any(|a| Id::of_path(a).is_some_and(|id| roots.contains(&id)))
}

/// `p` with symlinks resolved in the part of it that exists.
pub fn resolved(p: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut at = p;
    loop {
        if let Ok(real) = at.canonicalize() {
            return missing.iter().rev().fold(real, |path, name| path.join(name));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                at = parent;
            },
            _ => return p.to_path_buf(),
        }
    }
}

/// Changes to names in host mounts (rename, link, symlink, unlink, rmdir) take this lock shared;
/// binding or connecting a unix socket by host path takes it exclusively. macOS has no way to reach
/// a socket file from an open directory without the kernel resolving the final name again, so the
/// name is checked and then used by path: holding the lock between the two means no guest call can
/// rename or replace anything in between. (On Linux the socket is reached through an `O_PATH` fd
/// and the exclusive side is never taken.)
static NAMESPACE: RwLock<()> = RwLock::new(());

/// Held while the guest changes a name in a host mount.
pub fn changing() -> RwLockReadGuard<'static, ()> {
    NAMESPACE.read().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Held while a unix socket is bound or connected by host path: no name changes meanwhile.
pub fn settled() -> RwLockWriteGuard<'static, ()> {
    NAMESPACE.write().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How many symlinks one lookup may pass through (Linux's MAXSYMLINKS).
pub const MAX_HOPS: usize = 40;

/// A host object named by a guest path: its parent directory and its name in it.
pub struct HostNode {
    pub dir: OwnedFd,
    pub name: CString,
    /// The mount refuses writes, creation and removal.
    pub ro: bool,
    /// The node is a mount point itself: it can be used but not removed, renamed or replaced, and
    /// its permissions and times are not the guest's to change.
    pub mount_root: bool,
    /// The guest path after resolving symlinks.
    pub guest: String,
}

/// One step of a walk: done, or a symlink to resolve from a new guest path.
pub enum Walk {
    Node(HostNode),
    Redirect(String),
}

fn cstr(s: &[u8]) -> R<CString> {
    CString::new(s).map_err(|_| errno::INVAL)
}

fn open_dir_at(dir: impl AsFd, name: &CString) -> R<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    rustix::fs::openat(dir, name.as_c_str(), flags, Mode::empty()).map_err(errno::rx)
}

/// A second fd for a held directory, for a node to own.
fn dup(fd: BorrowedFd<'_>) -> R<OwnedFd> {
    rustix::io::fcntl_dupfd_cloexec(fd, 0).map_err(errno::rx)
}

/// Is `name` in `dir` a symlink (not following it)?
fn is_symlink_at(dir: impl AsFd, name: &CString) -> R<bool> {
    let st = rustix::fs::statat(dir, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW).map_err(errno::rx)?;
    Ok(FileType::from_raw_mode(st.st_mode as _) == FileType::Symlink)
}

pub fn readlink_at(dir: impl AsFd, name: &CString) -> R<Vec<u8>> {
    Ok(rustix::fs::readlinkat(dir, name.as_c_str(), Vec::new()).map_err(errno::rx)?.into_bytes())
}

/// Where a symlink found at guest directory `dir_guest` with target `target` points, plus the
/// components still to walk after it.
fn redirect(dir_guest: &str, target: &[u8], rest: &[&str]) -> R<String> {
    let target = std::str::from_utf8(target).map_err(|_| errno::INVAL)?;
    let base = if target.starts_with('/') { target.to_string() } else { format!("{dir_guest}/{target}") };
    let mut path = base;
    for c in rest {
        path.push('/');
        path.push_str(c);
    }
    Ok(crate::kernel::normalize(&path))
}

/// Walk `rel` (a normalized path relative to the mount, "" for the mount itself) beneath the mount
/// root `root`, mounted at `mount_guest`. `follow` resolves a symlink in the last component too.
pub fn walk(root: &Root, mount_guest: &str, rel: &str, ro: bool, follow: bool) -> R<Walk> {
    let join = |parts: &[&str]| -> String {
        let mut g = mount_guest.trim_end_matches('/').to_string();
        for p in parts {
            g.push('/');
            g.push_str(p);
        }
        if g.is_empty() {
            "/".into()
        } else {
            g
        }
    };
    let top = match root {
        Root::Dir(fd) => fd.as_fd(),
        Root::File { parent, name } if rel.is_empty() => {
            return Ok(Walk::Node(HostNode { dir: dup(parent.as_fd())?, name: name.clone(), ro, mount_root: true, guest: join(&[]) }));
        },
        Root::File { .. } => return Err(errno::NOTDIR),
    };
    if rel.is_empty() {
        // A directory mount point itself is "." in it.
        return Ok(Walk::Node(HostNode { dir: dup(top)?, name: cstr(b".")?, ro, mount_root: true, guest: join(&[]) }));
    }
    let parts: Vec<&str> = rel.split('/').collect();
    // None while still at the mount's own directory, which stays the mount's.
    let mut dir: Option<OwnedFd> = None;
    for (i, part) in parts.iter().enumerate() {
        let name = cstr(part.as_bytes())?;
        let at = dir.as_ref().map_or(top, |d| d.as_fd());
        let last = i + 1 == parts.len();
        if last {
            if follow {
                if let Ok(true) = is_symlink_at(at, &name) {
                    let target = readlink_at(at, &name)?;
                    return Ok(Walk::Redirect(redirect(&join(&parts[..i]), &target, &[])?));
                }
            }
            let dir = match dir {
                Some(d) => d,
                None => dup(top)?,
            };
            return Ok(Walk::Node(HostNode { dir, name, ro, mount_root: false, guest: join(&parts) }));
        }
        match open_dir_at(at, &name) {
            Ok(next) => dir = Some(next),
            Err(e) => {
                if !is_symlink_at(at, &name).map_err(|_| e)? {
                    return Err(e);
                }
                let target = readlink_at(at, &name)?;
                return Ok(Walk::Redirect(redirect(&join(&parts[..i]), &target, &parts[i + 1..])?));
            },
        }
    }
    unreachable!("parts is never empty")
}

/// The entries of a host directory, opened safely: (name, inode, WASI filetype).
pub fn list(node: &HostNode) -> R<Vec<(Vec<u8>, u64, u8)>> {
    let dir = rustix::fs::Dir::new(open_dir_at(&node.dir, &node.name)?).map_err(errno::rx)?;
    let mut out = Vec::new();
    // A read error ends the listing, as readdir(3) returning NULL does.
    for ent in dir.map_while(Result::ok) {
        let name = ent.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        out.push((name.to_vec(), ent.ino(), crate::wasi::filetype_of(ent.file_type())));
    }
    Ok(out)
}
