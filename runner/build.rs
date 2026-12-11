//! Embeds the engines: for each OTP major, the beam.wasm scripts/engine.exs built, compressed, with
//! the `crypto.beam` its crypto NIFs go with and its ERTS version (see `src/engines.rs`). They are
//! the `otp<major>` directories in ../build/engines, or in AMPOULE_ENGINES; a development build can
//! have one only. The runtime packed apps start from (without the `compiler` feature) has none.
//!
//! Also records the target name used for runtimes.

use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let target = std::env::var("TARGET").expect("TARGET");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AMPOULE_ENGINES");

    let mut entries = String::new();
    if std::env::var_os("CARGO_FEATURE_COMPILER").is_some() {
        let dir = std::env::var_os("AMPOULE_ENGINES").map(PathBuf::from).unwrap_or_else(|| manifest.join("../build/engines"));
        println!("cargo:rerun-if-changed={}", dir.display());
        let engines = engines_in(&dir);
        assert!(!engines.is_empty(), "no engine in {}: build one first (`elixir scripts/engine.exs`) or set AMPOULE_ENGINES", dir.display());
        for (otp, dir) in engines {
            entries.push_str(&embed(otp, &dir, &out));
        }
    }
    std::fs::write(out.join("engines.rs"), format!("pub static ENGINES: &[Source] = &[{entries}];\n")).expect("writing engines.rs");

    let arch = target.split('-').next().expect("target arch");
    let os = if target.contains("apple-darwin") {
        "darwin"
    } else if target.contains("linux") {
        "linux"
    } else {
        panic!("unsupported target {target}: ampoule runs on macOS and Linux")
    };
    println!("cargo:rustc-env=AMPOULE_TARGET={arch}-{os}");
    // Room after the load commands for the segment a packed payload goes in (pack.rs): ld64 leaves
    // only what alignment happens to give, 48 bytes on 0.1.13's runtime against the 152 needed.
    // Tests too, so macho.rs's round trip runs on the real thing.
    if os == "darwin" {
        println!("cargo:rustc-link-arg=-Wl,-headerpad,0x1000");
    }
}

/// The `otp<major>` directories in `dir`, oldest major first.
fn engines_in(dir: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut engines: Vec<(u32, PathBuf)> =
        entries.filter_map(|e| e.ok()).filter_map(|e| Some((e.file_name().to_str()?.strip_prefix("otp")?.parse().ok()?, e.path()))).collect();
    engines.sort();
    engines
}

/// Compress an engine into `out`; its entry in ENGINES.
fn embed(otp: u32, dir: &Path, out: &Path) -> String {
    let read = |name: &str| {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}\nbuild the engine again (`elixir scripts/engine.exs --otp {otp}`)", path.display()))
    };
    let erts_vsn = String::from_utf8(read("erts_vsn")).expect("erts_vsn");
    let wasm = out.join(format!("otp{otp}.wasm.zst"));
    std::fs::write(&wasm, zstd::bulk::compress(&read("beam.wasm"), 19).expect("compressing beam.wasm")).expect("writing the engine");
    let crypto = out.join(format!("otp{otp}.crypto.beam"));
    std::fs::write(&crypto, read("crypto.beam")).expect("writing crypto.beam");
    format!(
        "Source {{ otp: \"{otp}\", erts_vsn: {:?}, wasm: include_bytes!({:?}), crypto: include_bytes!({:?}) }},",
        erts_vsn.trim(),
        wasm.to_str().expect("OUT_DIR is UTF-8"),
        crypto.to_str().expect("OUT_DIR is UTF-8")
    )
}
