//! `ampoule setup`: install what packing an app with NIFs needs, the wasi-sdk and the engine kit,
//! into the user cache (`~/.cache/ampoule`, or under `$XDG_CACHE_HOME`), where `Toolchain::locate`
//! looks. Any project (a sibling checkout, CI, a fresh machine) can then pack native code without
//! setting `AMPOULE_WASI_SDK` and `AMPOULE_KIT`. `locate` runs the same install on its own when
//! either is missing, unless `AMPOULE_NO_FETCH` is set; `ampoule setup` is the explicit form, for
//! warming a cache ahead of time.
//!
//! The wasi-sdk is the pinned release from GitHub, SHA-256 checked, kept in `wasi-sdk-<version>/`.
//! The kits, one for each OTP major's engine, come from this ampoule's own release (`v<version>`,
//! checked against its `SHA256SUMS`), kept in `kit-<version>-<erts>/`; packing fetches only the
//! app's. Fetching and unpacking shell out to `curl` and `tar`, as
//! `fetch.rs` does, so the runner needs no HTTP stack.
//!
//! The wasi-sdk version and checksums are pinned in scripts/engine.exs too; a test keeps the two
//! in step.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::engines::{Source, ENGINES};

pub const WASI_SDK: &str = "34.0";

/// Directory names under the cache; versioned so a new pin installs beside the old one.
pub fn sdk_name() -> String {
    format!("wasi-sdk-{WASI_SDK}")
}

pub fn kit_name(erts_vsn: &str) -> String {
    format!("kit-{}-{erts_vsn}", crate::VERSION)
}

/// The wasi-sdk release's name for a host, and the SHA-256 of its tarball.
fn host_pin(arch: &str, os: &str) -> Result<(&'static str, &'static str)> {
    Ok(match (arch, os) {
        ("aarch64", "macos") => ("arm64-macos", "9c59398106b417f8f14913380fdf0097a8cc0ff4af9eb3ce0065a859e88d49e9"),
        ("x86_64", "macos") => ("x86_64-macos", "87d27fa8adc68dee59bfbf2e22a6d34ef717c34d6bf1d8af2a56fc929d9ce0eb"),
        ("aarch64", "linux") => ("arm64-linux", "f7e243dff54d60bcc576e94d6166b69f410f2500ae4a9ceef34315be10e77971"),
        ("x86_64", "linux") => ("x86_64-linux", "b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4"),
        (a, o) => bail!("there is no wasi-sdk build for {a}-{o}; download one from https://github.com/WebAssembly/wasi-sdk/releases and set AMPOULE_WASI_SDK"),
    })
}

pub fn setup_main(args: &[String]) -> Result<()> {
    let force = args.iter().any(|a| a == "--force");
    if let Some(bad) = args.iter().find(|a| *a != "--force") {
        bail!("unknown option {bad} (usage: ampoule setup [--force])");
    }
    install(true, &ENGINES.iter().collect::<Vec<_>>(), force)?;
    for (var, what) in [("AMPOULE_WASI_SDK", "wasi-sdk"), ("AMPOULE_KIT", "kit")] {
        if let Some(p) = std::env::var_os(var) {
            eprintln!("note: {var} is set ({}) and is used instead of the cached {what}", PathBuf::from(p).display());
        }
    }
    Ok(())
}

