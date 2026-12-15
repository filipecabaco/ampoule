//! The lean runtime of another target, downloaded from this ampoule's own release when packing
//! asks for a target whose `ampoule-<target>` is not next to `ampoule`.
//!
//! The file comes from `v<version>` (never `latest`), is checked against that release's
//! `SHA256SUMS`, and is kept with it in `~/.cache/ampoule/runtimes/<version>/` for the next pack. `curl`
//! does the download, so the binary carries no HTTP or TLS client. `AMPOULE_NO_FETCH=1` turns this
//! off; `AMPOULE_RELEASES` points at a mirror holding the same files.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

const RELEASES: &str = "https://github.com/filipecabaco/ampoule/releases/download";

/// Whether a missing runtime may be downloaded (`AMPOULE_NO_FETCH` unset, empty or `0`).
pub fn enabled() -> bool {
    std::env::var_os("AMPOULE_NO_FETCH").is_none_or(|v| v.is_empty() || v == "0")
}

/// Where `v<version>`'s files are downloaded from (`AMPOULE_RELEASES` points at a mirror).
pub fn release_base(version: &str) -> String {
    std::env::var("AMPOULE_RELEASES").map(|b| format!("{}/v{version}", b.trim_end_matches('/'))).unwrap_or_else(|_| format!("{RELEASES}/v{version}"))
}

/// Where this version's downloaded runtimes are kept.
fn dir(version: &str) -> Option<PathBuf> {
    Some(crate::toolchain::cache_dir()?.join("runtimes").join(version))
}

/// `ampoule-<target>` for `version`: the cached copy, else downloaded and checked. The release's
/// `SHA256SUMS` is kept next to it, and a cached copy is checked against it each time it is used:
/// one that no longer matches, or that is not this user's alone, is downloaded again.
pub fn runtime(target: &str, version: &str) -> Result<PathBuf> {
    let name = format!("ampoule-{target}");
    let dir = dir(version).context("no HOME to keep the downloaded runtime in")?;
    crate::native_cache::ready(&dir).map_err(|why| anyhow::anyhow!("cannot keep the downloaded runtime in {}: {why}", dir.display()))?;
    let (path, sums_path) = (dir.join(&name), dir.join("SHA256SUMS"));
    if cached(&path, &sums_path, &name) {
        return Ok(path);
    }
    let base = release_base(version);
    eprintln!("==> downloading the {target} runtime of ampoule {version} into {}", dir.display());
    let sums = curl(&format!("{base}/SHA256SUMS"))?;
    let want = expected(&String::from_utf8_lossy(&sums), &name).with_context(|| format!("{name} is not in the SHA256SUMS of ampoule {version}"))?;
    let bytes = curl(&format!("{base}/{name}"))?;
    let got = crate::cache::hex(&Sha256::digest(&bytes));
    if got != want {
        bail!("{name} from {base} does not match its SHA256SUMS entry ({got}, expected {want})");
    }
    replace(&dir, &sums_path, &sums, 0o644)?;
    replace(&dir, &path, &bytes, 0o755)?;
    Ok(path)
}

/// Whether the runtime at `path` is there and still what `sums` lists for it.
fn cached(path: &Path, sums: &Path, name: &str) -> bool {
    if !path.exists() {
        return false;
    }
    let (Some(bytes), Some(sums)) = (crate::cache::read_private(path), crate::cache::read_private(sums)) else { return false };
    let ok = expected(&String::from_utf8_lossy(&sums), name).is_some_and(|want| crate::cache::hex(&Sha256::digest(&bytes)) == want);
    if !ok {
        eprintln!("==> {} does not match the SHA256SUMS kept with it", path.display());
    }
    ok
}

/// Put `bytes` at `path`, by a new file renamed into place.
fn replace(dir: &Path, path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = dir.join(format!(".{name}.{}.partial", std::process::id()));
    let _ = std::fs::remove_file(&partial);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&partial).with_context(|| format!("writing {}", partial.display()))?;
    f.write_all(bytes).with_context(|| format!("writing {}", partial.display()))?;
    std::fs::rename(&partial, path).with_context(|| format!("moving {} into place", path.display()))
}

/// The checksum `SHA256SUMS` lists for `name` (`<hex>  <name>`, or `<hex> *<name>`).
pub fn expected(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim_start().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

pub fn curl(url: &str) -> Result<Vec<u8>> {
    let out = Command::new("curl").args(["-fsSL", "--retry", "3", url]).output().context("downloading the runtime needs curl on PATH")?;
    if !out.status.success() {
        bail!("could not download {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256sums_names_each_file_once() {
        let sums = "ABC123  ampoule-x86_64-linux\nfff *ampoule-aarch64-linux\n000  ampoule-x86_64-linux.tar.gz\n";
        assert_eq!(expected(sums, "ampoule-x86_64-linux").as_deref(), Some("abc123"));
        assert_eq!(expected(sums, "ampoule-aarch64-linux").as_deref(), Some("fff"));
        assert_eq!(expected(sums, "ampoule-x86_64-darwin"), None);
    }

    #[test]
    fn runtimes_are_kept_per_version() {
        let d = dir("0.1.12").unwrap();
        assert!(d.ends_with("ampoule/runtimes/0.1.12"));
    }

    #[test]
    fn a_kept_runtime_is_checked_each_time_it_is_used() {
        let t = crate::TestDir::new("fetch-cached");
        let (path, sums) = (t.0.join("ampoule-x"), t.0.join("SHA256SUMS"));
        assert!(!cached(&path, &sums, "ampoule-x"));
        replace(&t.0, &path, b"runtime", 0o755).unwrap();
        // Kept by an earlier ampoule, without its SHA256SUMS: downloaded again.
        assert!(!cached(&path, &sums, "ampoule-x"));
        let line = format!("{}  ampoule-x\n", crate::cache::hex(&Sha256::digest(b"runtime")));
        replace(&t.0, &sums, line.as_bytes(), 0o644).unwrap();
        assert!(cached(&path, &sums, "ampoule-x"));
        std::fs::remove_file(&path).unwrap();
        replace(&t.0, &path, b"changed", 0o755).unwrap();
        assert!(!cached(&path, &sums, "ampoule-x"));
    }
}
