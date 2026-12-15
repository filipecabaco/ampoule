# How it works

`ampoule` carries the BEAM compiled to `wasm32-wasip1-threads` and precompiled to native code with
wasmtime. It is also the operating system the release runs on: WASI preview 1,
`wasi.thread-spawn`, host sockets, host processes, a mount table and a generated `/proc`,
implemented in Rust over one fd table that every wasm thread shares.

## The binary

Packing appends the app to a copy of the lean runtime:

```text
[ampoule][rootfs image][engine?][manifest JSON][rootfs len][engine len][manifest len]["AMPOULE1"]
```

On arm64 macOS the same bytes after `[ampoule]` go in a Mach-O section, `__SUI,__ampoule`, placed
before `__LINKEDIT`, and the binary is signed ad hoc over all of it. A signature has to be the last
thing in a Mach-O, so an appended payload fails `codesign --strict` and can never carry a Developer
ID or be notarized; in a section it can. To ship a packed app signed and notarized:

```console
codesign --force --options runtime --timestamp \
  --entitlements entitlements.plist --sign "Developer ID Application: …" my_app-aarch64-darwin
```

with `com.apple.security.cs.allow-unsigned-executable-memory` in `entitlements.plist`: the
hardened runtime otherwise refuses to make the precompiled engine executable, and the app is killed
at start. Under the hardened runtime the engine cache (`native_cache`) is skipped, because no
entitlement lets it run code mapped from an unsigned file; the engine loads in memory instead.

- The rootfs image is the pruned release, one zstd frame per file, with an index read at startup.
  Every frame is compressed with a zstd dictionary trained on the release's own files and stored
  in the image, so the many small `.beam` files share what they have in common and each file is
  still read on its own.
- The engine section is the engine of the OTP major the release was built with, precompiled for the
  binary's target. `ampoule` carries one for each major as portable wasm. When the app has NIFs,
  it is relinked with them first. With it goes OTP's `crypto` module of the same patch release,
  which runs instead of the release's, because its NIFs are the engine's.
- The manifest is the release's name and versions, whether it includes Elixir, the NIFs, and
  `ampoule.toml` as packed: commands, `serve`, `main`, environment defaults, the network and
  process policy, distribution, mounts, `home` and the VM settings.

## Starting

At start, the binary finds its payload, loads the precompiled engine (from the [engine
cache](reference/runtime.md#the-engine-cache) after the first start), makes the run's private
directory, sets up the mount and fd tables, and runs `_start` on a host thread. Each pthread the
guest creates becomes a host thread with its own instance of the module, sharing the same memory
and fd table.

The run's directory is new for each run and only its user can enter it. It holds the app's `/tmp`
and, beside it, the runtime's own files, which the app sees read-only. Each host mount is opened
once here and kept open: a guest path is walked from that directory one component at a time, so
what a mount is cannot change while the app runs. Mounts that would let the app write what is
read-only to it, through another mount, stop the start with an error. See [What the app
sees](reference/sandbox.md).

Code running in wasm cannot receive signals, so a dedicated host thread catches them and writes
them into ERTS's signal-dispatcher pipe, where OTP's `erl_signal_server` handles them.
`tcgetattr` and `tcsetattr` are runtime calls too, limited to the binary's own terminal, so an app
can switch it to raw mode; the runtime restores it at exit (see
[Terminals](reference/running.md#terminals)).

[CONTRIBUTING.md](../CONTRIBUTING.md) maps the runtime's source files and explains how the engine
is built.
