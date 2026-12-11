//! The wasmtime configuration, for packing, which precompiles the engine, and for running it:
//! precompiled code only loads into an engine configured identically. Nothing here needs
//! Cranelift, so a runtime built without it (`--no-default-features`) loads the same precompiled code;
//! `engine_target` holds what only compiling needs. Exceptions carry setjmp/longjmp for
//! NIFs that use them (compiled with -mllvm -wasm-enable-sjlj).

pub fn config() -> wasmtime::Config {
    let mut cfg = wasmtime::Config::new();
    cfg.wasm_threads(true).shared_memory(true).wasm_exceptions(true).max_wasm_stack(8 << 20).async_stack_size(9 << 20);
    cfg
}
