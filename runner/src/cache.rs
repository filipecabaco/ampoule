//! Engines, kept between packs: those compiled for a target (`native_dir`), and those relinked
//! with a project's NIFs. Linking beam.wasm with a project's NIFs takes seconds of
//! LTO, and its output depends only on what the link reads, so an engine is stored under a hash
//! of exactly that: the kit, the wasi-sdk, this ampoule, and each NIF's archive and settings.
//!
//! What is stored ends up in packed apps, so the cache is only used when it is this user's alone:
//! each directory and file owned by them, not a symlink, and writable by nobody else (as
//! `native_cache` requires of its own).

use std::path::{Path, PathBuf};

use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::nif::BuiltNif;
use crate::toolchain::Toolchain;

/// Engines kept; older ones are removed when a new one is stored.
const KEEP: usize = 8;

/// `~/.cache/ampoule/engines`, or none with `AMPOULE_NO_CACHE` set (to anything but `0`) or when it
/// is not this user's alone.
pub fn dir() -> Option<PathBuf> {
    trusted(root()?.join("engines"))
}

/// Compiled engines kept: one per OTP major and target packed for, for an ampoule or two.
const KEEP_NATIVE: usize = 16;

/// `~/.cache/ampoule/compiled`, for `ampoule`'s own engines compiled for a target; or none, as `dir`.
pub fn native_dir() -> Option<PathBuf> {
    trusted(root()?.join("compiled"))
}

/// The key of an engine compiled for `target`: this executable, which holds the engine and the
/// compiler, and `compatibility` (`nif::compatibility`), what the code was compiled under. The
/// second is not implied by the first once a setting comes from somewhere else.
pub fn native_key(otp: &str, target: &str, compatibility: &[u8]) -> Result<String> {
    let mut h = Sha256::new();
    field(&mut h, b"ampoule-native-2");
    field(&mut h, crate::pack::self_bytes()?);
    field(&mut h, otp.as_bytes());
    field(&mut h, target.as_bytes());
    field(&mut h, compatibility);
    Ok(hex(&h.finalize()))
}

/// The compiled engine stored under `key`. It is packed into apps, so it is checked whole.
pub fn get_native(dir: &Path, key: &str) -> Option<Vec<u8>> {
    let path = dir.join(format!("{key}.native"));
    let mut stored = read_private(&path)?;
    if !stored.split_first_chunk::<32>().is_some_and(|(sum, rest)| Sha256::digest(rest).to_vec() == sum) {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    touch(&path);
    Some(stored.split_off(32))
}

/// Store a compiled engine under `key`, after its SHA-256.
pub fn put_native(dir: &Path, key: &str, native: &[u8]) {
    let mut stored = Sha256::digest(native).to_vec();
    stored.extend_from_slice(native);
    store(dir, key, "native", &stored, KEEP_NATIVE);
}

/// `~/.cache/ampoule/rust/<app>-<hash>`, where the Rust NIF at `krate` builds: one directory per
/// project and app, so two projects packed at once never share cargo's output. Emptied when this
/// ampoule, the wasi-sdk or the kit's ampoule-os headers change. None with `AMPOULE_NO_CACHE` set,
/// or when the directory cannot be made: that only costs the next pack a full build.
pub fn rust_dir(app: &str, krate: &Path, tc: &Toolchain) -> Option<PathBuf> {
    rust_dir_in(&trusted(root()?.join("rust"))?, app, krate, tc)
}

fn rust_dir_in(root: &Path, app: &str, krate: &Path, tc: &Toolchain) -> Option<PathBuf> {
    let mut h = Sha256::new();
    field(&mut h, krate.to_string_lossy().as_bytes());
    let dir = root.join(format!("{app}-{}", &hex(&h.finalize())[..16]));
    rust_key(tc).and_then(|key| keyed_dir(&dir, &key)).inspect_err(|e| eprintln!("==> not caching the Rust build of {app}: {e}")).ok()
}

fn rust_key(tc: &Toolchain) -> Result<String> {
    let mut h = Sha256::new();
    field(&mut h, b"ampoule-rust-1");
    field(&mut h, &std::fs::read(std::env::current_exe()?)?);
    field(&mut h, &std::fs::read(tc.wasi_sdk.join("VERSION")).unwrap_or_default());
    tree(&mut h, &tc.kit.join("ampoule-os"))?;
    Ok(hex(&h.finalize()))
}

fn keyed_dir(dir: &Path, key: &str) -> Result<PathBuf> {
    let stamp = dir.join("key");
    if std::fs::read_to_string(&stamp).ok().as_deref() != Some(key) {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
        std::fs::write(&stamp, key)?;
    }
    Ok(dir.to_path_buf())
}

fn root() -> Option<PathBuf> {
    if disabled() {
        return None;
    }
    trusted(PathBuf::from(std::env::var_os("HOME")?).join(".cache/ampoule"))
}

/// `dir`, made private when it is missing, if it is a directory of this user's that only they can
/// write; else None, saying why.
pub fn trusted(dir: PathBuf) -> Option<PathBuf> {
    match crate::native_cache::ready(&dir) {
        Ok(()) => Some(dir),
        Err(why) => {
            eprintln!("==> not using the cache in {}: {why}", dir.display());
            None
        },
    }
}

/// The contents of `path` when it is a file of this user's that only they can write (a symlink is
/// not followed). Checked on the open file, the one read.
pub fn read_private(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || !crate::native_cache::private(&meta) {
        eprintln!("==> not using {}: it is not a file of this user's that only they can write", path.display());
        return None;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// `AMPOULE_NO_CACHE` is set, to anything but `0`: no cache is read or written.
pub fn disabled() -> bool {
    std::env::var_os("AMPOULE_NO_CACHE").is_some_and(|v| v != "0" && !v.is_empty())
}

/// Hash of everything `nif::link_engine` reads.
pub fn key(tc: &Toolchain, nifs: &[BuiltNif]) -> Result<String> {
    let mut h = Sha256::new();
    field(&mut h, b"ampoule-engine-1");
    field(&mut h, env!("CARGO_PKG_VERSION").as_bytes());
    field(&mut h, &std::fs::read(tc.wasi_sdk.join("VERSION")).unwrap_or_default());
    tree(&mut h, &tc.kit)?;
    // The link order of NIFs is the order given, so it is part of the key.
    for n in nifs {
        field(&mut h, n.libname.as_bytes());
        field(&mut h, &[n.cxx as u8, n.rust as u8]);
        let mut libs = n.libs.clone();
        libs.sort();
        field(&mut h, libs.join(",").as_bytes());
        field(&mut h, &std::fs::read(&n.archive)?);
    }
    Ok(hex(&h.finalize()))
}

/// Lowercase hex, as SHA256SUMS and the cache's file names spell a digest.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn tree(h: &mut Sha256, root: &Path) -> Result<()> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();
    for rel in &files {
        field(h, rel.to_string_lossy().as_bytes());
        field(h, &std::fs::read(root.join(rel))?);
    }
    Ok(())
}

/// Length-prefixed, so no two different inputs hash the same bytes.
fn field(h: &mut Sha256, bytes: &[u8]) {
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(root, &path, out)?;
        } else {
            out.push(path.strip_prefix(root)?.to_path_buf());
        }
    }
    Ok(())
}

