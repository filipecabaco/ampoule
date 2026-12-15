# Contributing to ampoule

## Setup

Everything third-party (wasi-sdk, OTP, OpenSSL) is downloaded at pinned versions with SHA-256
checks and built under `build/`, which is not checked in.

```sh
mise install                 # Erlang/OTP 28 and Elixir (see mise.toml); Rust via runner/rust-toolchain.toml
mise run engine              # build/engines/otp28: ERTS for wasm, and the NIF kit   (elixir scripts/engine.exs)
mise run build               # runner/target/release/ampoule                (cargo build --release)
mise run ios                 # build/ios/otp28: the iOS runtime; macOS with Xcode  (elixir scripts/ios.exs)
mise run lint                # rustfmt, clippy
mise run test                # unit tests
mise run smoke               # pack test/fixture and check the packed app end to end
mise run examples            # the examples' end-to-end suites
```

`mise.toml` points `AMPOULE_WASI_SDK` and `AMPOULE_KIT` at `build/`. Without mise, put OTP 28 and
Elixir on `PATH`, set those two variables, and run the commands in parentheses.

## The engine

`scripts/engine.exs` builds the engine in steps. Each step is skipped while its inputs are unchanged;
`--force` reruns it.

| Step | Builds |
|---|---|
| `sdk` | downloads wasi-sdk to `build/wasi-sdk` |
| `sources` | downloads OTP and OpenSSL |
| `openssl` | OpenSSL for wasm (`build/openssl`) |
| `aos` | `libaos.a` from `engine/ampoule-os` |
| `erts` | ERTS from a fresh OTP tree with `engine/patches` applied (the list for each OTP major is in `engine.exs`) |
| `kit` | `build/engines/otp<major>`: `beam.wasm`, `erts_vsn`, `crypto.beam` and `kit/` |

ERTS is always built from a fresh tree. OTP's Makefiles do not track compiler flags, so objects left
over from an earlier configuration keep its feature macros. The patch also fixes OTP's static crypto
build, which otherwise drops configure's `SSL_FLAGS` and compiles out `CRYPTO_memcmp`, the call every
TLS record goes through.

