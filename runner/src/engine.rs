//! The wasmtime configuration, for packing, which precompiles the engine, and for running it:
//! precompiled code only loads into an engine configured identically. Nothing here needs
//! Cranelift, so a runtime built without it (`--no-default-features`) loads the same precompiled code;
//! `engine_target` holds what only compiling needs. Exceptions carry setjmp/longjmp for
//! NIFs that use them (compiled with -mllvm -wasm-enable-sjlj).

use serde::{Deserialize, Serialize};

/// What the engine is compiled for: `[engine] mode` in ampoule.toml. Code compiled for one mode
/// only loads into an engine configured for the same one, so a binary carries its mode in the
/// manifest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The fastest start: function tables fill in as calls first reach each entry.
    #[default]
    Startup,
    /// Faster code once running, 2-5% on interpreter-bound work, for about 8 ms more at each
    /// start: tables are filled when the engine starts, so an indirect call (a function pointer,
    /// which ERTS calls through everywhere) skips the check for an entry not filled in yet.
    Throughput,
}

impl Mode {
    /// As ampoule.toml spells it.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Startup => "startup",
            Mode::Throughput => "throughput",
        }
    }
}

pub fn config(mode: Mode) -> wasmtime::Config {
    let mut cfg = wasmtime::Config::new();
    cfg.wasm_threads(true).shared_memory(true).wasm_exceptions(true).max_wasm_stack(8 << 20).async_stack_size(9 << 20);
    if mode == Mode::Throughput {
        cfg.table_lazy_init(false);
    }
    cfg
}