/// Install the wasi-sdk and/or engines' kits into the cache; an existing install is kept unless
/// `force`.
pub fn install(sdk: bool, kits: &[&'static Source], force: bool) -> Result<()> {
    let cache = crate::toolchain::cache_dir().context("there is no HOME to keep the cache in; set AMPOULE_WASI_SDK and AMPOULE_KIT instead")?;
    std::fs::create_dir_all(&cache).with_context(|| format!("creating {}", cache.display()))?;
    if sdk {
        install_sdk(&cache, force)?;
    }
    for engine in kits {
        install_kit(&cache, engine, force)?;
    }
    Ok(())
}

fn install_sdk(cache: &Path, force: bool) -> Result<()> {
    let dest = cache.join(sdk_name());
    if dest.join("bin/clang").exists() && !force {
        eprintln!("wasi-sdk {WASI_SDK} is already installed at {} (--force reinstalls)", dest.display());
        return Ok(());
    }
    let (host, want) = host_pin(std::env::consts::ARCH, std::env::consts::OS)?;
    let major = WASI_SDK.split('.').next().unwrap_or(WASI_SDK);
    let url = format!("https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-{major}/wasi-sdk-{WASI_SDK}-{host}.tar.gz");
    eprintln!("==> downloading wasi-sdk {WASI_SDK}, needed to build NIFs: {url}");
    unpack_download(cache, &url, want, &dest, "wasi-sdk")
}

fn install_kit(cache: &Path, engine: &Source, force: bool) -> Result<()> {
    let otp = engine.otp;
    let dest = cache.join(kit_name(engine.erts_vsn));
    if dest.join("include").is_dir() && !force {
        eprintln!("the OTP {otp} engine kit is already installed at {} (--force reinstalls)", dest.display());
        return Ok(());
    }
    let instead = format!("set AMPOULE_KIT to the kit (scripts/engine.exs builds it into build/engines/otp{otp}/kit)");
    install_asset(cache, &crate::fetch::release_base(crate::VERSION), &format!("ampoule-kit-otp{otp}.tar.gz"), &dest, "kit", &instead)
}

/// The iOS runtime of an OTP major, in the cache: downloaded the first time.
pub fn ios_runtime(otp: &str) -> Result<PathBuf> {
    let cache = crate::toolchain::cache_dir().context("there is no HOME to keep the iOS runtime in; set AMPOULE_IOS_RUNTIME instead")?;
    let dest = cache.join(format!("ios-{}-otp{otp}", crate::VERSION));
    if !crate::ios::is_runtime(&dest) {
        std::fs::create_dir_all(&cache).with_context(|| format!("creating {}", cache.display()))?;
        let instead = format!("set AMPOULE_IOS_RUNTIME to the runtime (scripts/ios.exs builds it into build/ios/otp{otp})");
        install_asset(&cache, &crate::fetch::release_base(crate::VERSION), &format!("ampoule-ios-otp{otp}.tar.gz"), &dest, "ios", &instead)?;
    }
    Ok(dest)
}

/// Install `name`, a tarball of the release at `base`, into `dest`. `instead` says what to do
/// when it cannot be downloaded.
fn install_asset(cache: &Path, base: &str, name: &str, dest: &Path, tag: &str, instead: &str) -> Result<()> {
    if !crate::fetch::enabled() {
        bail!("{name} is not installed and AMPOULE_NO_FETCH is set; {instead}");
    }
    eprintln!("==> downloading {base}/{name}");
    let sums = crate::fetch::curl(&format!("{base}/SHA256SUMS"))
        .with_context(|| format!("could not download {name} (a development build has no release to take it from); {instead}"))?;
    let want = crate::fetch::expected(&String::from_utf8_lossy(&sums), name).with_context(|| format!("{name} is not in {base}/SHA256SUMS; {instead}"))?;
    unpack_download(cache, &format!("{base}/{name}"), &want, dest, tag)
}

/// Download `url` (checked against `sha256`), unpack it under a private staging name without its
/// one top-level directory, and swap it into `dest`. The old `dest` is moved aside first and
/// deleted only once the new one is in place.
fn unpack_download(cache: &Path, url: &str, sha256: &str, dest: &Path, tag: &str) -> Result<()> {
    let pid = std::process::id();
    let tarball = cache.join(format!(".{tag}.tar.gz.partial-{pid}"));
    let staging = cache.join(format!(".{tag}.partial-{pid}"));
    let cleanup = || {
        let _ = std::fs::remove_file(&tarball);
        let _ = std::fs::remove_dir_all(&staging);
    };
    let result = (|| -> Result<()> {
        let status = Command::new("curl").args(["-fL", "--retry", "3", "-o"]).arg(&tarball).arg(url).status().context("downloading needs curl on PATH")?;
        if !status.success() {
            bail!("downloading {url} failed");
        }
        let got = sha256_file(&tarball)?;
        if got != sha256 {
            bail!("{url}: SHA-256 {got}, expected {sha256}");
        }
        std::fs::create_dir_all(&staging)?;
        let status = Command::new("tar").arg("-xzf").arg(&tarball).arg("--strip-components=1").arg("-C").arg(&staging).status().context("running tar")?;
        if !status.success() {
            bail!("unpacking {url} failed");
        }
        let old = cache.join(format!(".{tag}.old-{pid}"));
        let had_old = dest.exists();
        if had_old {
            std::fs::rename(dest, &old).with_context(|| format!("moving {} aside", dest.display()))?;
        }
        if let Err(e) = std::fs::rename(&staging, dest) {
            if had_old {
                let _ = std::fs::rename(&old, dest);
            }
            return Err(e).with_context(|| format!("moving {tag} to {}", dest.display()));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    })();
    cleanup();
    result?;
    eprintln!("==> {tag} installed at {}", dest.display());
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(crate::cache::hex(&h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// scripts/engine.exs pins the same wasi-sdk; a bump in one must be a bump in both.
    #[test]
    fn pins_match_engine_script() {
        let engine = include_str!("../../scripts/engine.exs");
        assert!(engine.contains(&format!("@wasi_sdk \"{WASI_SDK}\"")), "WASI_SDK differs from scripts/engine.exs");
        for (arch, os) in [("aarch64", "macos"), ("x86_64", "macos"), ("aarch64", "linux"), ("x86_64", "linux")] {
            let (host, sha) = host_pin(arch, os).unwrap();
            assert!(engine.contains(&format!("\"{host}\" => \"{sha}\"")), "{host} differs from scripts/engine.exs");
        }
    }

    /// The engines and the iOS runtimes are built from versions.json's OTP and OpenSSL, which CI's
    /// matrices read too: neither script pins its own.
    #[test]
    fn the_build_scripts_take_their_versions_from_versions_json() {
        for (name, script) in [("engine.exs", include_str!("../../scripts/engine.exs")), ("ios.exs", include_str!("../../scripts/ios.exs"))] {
            assert!(script.contains("\"versions.json\""), "scripts/{name} does not read versions.json");
            let pinned = script.lines().map(str::trim).find(|l| ["vsn: \"", "@openssl \"", "@openssl_sha256 \""].iter().any(|p| l.starts_with(p)));
            assert_eq!(pinned, None, "scripts/{name} pins a version of its own");
        }
    }

    /// Every OTP CI tests a release with, and the host it builds with, has an engine and an iOS
    /// runtime: a matrix entry of another major would test what no release ships.
    #[test]
    fn every_otp_tested_has_an_engine() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../versions.json")).unwrap();
        let majors = v["otp"].as_object().unwrap();
        assert!(!majors.is_empty());
        let tested = v["matrix"].as_array().unwrap().iter().chain(v["macos"].as_array().unwrap()).chain([&v["host"]]);
        for entry in tested {
            let otp = entry["otp"].as_str().unwrap();
            let major = otp.split('.').next().unwrap();
            assert!(majors.contains_key(major), "versions.json tests OTP {otp}, which has no engine (\"otp\".\"{major}\")");
            assert!(entry["elixir"].as_str().is_some_and(|e| !e.is_empty()), "versions.json: {entry} has no Elixir");
        }
    }

    /// The workflows read their OTP and Elixir from versions.json (.github/workflows/versions.yml),
    /// and mise.toml, what a contributor builds with, is its host.
    #[test]
    fn the_workflows_and_mise_take_their_versions_from_versions_json() {
        let workflows = [
            ("ci.yml", include_str!("../../.github/workflows/ci.yml")),
            ("release.yml", include_str!("../../.github/workflows/release.yml")),
            ("engine.yml", include_str!("../../.github/workflows/engine.yml")),
            ("ios.yml", include_str!("../../.github/workflows/ios.yml")),
        ];
        for (name, workflow) in workflows {
            let pinned = workflow
                .lines()
                .map(str::trim)
                .find(|l| ["otp-version: \"", "elixir-version: \"", "otp: [\""].iter().any(|p| l.starts_with(p)) || l.contains("OTP 27, "));
            assert_eq!(pinned, None, ".github/workflows/{name} pins a version of its own");
        }

        let v: serde_json::Value = serde_json::from_str(include_str!("../../versions.json")).unwrap();
        let mise = include_str!("../../mise.toml");
        let (otp, elixir) = (v["host"]["otp"].as_str().unwrap(), v["host"]["elixir"].as_str().unwrap());
        let major = otp.split('.').next().unwrap();
        assert!(mise.contains(&format!("erlang = \"{otp}\"")), "mise.toml's erlang is not versions.json's host OTP {otp}");
        assert!(mise.contains(&format!("elixir = \"{elixir}-otp-{major}\"")), "mise.toml's elixir is not versions.json's host Elixir {elixir}");
    }

    #[test]
    fn a_release_asset_is_checked_and_unpacked_without_its_top_directory() {
        let dir = crate::TestDir::new("setup-asset");
        std::fs::create_dir_all(dir.0.join("release/ios")).unwrap();
        std::fs::write(dir.0.join("release/ios/runtime.json"), b"{}").unwrap();
        let release = dir.0.join("release");
        let tarball = release.join("a.tar.gz");
        assert!(Command::new("tar").arg("-czf").arg(&tarball).arg("-C").arg(&release).arg("ios").status().unwrap().success());
        let base = format!("file://{}", release.display());
        let dest = dir.0.join("dest");

        std::fs::write(release.join("SHA256SUMS"), format!("{}  a.tar.gz\n", "0".repeat(64))).unwrap();
        assert!(install_asset(&dir.0, &base, "a.tar.gz", &dest, "a", "build it").is_err() && !dest.exists());

        std::fs::write(release.join("SHA256SUMS"), format!("{}  a.tar.gz\n", sha256_file(&tarball).unwrap())).unwrap();
        install_asset(&dir.0, &base, "a.tar.gz", &dest, "a", "build it").unwrap();
        assert!(dest.join("runtime.json").is_file());
        let missing = install_asset(&dir.0, &base, "b.tar.gz", &dest, "b", "build it").unwrap_err().to_string();
        assert!(missing.contains("build it"), "{missing}");
    }

    #[test]
    fn unsupported_hosts_say_what_to_do() {
        assert!(host_pin("riscv64", "linux").unwrap_err().to_string().contains("AMPOULE_WASI_SDK"));
    }

    #[test]
    fn cache_names_are_versioned() {
        assert_eq!(sdk_name(), format!("wasi-sdk-{WASI_SDK}"));
        assert!(kit_name("16.4").starts_with("kit-") && kit_name("16.4").ends_with("-16.4"));
    }
}