The emulator is built with link-time optimisation: `-flto` goes to `make` (not to configure's
`CFLAGS`, where OpenSSL's link probe would fail as bitcode) and `--lto-O3` to the link. The kit's
objects are therefore LLVM bitcode, and `kit.json` records the LLVM version that can link them.
`runner/src/engine_target.rs` (`for_target`) holds the CPU features each target's precompiled
engine may assume.

The runner builds two ways. By default it has the `compiler` feature (Cranelift, and the engines):
it packs, precompiling the engine. `cargo build --release --no-default-features` is the lean
runtime, which only loads the precompiled engine in its payload: releases ship it as
`ampoule-<target>`, and packing starts apps from it when it sits next to `ampoule`. Precompiled
code loads into either, since `engine.rs`, the configuration both share, sets nothing
Cranelift-specific. CI lints and builds both, and runs the smoke test and the examples on
the lean runtime.

To change ERTS, unpack OTP somewhere, apply the patch, make the change, and write the patch back with
`git diff` (or `diff -ru`) from the OTP root. `engine/ampoule-os/include/ampoule_os.h` is
force-included into every ERTS and NIF compile. It maps the POSIX calls wasi-libc lacks onto the
`ampoule_os` imports that `runner/src/net.rs` implements.

ERTS gets its carriers (`erl_mseg`) from `aos_pages_alloc` in `engine/ampoule-os/src/aos.c`, not
from wasi-libc's emulated `mmap`, which mallocs and cannot unmap part of a mapping: the patch
points `os_mmap`/`os_munmap` in `erl_mmap.c` at it. It hands out whole wasm pages, tracked in three
bitmaps (pages it grew the memory by, pages in use, free pages still resident), and reuses freed
ranges first-fit, resident ones first. Up to 32 MiB of freed pages stay resident; past that,
freeing a range calls the `discard` import (`runner/src/mem.rs`), which drops the pages on the
host: `madvise(MADV_DONTNEED)` on Linux, a fresh `MAP_FIXED` anonymous mapping over them on macOS,
where `MADV_DONTNEED` leaves them resident. The runtime turns ERTS's per-scheduler segment cache off
(`-MMmcs 0`, in `main.rs`); for an app that turns it back on, the patch has `erl_mseg.c` empty the
cache and retry when the memory limit is reached.

The runner's `build.rs` embeds every engine in `build/engines` (or `AMPOULE_ENGINES`) in `ampoule`,
as compressed wasm. Packing compiles the one a release needs (`runner/src/engines.rs`).

Packing caches the engine relinked with an app's NIFs (`runner/src/cache.rs`). The key covers the
kit, the wasi-sdk and the `ampoule` version, but not the code in `runner/src/nif.rs` that drives
the link: when changing how the engine is linked, pack with `AMPOULE_NO_CACHE=1`, or the old
engine comes back from the cache.
The crates `nif.rs` patches for WASI are cached the same way, by crate and `ampoule` version: when
changing a patch, pack with `AMPOULE_NO_CACHE=1` too.

## Tests

| | What it checks |
|---|---|
| `cargo test` | the runtime's pure logic: paths and mounts, network policy, config, `.beam` stripping, the payload format |
| `scripts/smoke.exs` | packs `test/fixture` (a C NIF) and checks the binary from inside (filesystem, `/proc`, NIF, TCP, TLS) and outside (RSS falling after a memory spike, serving, SIGTERM) |
| `scripts/examples.exs` | each example's `test/e2e` suite against its packed binary |
| `scripts/features.exs` | every feature, each 👍 or 👎: runs the smoke test, `test/features` and the examples, with the Erlang/OTP and Elixir on `PATH` |
| `scripts/realtime.exs` | Realtime's own e2e suite against a packed Realtime (`test/realtime/ampoule.toml`); run by hand |

CI (`.github/workflows/ci.yml`) builds the engine once (`engine.yml`, cached until its inputs
change), then on Linux and macOS:

- `test`: lint, unit tests, the release build and the smoke test.
- `examples`: each example's end-to-end suite as its own job, against the binary `test` built.
  `phoenix_ecto` runs on Linux only, where a Postgres service container is available.
- `features`: every feature on every Erlang/OTP and Elixir of `versions.json`, with one table of
  the results in the run's summary.
- `ios apps`: nightly, or when CI is run by hand, `test/ios_app` released with each Erlang/OTP and
  Elixir of `versions.json`, packed with `--target ios` and booted in a simulator: one macOS job
  per OTP major, which installs each of its pairs in turn (`elixir scripts/ios.exs apps --otp 27`,
  which runs the same on a Mac). Pull requests and main boot each OTP major's iOS runtime once,
  in `ios`.

A feature is a row of `@features` in `scripts/features.exs`, and passes when every test tagged with
it (`@tag feature: "mounts"`) does. One with no test fails, so a new feature needs both a row and a
test: in `test/features`, or in the example that shows it.

### Erlang/OTP and Elixir versions

`versions.json` lists every version ampoule builds and tests. The scripts and every workflow read
it (through `.github/workflows/versions.yml`), and a unit test fails if one pins its own.

| Key | What it is |
|---|---|
| `otp` | the OTP of each major, with its source's SHA-256: an engine (`scripts/engine.exs`) and an iOS runtime (`scripts/ios.exs`) are built from each, and releases ship them all |
| `openssl` | the OpenSSL both link, with its SHA-256 |
| `host` | the OTP and Elixir the tooling runs on; `mise.toml` has the same |
| `matrix` | each OTP and Elixir the features and the iOS apps run on, on Linux: each major's oldest release with the oldest Elixir that runs on it, and its newest with every Elixir |
| `macos` | the features' OTP and Elixir on macOS, where runners are few |

A new release of an OTP major is a new `vsn` and `sha256` under `otp`. A new major also needs a
patch list in `@patches` in both scripts. A new Elixir goes into `matrix`. An engine or iOS runtime
is built with a host Erlang/OTP of its major (`--otp 29`); one is enough to work on.

## Releasing

Bump `version` in `runner/Cargo.toml`, move the `Unreleased` entries in `CHANGELOG.md` under the new
version, and push a `v*` tag. `.github/workflows/release.yml` builds `ampoule` and the lean runtime
for all four targets, with the engines from `engine.yml` and the iOS runtimes from `ios.yml`, and
publishes a GitHub release with:

- `ampoule-<version>-<target>.tar.gz` per target, and the same archive as `ampoule-<target>.tar.gz`
  unpacking to `ampoule/`. Each holds `ampoule`, the lean runtime `ampoule-<target>`,
  LICENSE, NOTICE, README.md and `docs/`.
- the lean runtime on its own as `ampoule-<target>`, for packing for another target.
- the NIF kits and iOS runtimes, as `ampoule-kit-otp<major>.tar.gz` and
  `ampoule-ios-otp<major>.tar.gz`.
- `SHA256SUMS`.

`.github/workflows/pages.yml` publishes `site/` to GitHub Pages on every push to `main`.

## Layout

| Path | |
|---|---|
| `runner/` | the `ampoule` crate |
| `engine/patches/erts-wasi.patch` | changes to OTP's ERTS for WASI |
| `engine/patches/prim-tty-wasi.patch` | prim_tty's terminal support: termios through the runtime, and the built-in terminal description in `engine/ampoule-os/src/term.c` |
| `engine/ampoule-os/` | the C support library and headers linked into ERTS and NIFs |
| `scripts/` | `engine.exs`, `ios.exs`, `smoke.exs`, `examples.exs`, `realtime.exs`; `logo.exs` and `og.exs` for the brand assets |
| `examples/` | example apps with end-to-end suites |
| `site/` | the GitHub Pages site; `site/og.png` is rendered from `assets/og.html` by `scripts/og.exs` (rename it on a redesign: platforms cache it by URL) |
| `test/features/` | the app `features.exs` packs, and its tests |
| `test/fixture/` | the app `smoke.exs` packs |
| `test/realtime/` | the config `realtime.exs` packs Realtime with |
| `build/` | everything generated (not checked in) |

`runner/src`:

| Module | |
|---|---|
| `main.rs` | the packaging CLI and the app entry point: options, release arguments, VM start, the mounts |
| `rundir.rs` | the run's private directory: the app's `/tmp`, the runtime's own files, and removing both |
| `pack.rs` | release pruning, `.beam` stripping, rootfs image, payload layout |
| `nif.rs` | rebuilding NIFs for wasm (Mix and cargo) and relinking the engine |
| `toolchain.rs` | wasi-sdk and kit discovery, and the `ampoule-cc`/`c++` compiler wrapper |
| `config.rs` | `ampoule.toml` and the embedded manifest |
| `cache.rs` | engines kept between packs (relinked with NIFs, or compiled for a target), only in a cache that is the user's alone |
| `fetch.rs` | the lean runtime of another target, downloaded from the same release when packing needs it |
| `ios.rs` | `--target ios`: a release and ERTS for an iPhone or iPad app |
| `dist.rs` | Erlang distribution: node name, cookie, epmd or a fixed port, and the `remote`/`rpc` client |
| `engines.rs` | the engine of each OTP major, and choosing a release's |
| `engine.rs` | wasmtime configuration |
| `engine_target.rs` | Cranelift settings for precompiling the engine for a target (with the `compiler` feature) |
| `kernel.rs` | fd table, mount table, path resolution |
| `hostfs.rs` | host-backed paths, walked one component at a time without leaving the guest's view |
| `wasi.rs` | `wasi_snapshot_preview1` |
| `net.rs` | the `ampoule_os` module: BSD sockets, pipes, `dup`, signal registration |
| `spawn.rs` | host processes: the runtime's stand-in for `erl_child_setup`, and `[process] allow` |
| `shipped.rs` | programs in the release's own `priv/`: extracting them to run, and reading what they were built for |
| `unix.rs` | unix domain sockets at guest paths |
| `ifaddrs.rs` | the host's network interfaces, for `getifaddrs` and interface indexes |
| `fds.rs` | creating host fds close-on-exec, and the lock `fork` takes on macOS |
| `idle.rs` | the `start` supervisor: `--idle-stop` and `--restart` |
| `signals.rs` | host signals forwarded to ERTS |
| `tty.rs` | `tcgetattr`/`tcsetattr` on the app's own terminal, and putting it back at exit |
| `native_cache.rs` | the engine decompressed once and mapped from a file |
| `vmargs.rs` | `-args_file` (a release's `vm.args`), applied as erlexec applies it |
| `policy.rs` | the network policy, and the allowed programs |
| `threads.rs` | `wasi.thread-spawn` and the main thread |
| `proc.rs` | the generated `/proc` |
| `vfs.rs` | the embedded rootfs reader |
| `mem.rs` | access to the shared linear memory, and handing freed pages back to the host |
| `errno.rs` | WASI errno codes and host errno translation |