/// The engine stored under `key`, marked as recently used.
pub fn get(dir: &Path, key: &str) -> Option<Vec<u8>> {
    let path = dir.join(format!("{key}.wasm"));
    let wasm = read_private(&path)?;
    // A wasm module starts with "\0asm"; anything else is a damaged entry, linked again.
    if !wasm.starts_with(b"\0asm") {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    touch(&path);
    Some(wasm)
}

/// Store `wasm` under `key`.
pub fn put(dir: &Path, key: &str, wasm: &[u8]) {
    store(dir, key, "wasm", wasm, KEEP);
}

/// Mark a stored engine as recently used.
fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

/// Store `<key>.<ext>`: written to a temporary file and renamed, so a pack running at the same
/// time never reads half an engine. Failing to store only costs the next pack the work.
fn store(dir: &Path, key: &str, ext: &str, bytes: &[u8], keep: usize) {
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{key}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, dir.join(format!("{key}.{ext}"))).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    };
    if let Err(e) = write() {
        eprintln!("==> not caching the engine: {e}");
        return;
    }
    prune(dir, ext, keep);
}

/// Keep the `keep` most recently used engines (`.<ext>` files).
fn prune(dir: &Path, ext: &str, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut engines: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    engines.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (_, p) in engines.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::{get, get_native, keyed_dir, prune, put, put_native, rust_dir_in, rust_key, trusted};
    use crate::toolchain::Toolchain;
    use crate::TestDir;
    use std::path::Path;

    #[test]
    fn a_stored_engine_comes_back_and_a_damaged_one_does_not() {
        let t = TestDir::new("cache-roundtrip");
        let d = t.0.join("c");
        assert!(get(&d, "k").is_none());
        put(&d, "k", b"\0asm\x01\0\0\0");
        assert_eq!(get(&d, "k").as_deref(), Some(&b"\0asm\x01\0\0\0"[..]));
        std::fs::write(d.join("k.wasm"), b"garbage").unwrap();
        assert!(get(&d, "k").is_none());
        assert!(!d.join("k.wasm").exists());
        // No temporary files are left behind.
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn a_compiled_engine_comes_back_and_a_damaged_one_does_not() {
        let t = TestDir::new("cache-native");
        let d = t.0.join("c");
        assert!(get_native(&d, "k").is_none());
        put_native(&d, "k", b"code");
        assert_eq!(get_native(&d, "k").as_deref(), Some(&b"code"[..]));
        let path = d.join("k.native");
        let mut bytes = std::fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert!(get_native(&d, "k").is_none() && !path.exists());
    }

    #[test]
    fn a_cache_others_can_write_is_not_used() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        let t = TestDir::new("cache-private");
        let d = t.0.join("c");
        assert_eq!(trusted(d.clone()), Some(d.clone()));
        put_native(&d, "k", b"code");
        put(&d, "w", b"\0asm\x01\0\0\0");
        // A stored engine anyone else can write is not read.
        mode(&d.join("k.native"), 0o666);
        mode(&d.join("w.wasm"), 0o664);
        assert!(get_native(&d, "k").is_none() && get(&d, "w").is_none());
        // Nor is one reached through a symlink.
        mode(&d.join("k.native"), 0o644);
        std::os::unix::fs::symlink(d.join("k.native"), d.join("l.native")).unwrap();
        assert!(get_native(&d, "k").is_some() && get_native(&d, "l").is_none());
        // Nor is a directory others can write used at all.
        mode(&d, 0o777);
        assert_eq!(trusted(d.clone()), None);
        std::os::unix::fs::symlink(&d, t.0.join("link")).unwrap();
        mode(&d, 0o700);
        assert_eq!(trusted(t.0.join("link")), None);
    }

    #[test]
    fn only_the_most_recently_used_engines_are_kept() {
        let t = TestDir::new("cache-prune");
        let d = t.0.join("c");
        std::fs::create_dir_all(&d).unwrap();
        let now = std::time::SystemTime::now();
        for i in 0..5u64 {
            let p = d.join(format!("{i}.wasm"));
            std::fs::write(&p, b"\0asm").unwrap();
            let f = std::fs::File::options().append(true).open(&p).unwrap();
            f.set_modified(now - std::time::Duration::from_secs(100 - i)).unwrap();
        }
        std::fs::write(d.join("notes.txt"), b"").unwrap();
        prune(&d, "wasm", 2);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["3.wasm", "4.wasm", "notes.txt"]);
    }

    #[test]
    fn a_rust_build_is_kept_under_the_same_key_and_emptied_under_another() {
        let t = TestDir::new("cache-keyed");
        let d = t.0.join("textkit");
        keyed_dir(&d, "a").unwrap();
        std::fs::write(d.join("built"), b"").unwrap();
        keyed_dir(&d, "a").unwrap();
        assert!(d.join("built").exists());
        keyed_dir(&d, "b").unwrap();
        assert!(!d.join("built").exists());
        assert_eq!(std::fs::read_to_string(d.join("key")).unwrap(), "b");
    }

    #[test]
    fn a_rust_build_is_keyed_by_the_ampoule_os_headers_it_compiles_against() {
        let t = TestDir::new("cache-rust-key");
        let d = t.0.join("c");
        let tc = Toolchain { wasi_sdk: d.join("wasi-sdk"), kit: d.join("kit") };
        std::fs::create_dir_all(tc.kit.join("ampoule-os")).unwrap();
        std::fs::write(tc.kit.join("ampoule-os/ampoule_os.h"), "int a;").unwrap();
        std::fs::write(tc.kit.join("liberts.a"), "1").unwrap();
        let key = rust_key(&tc).unwrap();

        std::fs::write(tc.kit.join("liberts.a"), "2").unwrap();
        assert_eq!(rust_key(&tc).unwrap(), key);
        std::fs::write(tc.kit.join("ampoule-os/ampoule_os.h"), "int b;").unwrap();
        assert_ne!(rust_key(&tc).unwrap(), key);
    }

    #[test]
    fn each_project_builds_a_rust_nif_in_its_own_dir_or_without_the_cache() {
        let t = TestDir::new("cache-rust-dir");
        let d = t.0.join("c");
        let tc = Toolchain { wasi_sdk: d.join("wasi-sdk"), kit: d.join("kit") };
        std::fs::create_dir_all(tc.kit.join("ampoule-os")).unwrap();
        let (a, b) = (Path::new("/a/_build/ampoule-nif/deps/mdex/native/x"), Path::new("/b/_build/ampoule-nif/deps/mdex/native/x"));
        let root = d.join("cache");
        let dir_a = rust_dir_in(&root, "mdex", a, &tc).unwrap();
        assert!(dir_a.is_dir() && dir_a.starts_with(&root));
        assert_eq!(rust_dir_in(&root, "mdex", a, &tc).unwrap(), dir_a);
        assert_ne!(rust_dir_in(&root, "mdex", b, &tc).unwrap(), dir_a);

        // A cache that cannot be made (a read-only or missing HOME) builds without it.
        let file = d.join("not-a-dir");
        std::fs::write(&file, b"").unwrap();
        assert_eq!(rust_dir_in(&file, "mdex", a, &tc), None);
    }
}
