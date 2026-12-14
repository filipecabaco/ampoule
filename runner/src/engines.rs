//! The engines: ERTS for wasm, one for each OTP major ampoule packs.
//!
//! `ampoule` carries each as portable wasm, about 2 MB. Packing picks the one a release was built
//! for, by its ERTS version, and compiles it for each target, so a packed app carries that one
//! engine as native code and nothing of the others. The runtime packed apps start from, built
//! without the `compiler` feature, carries none.

use anyhow::{bail, Context, Result};

use crate::cache;
use crate::config::ReleaseInfo;
use crate::engine::Mode;

/// An engine as `ampoule` carries it.
#[cfg_attr(not(feature = "compiler"), allow(dead_code))]
pub struct Source {
    /// The OTP major, "28".
    pub otp: &'static str,
    pub erts_vsn: &'static str,
    /// beam.wasm, zstd-compressed.
    wasm: &'static [u8],
    /// The crypto module that goes with the engine's crypto NIFs, which change between patch
    /// releases of OTP: it runs instead of the release's own (see `crypto_beams` in main.rs).
    pub crypto: &'static [u8],
}

// `pub static ENGINES: &[Source]`, oldest first (build.rs).
include!(concat!(env!("OUT_DIR"), "/engines.rs"));

/// The OTP majors packed, for people: "OTP 27, 28, 29".
pub fn describe() -> String {
    if cfg!(not(feature = "compiler")) {
        return "runtime only".into();
    }
    format!("OTP {}", ENGINES.iter().map(|e| e.otp).collect::<Vec<_>>().join(", "))
}

/// The engine for a release: the one of its ERTS major, as .beam files from another will not load.
pub fn for_release(release: &ReleaseInfo) -> Result<&'static Source> {
    if cfg!(not(feature = "compiler")) {
        bail!("this is the runtime packed apps start from, which has no engine to pack: use `ampoule` from the same release");
    }
    ENGINES.iter().find(|e| major(e.erts_vsn) == major(&release.erts_vsn)).with_context(|| {
        format!(
            "{} {} was built with ERTS {}, which this ampoule has no engine for: build the release with {}",
            release.name,
            release.vsn,
            release.erts_vsn,
            ENGINES.iter().map(|e| format!("OTP {} (ERTS {})", e.otp, major(e.erts_vsn))).collect::<Vec<_>>().join(" or ")
        )
    })
}

fn major(vsn: &str) -> &str {
    vsn.split('.').next().unwrap_or(vsn)
}

impl Source {
    /// The engine compiled for `target` in `mode`, as `nif::precompile` makes it. Kept in the cache,
    /// since it takes a few seconds.
    pub fn native(&self, target: &str, mode: Mode) -> Result<Vec<u8>> {
        let cached =
            cache::native_dir().map(|dir| cache::native_key(self.otp, target, &crate::nif::compatibility(target, mode)?).map(|key| (dir, key))).transpose()?;
        if let Some(native) = cached.as_ref().and_then(|(dir, key)| cache::get_native(dir, key)) {
            return Ok(native);
        }
        eprintln!("==> compiling the OTP {} engine for {target}", self.otp);
        let wasm = zstd::bulk::decompress(self.wasm, 512 << 20)?;
        let native = crate::nif::precompile(&wasm, target, mode)?;
        if let Some((dir, key)) = &cached {
            cache::put_native(dir, key, &native);
        }
        Ok(native)
    }
}

/// An engine as a packed app carries it.
#[derive(Clone, Copy)]
pub struct Packed {
    /// The SHA-256 of the native code, then the code, compressed (`engine_target::precompile`).
    pub native: &'static [u8],
    /// `Source::crypto`.
    pub crypto: &'static [u8],
}

/// The payload's engine section: the length of `crypto`, `crypto`, `native`.
pub fn pack(native: &[u8], crypto: &[u8]) -> Vec<u8> {
    let len = u32::try_from(crypto.len()).expect("crypto.beam is small");
    [&len.to_le_bytes()[..], crypto, native].concat()
}

impl Packed {
    pub fn parse(section: &'static [u8]) -> Result<Packed> {
        let (len, rest) = section.split_first_chunk::<4>().context("the binary carries no engine")?;
        let (crypto, native) = rest.split_at_checked(u32::from_le_bytes(*len) as usize).context("the engine is damaged")?;
        Ok(Packed { native, crypto })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_engine_parses_back() {
        let section: &'static [u8] = Box::leak(pack(b"native", b"beam").into_boxed_slice());
        let p = Packed::parse(section).unwrap();
        assert_eq!((p.native, p.crypto), (&b"native"[..], &b"beam"[..]));
        assert!(Packed::parse(b"").is_err() && Packed::parse(b"\xff\0\0\0short").is_err());
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn a_release_gets_the_engine_of_its_erts_major() {
        let release = |erts: &str| ReleaseInfo { name: "a".into(), vsn: "1".into(), erts_vsn: erts.into(), elixir: false };
        for e in ENGINES {
            let other_patch = format!("{}.99", major(e.erts_vsn));
            assert_eq!(for_release(&release(&other_patch)).unwrap().otp, e.otp);
        }
        let err = for_release(&release("9.9")).err().unwrap().to_string();
        assert!(err.contains("was built with ERTS 9.9") && err.contains(&format!("OTP {}", ENGINES[0].otp)), "{err}");
    }
}
