//! The configuration for compiling an engine for a target (Cranelift settings): what `ampoule`
//! does when it packs, with the `compiler` feature.

/// The configuration for precompiling the engine for `triple` (a Rust target triple), on whatever
/// machine builds it. Naming a target gives Cranelift only that architecture's baseline, so the
/// features every machine of the target has are switched on here:
///
/// - aarch64-apple-darwin: LSE, single-instruction atomics, which every Apple Silicon CPU has.
///   The baseline (ARMv8.0) turns each atomic into a load/store-exclusive loop, and ERTS is
///   atomic-heavy: LSE is about 10% on interpreter-bound code. Linux aarch64 keeps the baseline,
///   which ARMv8.0 cores such as the Raspberry Pi 4's need.
pub fn for_target(triple: &str) -> wasmtime::Result<wasmtime::Config> {
    let mut cfg = crate::engine::config();
    cfg.target(triple)?;
    if triple == "aarch64-apple-darwin" {
        // SAFETY: the flag names a CPU feature every machine this triple runs on has; wasmtime
        // also checks the host has it before running code compiled with it.
        unsafe {
            cfg.cranelift_flag_enable("has_lse");
        }
    }
    Ok(cfg)
}

/// What decides whether code compiled for `triple` loads in a runtime: wasmtime's hash of every
/// setting and CPU flag that changes compiled code, as a SHA-256. The engine cache keys on it, so
/// a setting that does not come from this executable alone (one a project picks, say) can never
/// hand back code compiled under another.
pub fn compatibility(triple: &str) -> wasmtime::Result<[u8; 32]> {
    compatibility_of(&for_target(triple)?)
}

fn compatibility_of(cfg: &wasmtime::Config) -> wasmtime::Result<[u8; 32]> {
    use sha2::Digest;
    use std::hash::Hash;

    /// A `Hasher` that feeds SHA-256. `finish` is never read: the digest is.
    struct Sha(sha2::Sha256);
    impl std::hash::Hasher for Sha {
        fn write(&mut self, bytes: &[u8]) {
            self.0.update(bytes);
        }
        fn finish(&self) -> u64 {
            0
        }
    }

    let engine = wasmtime::Engine::new(cfg)?;
    let mut h = Sha(sha2::Sha256::new());
    engine.precompile_compatibility_hash().hash(&mut h);
    Ok(h.0.finalize().into())
}

/// beam.wasm compiled to native code for `triple`, as a binary carries it: the SHA-256 of the
/// native code, then the code zstd-compressed. The digest is what the runtime checks a cached
/// copy against before mapping it as code (native_cache), so it has to come from here, with the
/// code, and not from the cache.
pub fn precompile(wasm: &[u8], triple: &str) -> wasmtime::Result<Vec<u8>> {
    use sha2::Digest;
    let native = wasmtime::Engine::new(&for_target(triple)?)?.precompile_module(wasm)?;
    let mut packed = sha2::Sha256::digest(&native).to_vec();
    // Level 19: about 11% smaller than 9 for the same decompression time at startup; only the
    // first pack pays (a few seconds), and the next ones find it in the cache.
    packed.extend(zstd::bulk::compress(&native, 19)?);
    Ok(packed)
}

#[cfg(test)]
mod tests {
    use super::{compatibility, compatibility_of};

    #[test]
    fn a_setting_that_changes_compiled_code_changes_the_compatibility() {
        let base = crate::engine::config();
        let mut eager = crate::engine::config();
        eager.table_lazy_init(false);
        assert_eq!(compatibility_of(&base).unwrap(), compatibility_of(&crate::engine::config()).unwrap());
        assert_ne!(compatibility_of(&base).unwrap(), compatibility_of(&eager).unwrap());
    }

    #[test]
    fn each_target_has_its_own_compatibility() {
        let darwin = compatibility("aarch64-apple-darwin").unwrap();
        assert_eq!(darwin, compatibility("aarch64-apple-darwin").unwrap());
        assert_ne!(darwin, compatibility("aarch64-unknown-linux-musl").unwrap());
        assert_ne!(compatibility("x86_64-unknown-linux-musl").unwrap(), compatibility("x86_64-apple-darwin").unwrap());
    }
}
