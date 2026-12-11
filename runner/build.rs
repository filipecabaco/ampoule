//! Embeds the engine: beam.wasm (AMPOULE_BEAM, default ../build/engine/beam.wasm, produced by
//! scripts/engine.exs) precompiled to native code for the target, compressed, after the code's
//! SHA-256 (`engine_target::precompile`). Releases are not embedded here: `ampoule pack` appends
//! them to a copy of the binary.
//!
//! The `crypto.beam` next to beam.wasm, which its crypto NIFs go with, is embedded too.
//!
//! Also records the ERTS version beam.wasm was built from (AMPOULE_ERTS_VSN, default the
//! `erts_vsn` file next to beam.wasm), which releases must match, and the target name used for stubs.

#[path = "src/engine.rs"]
mod engine;
#[path = "src/engine_target.rs"]
mod engine_target;

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let target = std::env::var("TARGET").expect("TARGET");
    println!("cargo:rerun-if-env-changed=AMPOULE_BEAM");
    println!("cargo:rerun-if-env-changed=AMPOULE_ERTS_VSN");

    let beam = std::env::var_os("AMPOULE_BEAM").map(PathBuf::from).unwrap_or_else(|| manifest.join("../build/engine/beam.wasm"));
    println!("cargo:rerun-if-changed={}", beam.display());
    let wasm =
        std::fs::read(&beam).unwrap_or_else(|e| panic!("{}: {e}\nbuild the engine first (`elixir scripts/engine.exs`) or set AMPOULE_BEAM", beam.display()));
    let packed = engine_target::precompile(&wasm, &target).unwrap_or_else(|e| panic!("precompiling beam.wasm: {e:?}"));
    std::fs::write(out.join("beam.cwasm.zst"), packed).expect("writing the engine");

    let crypto = beam.with_file_name("crypto.beam");
    println!("cargo:rerun-if-changed={}", crypto.display());
    std::fs::copy(&crypto, out.join("crypto.beam"))
        .unwrap_or_else(|e| panic!("{}: {e}\nbuild the engine again (`elixir scripts/engine.exs`)", crypto.display()));

    let erts_vsn = std::env::var("AMPOULE_ERTS_VSN").ok().unwrap_or_else(|| {
        let file = beam.with_file_name("erts_vsn");
        println!("cargo:rerun-if-changed={}", file.display());
        std::fs::read_to_string(&file)
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|e| panic!("{}: {e}\nset AMPOULE_ERTS_VSN or build the engine with scripts/engine.exs", file.display()))
    });
    println!("cargo:rustc-env=AMPOULE_ERTS_VSN={erts_vsn}");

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
