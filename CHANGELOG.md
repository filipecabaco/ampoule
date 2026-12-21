# Changelog

All notable changes to ampoule. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.23] - 2026-12-21

### Added

- `mode` in ampoule.toml: `start`'s code loading, `"embedded"` (the default) or `"interactive"`,
  packed with the app instead of set on every run. `--mode` and `AMPOULE_MODE` still override it.

## [0.1.22] - 2026-12-20

### Added

- `--memory-report SECS` (`AMPOULE_MEMORY_REPORT`): with `start`, a line on stderr every `SECS`
  seconds with where the VM's memory goes (`erlang:memory()`'s parts, the peak, and the three
  processes that hold the most). Off by default.

### Changed

- The compiled-engine cache keys on every setting the engine is compiled under (wasmtime's
  compatibility hash), not only on the `ampoule` executable. The first pack after upgrading
  compiles the engine again.
- Distribution needs a cookie from `--cookie-file`, `RELEASE_COOKIE` or `cookie_file` in
  `[distribution]`. The release's own `releases/COOKIE` is no longer a fallback. Without a
  cookie, a distributed command stops at start and says how to set one.
- A read-only mount inside a directory that another mount makes writable is refused at start. The
  error names the mounts and what to change.
- When a writable mount (or `--tmp`) contains the system temp directory, as `$PWD` does for an app
  started from `/tmp`, the run's directory goes in `$XDG_RUNTIME_DIR` or `~/.cache/ampoule/run`
  instead; with nowhere outside the app's reach, the runtime refuses to start and says so.
- With `[network] listen` set, a TCP listener on an ephemeral port (port 0) is refused, as one on
  any port outside the list is. Distribution with `epmd = "host"` and no fixed port still listens
  on one.
- With `--listen-host`, a bind to any other address but loopback is refused.
- The app can no longer change the permissions or times of a mount point, `/dev/null` included:
  `chmod` and `touch` on one fail with `:eperm`.
- `--deny-connect` is documented as what it is, a blocklist of exact addresses rather than a
  firewall.

### Fixed

- `--target ios`: a release built with another patch release of OTP than the iOS runtime's (`28.0`
  against `28.5.0.9`) no longer fails to boot with `Function not found crypto:...` when it uses
  `crypto`. The runtime now carries the `crypto.beam` matching its crypto NIF, and packing puts it
  in place of the release's. A runtime from before this keeps the release's own, with a warning.

### Security

- Each run's private directory is now `$TMPDIR/ampoule-<pid>-<random>`, created new with mode 0700
  and checked to belong to the user, instead of a name derived from the pid alone that could
  already exist. The app's `/tmp` (`tmp/`) and the runtime's own files (`rt/`, read-only at
  `/tmp/.ampoule`) are side by side in it, so nothing written in `/tmp` reaches the runtime's
  files under any spelling of their names, on case-insensitive file systems included. Those files
  are created new, never through an existing name.
- Each mount is opened once at start and kept open, and guest paths are walked from it, so
  renaming or replacing a mount's host path while the app runs does not change what the mount is.
  A file mount whose name is replaced by a symlink is not followed.
- On macOS, binding or connecting a unix socket by path no longer races with the app's renames
  and links in its mounts.
- Programs the app starts no longer receive the dynamic loader's variables (`LD_*`, `DYLD_*`).
- Packing leaves the release's `releases/COOKIE` out of the binary.
- Packing uses `~/.cache/ampoule` only while it is the user's alone (owned by them, not a symlink,
  writable by nobody else), and checks a kept lean runtime against its `SHA256SUMS` each time it
  is used.
- Third-party GitHub Actions are pinned by commit, and release builds leave the build machine's
  paths out of the binaries.

## [0.1.21] - 2026-12-14

### Fixed

- A packed binary started in `/` (an agent host's default) no longer mounts the whole disk for
  `$PWD`, which hid the app's own files and made starting a program from `priv` fail with
  `eacces`. A packed mount of `/` is left out.

## [0.1.20] - 2026-12-14

### Fixed

- A packed binary started without PWD, as an editor or an agent host starts one without a shell,
  no longer fails with "`$PWD`: PWD is not set": `$PWD` in `[[mounts]]`, and the PWD the app is
  given, fall back to the directory it was started in.

## [0.1.19] - 2026-12-13

### Added

- Terminal UIs: on a terminal, OTP's raw mode works (`:shell.start_interactive({:noshell, :raw})`,
  used by Breeze and Termite). Keys arrive as they are pressed, window resizes reach the app
  (SIGWINCH), and the terminal is put back as it was however the binary ends, Ctrl-C included. On
  pipes and under `TERM=dumb` nothing changes. Raw mode needs OTP 28 or later. See
  [Terminals](docs/reference/running.md#terminals).

### Changed

- An app that can write to the engine cache through its own mounts (one that mounts `$PWD`
  read-write, run from the home folder, say) still loads the engine in memory, but no longer says
  so at every start unless a cache directory was asked for (`native_cache`, `--native-cache` or
  `AMPOULE_NATIVE_CACHE`), as under macOS's hardened runtime.

## [0.1.18] - 2026-12-11

### Added

- Releases built with Erlang/OTP 27, 28 and 29 pack. `ampoule` finds which one built a release, and
  the packed app carries that engine only. `--target ios` takes all three too.

### Changed

- The lean runtimes no longer carry an engine: packing compiles it, once for each OTP major and
  target. The bare `ampoule-<target>` download no longer packs on its own.
- The iOS runtime is no longer in the macOS archives: `--target ios` downloads the one for the app's
  OTP major (`ampoule-ios-otp<major>.tar.gz`) the first time, and runs on Linux too.
- The install script adds only this machine's runtime; packing downloads another platform's the first
  time. `AMPOULE_ALL_RUNTIMES=1` adds them all up front, as before.
- Apps with NIFs carry one engine instead of two.
- The NIF kit is no longer in the release archives: packing an app with NIFs downloads the one for
  its OTP major (`ampoule-kit-otp<major>.tar.gz`), or `ampoule setup` all of them.

### Fixed

- Releases built with an older patch release of OTP 28 than the engine's: their `crypto` did not
  load.
- C++ NIFs build again.

## [0.1.17] - 2026-12-04

### Added

- `[nifs.<app>]` in `ampoule.toml` sets the cargo features (`features`, `default_features`) of an
  app's Rust NIF for its wasm build.

### Changed

- Rust NIF builds are kept in `~/.cache/ampoule/rust/`, one directory per project and app, so
  repacking recompiles only the NIF.

### Fixed

- `:io.columns/0` and `:io.rows/0` return the terminal size instead of `{:error, :enotsup}`.
- `IO.ANSI.enabled?/0` and `:prim_tty.isatty/1` are true when stdio is a terminal.
- Rust NIFs pack on Rustler 0.39.

## [0.1.16] - 2026-11-25

### Security

- The engine is built from Erlang/OTP 28.5.0.9 (ERTS 16.4.0.8), up from 28.5.0.4. The patch
  releases in between fix CVEs in `ssh` (packet alignment, `max_channels` not enforced for session
  channels) and `public_key`/`ssl` (X.509 basic-constraints checks on v1/v2 certificates in a CA
  position), among others; a packed release now runs on the fixed VM. Releases must be built with
  OTP 28.5.0.9 to match. The source tarball's SHA-256 is the one OTP publishes in `SHA256.txt`.
- The toolchain moves to Elixir 1.20.5, which fixes CVEs in `URI.parse` and JSON integer decoding.

## [0.1.15] - 2026-11-23

### Added

- Packed arm64 macOS apps can be signed with a Developer ID and notarized. The payload goes in a
  Mach-O section (`__SUI,__ampoule`, written with Deno's `libsui`) and the binary is signed ad hoc
  over all of it, where the appended payload failed `codesign --strict` ("main executable failed
  strict validation"). The runtime is linked with `-headerpad 0x1000` so the section's load
  command fits, and packing refuses a runtime without that room rather than overwrite its code.
  Linux and x86_64 macOS binaries are still appended. See `docs/how-it-works.md` for the
  entitlement a signed app needs.

### Changed

- Under macOS's hardened runtime the engine cache is skipped: the kernel will not run code mapped
  from an unsigned file, so it only failed and left an `.unusable` file at every start. An explicit
  cache directory says why.

## [0.1.14] - 2026-11-13

### Added

- `ampoule setup` installs what NIFs need into the cache (`~/.cache/ampoule`, or under
  `$XDG_CACHE_HOME`): the pinned, checksummed wasi-sdk 34 in `wasi-sdk-34.0/`, and the engine kit
  taken from this version's release in `kit-<erts>/`. Packing does the same by itself when either
  is missing, so a project in any directory needs no `AMPOULE_WASI_SDK` or `AMPOULE_KIT`;
  `AMPOULE_NO_FETCH=1` turns that off. A development build has no release to take the kit from, and
  still needs `AMPOULE_KIT`.

### Changed

- When the wasi-sdk or the engine kit cannot be found, the error lists every place `ampoule` looked
  and the ways to fix it: `ampoule setup`, or `AMPOULE_WASI_SDK` / `AMPOULE_KIT`.
- The packaging reference lists `ampoule setup`, and says `AMPOULE_NO_FETCH` covers the NIF
  toolchain downloads too.
- `docs/limitations.md` states the speed cost: compiled code runs 1.5 to 20x slower than under
  OTP's JIT, because the engine is an interpreter, with the measurements and how much of it is the
  JIT against any interpreter. A clean stop takes about a second natively too, so the limitation
  no longer says it takes a second longer.

## [0.1.13] - 2026-11-02

### Added

- An install script: `curl -fsSL https://filipecabaco.github.io/ampoule/install.sh | sh` detects
  the machine, installs the release's archive into `~/ampoule`, adds every other platform's lean
  runtime so `--target` packs for any of them offline, and checks each file against the release's
  `SHA256SUMS`. `AMPOULE_VERSION`, `AMPOULE_HOME` and `AMPOULE_ALL_RUNTIMES=0` change what it
  installs; it needs no sudo and edits no shell profile.
- `ampoule release --target T` downloads the lean runtime for `T` when `ampoule-T` is not next to
  `ampoule`: from `ampoule`'s own release, checked against its `SHA256SUMS`, and kept in
  `~/.cache/ampoule/runtimes/<version>/` for the next pack. Packing for another platform no longer
  needs a manual download. `AMPOULE_NO_FETCH=1` turns it off, and `AMPOULE_RELEASES` points at a
  mirror.

### Changed

- The site's steps are download, pack and run: the install one-liner, `ampoule release --target`,
  then copying the file and running `serve`. The platform choices are gone, since the installer
  finds the machine. The social card shows the same three steps.

## [0.1.12] - 2026-11-02

### Added

- `[[mounts]]` in `ampoule.toml`: the mounts an app always needs, packed into the binary. `host`
  and `guest` expand `~`, `$VAR` and `${VAR}` where the binary runs, so `host = "$PWD"` or
  `host = "~/.config/my_cli"` follow the user; an unset variable is an error. `create = true`
  creates a missing host directory with mode `0700`; `ro = true` mounts it read-only. `--mount` and
  `AMPOULE_MOUNTS` replace the packed mounts, and `info` lists them.
- `home = "host"` in `ampoule.toml`: the app's `HOME` and init's `-home` are the host's `HOME`
  instead of its `/tmp`, and host programs get the host's `HOME` too. With both, a packed CLI that
  works in the current directory and keeps its configuration in `~/.config` needs no wrapper
  script.
- `main` in `ampoule.toml` (#31): the app owns the whole command line, so `my_cli pull o11y/x`
  needs no command word. A function name (`MyCli.main`, `my_cli:main`) is called directly, as an
  escript's `main` is, without the Elixir parser and evaluator: about 7 ms (6%) faster to start
  than the same function as a custom command. Any other `main` is evaluated as a `[commands]` entry.
- `--vm` as the first argument reaches the runtime's own commands and options (`my_cli --vm info`,
  `my_cli --vm start`). It works whether or not the app sets `main`.

### Changed

- Starts are about 40 ms faster on aarch64 (Apple silicon, Graviton). Each start checks the engine
  cache file against its SHA-256, and sha2 0.10 used the ARMv8 SHA instructions only with its `asm`
  feature: it hashed the 17 MiB engine in software, in about 60 ms. sha2 0.11 detects the
  instructions at run time, and the check takes about 10 ms. x86_64 already used SHA-NI.
- In a release without Elixir, `eval`, `[commands]` entries and `rpc` take about 75 ms instead of
  about 1.08 s: they end with `halt()`, not `init:stop()`. Under the runtime, `init:stop()` waited a
  full second in kernel's `user_sup` before it killed the user process. Elixir releases already
  halted.
- The documentation is in `docs/`: a getting-started guide, guides for deploying, web apps, CLIs,
  NIFs, clustering and iOS, and a reference for every command, option and `ampoule.toml` key. The
  README is the overview, and the release archives include `docs/`.

## [0.1.11] - 2026-11-01

### Added

- Network interfaces: `:inet.getifaddrs/0` lists the host's (names, flags, IPv4 and IPv6 addresses
  with netmasks, broadcast and point-to-point addresses), as the app's sockets are host sockets. It
  answered `{:ok, []}` before. `if_nametoindex` and `if_indextoname` work too, for NIFs and for
  scoped IPv6 addresses. An app can now find its own address instead of being told it.

## [0.1.10] - 2026-11-01

### Added

- `native_cache` in `ampoule.toml`, `--native-cache`, `AMPOULE_NATIVE_CACHE`: where the engine
  cache (below) lives: `auto` (the default), `off` (nothing ever written, for a board whose storage
  should not wear), or a directory, which instances of the same binary on one host can share so the
  kernel keeps one copy of the engine for all of them. Packed into the binary, overridden where it
  runs.
- `--mode embedded|interactive` (`AMPOULE_MODE`): how `start` loads the release's code. `embedded`,
  the default as before, loads every module at boot, as `mix release` does; `interactive` loads
  each on first use, a smaller VM for an app that uses little of what it ships.

### Changed

- The engine is mapped from a file instead of decompressed into memory at every start. The first
  start writes it, decompressed, to `AMPOULE_NATIVE_CACHE`, systemd's `CACHE_DIRECTORY`,
  `$XDG_CACHE_HOME/ampoule/native` or `~/.cache/ampoule/native` (about 17 MiB per engine, the four
  most recently used kept); later starts skip the decompression, and the engine's pages are clean
  and shared instead of about 16 MiB private to each VM. A file is only run when its bytes match the
  SHA-256 the binary carries for its engine, from a directory and file of the user's own that
  nobody else can write; a damaged file is written again. A read-only or `noexec` directory falls
  back to loading in memory and says why. `AMPOULE_NO_CACHE=1` turns it off. Never mount the
  directory read-write into an app: a VM whose own mounts can write it does not use it.
- The memory alarm looks every 5 seconds instead of twice a second while memory is below half the
  alarm level, so an idle VM spends next to nothing on it; in that range the alarm can come up to 5
  seconds late. Without a memory limit to measure against, it no longer looks at all.
- The precompiled engine a binary carries (built in, or relinked with NIFs by `pack`) now starts with
  the SHA-256 of its native code. Stubs must still be of the packing `ampoule`'s version.

### Fixed

- Multicast works: joining and leaving a group (`add_membership`, `drop_membership`, over IPv4 and
  IPv6), and the multicast interface, TTL or hop limit and loop flag, reach the host. They were
  accepted and ignored before, so a join answered `:ok` and the app heard nothing sent to the group.
  An IPv6 link-local group is sent to by naming the interface in the destination's scope
  (`%{family: :inet6, addr: group, port: port, scope_id: index}`).
- The arguments after a command reach the app: `<binary> migrate --dry-run` and
  `<binary> eval EXPR a b` start it with them as `System.argv()` (`init:get_plain_arguments()`
  without Elixir), so a packed binary works as a CLI without a wrapper script. They were dropped
  before ([#23](https://github.com/filipecabaco/ampoule/issues/23)).

## [0.1.9] - 2026-10-30

### Added

- `ampoule pack --target ios`: a release for an iPhone or iPad app. A device forbids the child
  process and the executable memory a packed binary needs, so the app links ERTS in instead
  (`liberlang.xcframework`: the emulator, OTP's crypto and asn1 NIFs, and OpenSSL, for devices and
  the Apple Silicon simulator) and boots the release from `<name>-ios/release/` by calling
  `erl_start` on a thread of its own. Native code outside OTP is refused unless `--allow-native`.
- `scripts/ios.exs` (`mise run ios`) builds that runtime, from the same OTP and OpenSSL as the
  engine; the macOS release archives carry it as `ios/`, and `AMPOULE_IOS_RUNTIME` points at another.

## [0.1.8] - 2026-10-22

### Changed

- Packed binaries are about 12% smaller (examples/francis: 13.4 MiB in 0.1.7, 11.8 MiB now; c_nif
  17.0 → 15.1 MiB), with the same startup and throughput:
  - The release image is compressed with a zstd dictionary trained on the release's own files and
    stored in the image, so its many small `.beam` files share what they have in common; every file
    is still its own frame, read when the app opens it (francis: 5.2 → 4.6 MiB).
  - The precompiled engine is compressed at zstd level 19 instead of 9 (0.6 MB smaller; decompressing
    takes the same time). Packing an app with NIFs takes about 3 s longer per target.
  - The lean runtime leaves out wasmtime's `addr2line` and `demangle`, which only make a native
    backtrace of the runtime itself readable (0.4 MB). The full `ampoule` keeps them.
- The release image format is `RTFS0002` (the dictionary); images of the earlier format still read.

## [0.1.7] - 2026-10-21

### Added

- Programs the release ships in its own `priv/` directories run, by default without
  `[process] allow`: `System.cmd(Path.join(:code.priv_dir(:my_app), "bin/tool"), args)` and
  `{:spawn_executable, ...}` ports work as on a native release. The first start extracts the app's
  whole `priv/` to the private `/tmp` (`.ampoule/priv/<app>-<vsn>/`, same layout and modes, once per
  run) and runs the program on the host from there. `[process] priv = false` turns it off.
- Packing keeps `.sh` scripts under `priv/`, and warns when an executable in an app's `priv/` is
  built for another OS or CPU than the target (ELF and Mach-O, universal binaries included).
- Erlang distribution. `--node NAME` (`RELEASE_NODE`, or `[distribution]` in `ampoule.toml`) starts
  the app as a distributed node that clusters with other packed nodes and with native ones. By
  default no epmd is needed: every node listens on one distribution port (9100) and reaches its
  peers there, OTP's `-erl_epmd_port`; `epmd = "host"` registers with an epmd running on the host
  instead. The cookie comes from `--cookie-file`, `RELEASE_COOKIE`, `cookie_file` or the release's
  own, and is never printed. The distribution port is allowed by `--listen` and mapped by
  `--port-map`; peers are reached through `--rewrite-connect` and `--deny-connect`. See
  `examples/cluster`.
- `remote` and `rpc EXPR` attach a shell to a running node, or evaluate an expression there, as a
  release's `bin/<name> remote` and `rpc` do.

### Changed

- Packed binaries are about 11 MiB smaller (examples/francis: 24.6 MiB in 0.1.6, 13.4 MiB now).
  They start from the lean runtime, `ampoule` built without the Cranelift compiler, which a packed
  app never uses (8.4 MiB): releases ship it next to `ampoule` in the archive and as the bare
  `ampoule-<target>`, and packing uses it when it sits next to `ampoule`, refusing one from another
  release. The runtime is also stripped of symbols (2.8 MiB).
- The app sees `/tmp/.ampoule`, the runtime's own files (the sys.config overlay, the source of
  `/etc/hosts`, extracted `priv/` programs), read-only.
- `vm.args` flags `-name`, `-sname` and `-setcookie` are still left out with a warning, which no
  longer shows the cookie; `-hidden`, `-proto_dist`, `-epmd_module` and `-dist_listen` apply when
  the node is distributed, and `-erl_epmd_port` sets its port.

### Fixed

- Memory the VM freed never went back to the host: after a spike the process's RSS stayed at its
  peak until the VM stopped, since wasm memory cannot shrink and wasi-libc's `malloc` keeps what it
  frees. ERTS's carriers now come from an allocator of whole wasm pages in the engine
  (`engine/ampoule-os`), and the pages of a carrier ERTS releases are dropped on the host
  (`madvise(MADV_DONTNEED)` on Linux, a fresh mapping on macOS) and reused for later carriers. After
  holding and freeing 1 GiB of binaries, RSS goes back to about 115 MiB (idle: 94 MiB), where it
  stayed at about 1.1 GiB, three spikes in a row (Apple M5 Pro). Carriers come from `erl_mseg`
  again, so the `-M<A>mmmbc 0 -M<A>mmsbc 0` defaults from 0.1.1 are gone; the VM's address space
  still stays at the size a spike reached, counted against `--memory-max`.

## [0.1.6] - 2026-10-20

### Added

- NIFs in the project's own C or C++ code (`c_src/` with `elixir_make`, or any Mix compiler that
  runs `$(CC)`) are rebuilt for wasm when packing, as the project's own Rust NIFs in `native/`
  already were. Before, packing failed with "neither a dependency nor has native/".
- The engine relinked with an app's NIFs is cached in `~/.cache/ampoule/engines/`, keyed by a
  hash of everything the link reads, so packing again with the same NIFs skips the link and gives
  the same binary (examples/c_nif: 13.1 s → 1.3 s; rustler 16.9 s → 4.6 s; sqlite 22.2 s → 10.6 s,
  the rest being SQLite's build). `AMPOULE_NO_CACHE=1` turns it off.
- Packing for another target finds that target's runtime (`ampoule-<target>` from a release) next
  to the `ampoule` binary when neither `--stub` nor `AMPOULE_STUBS` names one, so
  `ampoule release --target x86_64-linux` works after downloading it there.
- Releases also publish each archive as `ampoule-<target>.tar.gz`, unpacking to `ampoule/`, so
  `releases/latest/download/ampoule-<target>.tar.gz` always installs the newest version with its
  NIF kit.

### Fixed

- NIF dependencies built by `elixir_make` with precompiled binaries (`cc_precompiler`, as exqlite
  uses) are built from source when packing; they used to download a library built for the host
  and fail with "no wasm archive".
- SQLite's amalgamation builds under WASI inside a NIF: memory-mapped I/O is off (it did not
  compile with `__linux__` defined), and loading extensions, which WASI leaves out, returns an
  error instead of failing to link. exqlite now packs; see `examples/sqlite`.

## [0.1.5] - 2026-10-20

### Changed

- Faster. Measured on examples/francis (Apple M5 Pro, against v0.1.4): HTTP throughput +30% with
  25% less CPU per request, and interpreter-bound Erlang 12–14% faster.
  - Bounds checks on the guest's memory no longer take wasmtime's memory lock, which every
    scheduler thread contended for on every system call.
  - The engine is built with link-time optimisation (`-O3`, `--lto-O3`); `beam.wasm` is 9.7%
    larger.
  - The macOS arm64 engine is compiled for LSE, the single-instruction atomics every Apple Silicon
    CPU has. Linux arm64 keeps the ARMv8.0 baseline, so ARMv8.0 cores still run it.
- Packing an app with NIFs needs wasi-sdk 34 exactly: the engine kit is now LLVM bitcode, and
  `ampoule` stops with a clear message when the wasi-sdk's LLVM differs. Relinking takes about 12 s
  instead of 1 s.

## [0.1.4] - 2026-10-20

### Added

- Host programs: ports, `System.cmd/3` and `:os.cmd/1` start the host programs listed in
  `[process] allow` in `ampoule.toml` (or `--allow-exec`, `AMPOULE_ALLOW_EXEC`), on macOS and
  Linux. Names are looked up on `PATH`, and `*` allows everything on it. Each allowed program is
  mounted read-only at its host path, so `System.find_executable/1` finds it. Nothing is allowed by
  default, and a program outside the list fails with `:eacces`.
- Unix domain sockets: `{:local, path}` with `gen_tcp` and `gen_udp`, at the app's own paths. A
  socket the app binds lands in a directory it may write; it can connect to sockets its mounts show,
  host services included. Abstract names are refused.
- The memory alarm: `start` sets OTP's `{:system_memory_high_watermark, []}` through
  `:alarm_handler` at 80% of the VM's memory limit and clears it 10 points lower (`memory_alarm`,
  `--memory-alarm`, `AMPOULE_MEMORY_ALARM`). `/proc/meminfo` reports the limit as `MemTotal`.
- `restart = "on-failure"` (`--restart`, `AMPOULE_RESTART`): `start` starts a VM that exits non-zero,
  out of memory included, again after a backoff, keeping its listeners open in between; after 5
  failures in 5 minutes it exits with the VM's status.

- `File.chmod/2` (and `:file.write_file_info/2`'s mode) sets the mode of the host file behind a
  writable path; it failed with `:enosys`. setuid and setgid bits are dropped, so a guest running
  as root cannot leave a setuid-root program where the host can run it.

### Fixed

- `System.pid/0` (`os:getpid/0`) is the host pid of the process running the VM, which `ps` lists and
  `kill` reaches; it was always `"42"`, wasi-libc's stand-in.
- `File.stat/1` reports permission bits (`mode`) for files the app can see; it reported only the
  file type.
- `dup/1` works for NIFs; wasi-libc's returned `ENOTSUP`.
- `File.mkdir/1` on an existing mount point, `/app` or a directory joining mounts returns `:eexist`
  instead of `:erofs` or `:ebusy`, so `File.mkdir_p/1` works for paths that already exist there.

## [0.1.3] - 2026-10-15

### Added

- `--idle-stop TIME` (`AMPOULE_IDLE_STOP`, `idle_stop` in `ampoule.toml`): `start` stops the VM after
  `TIME` without connections and starts it again on the next one, holding the app's listening
  sockets so no connection is refused. An idle Realtime drops from about 150-250 MB to 2 MB; the
  next request wakes it in 0.3-0.8 s.

## [0.1.2] - 2026-10-15

### Fixed

- Every packed app kept a heap copy of its whole binary (about 33 MB for Realtime) for its lifetime.
  The runtime now maps the binary read-only: only the parts read stay resident, as clean file-backed
  pages the OS can reclaim and share between instances. Realtime's resident memory drops by about
  20 MB on Linux and macOS, with no change in boot time.

## [0.1.1] - 2026-10-14

### Fixed

- VM flags could only come from the release's `vm.args`, and scheduler counts relative to the
  processor count (`+S :4`, `+S -2`) failed or meant one processor, which is all the VM sees inside
  wasm. Flags can now also be set with `vm_args` in `ampoule.toml` and with `--vm-args` /
  `AMPOULE_VM_ARGS` at run time, and relative scheduler counts resolve against the host's cores. A
  resolved online count is capped at the total, so `+S :6` on a four-core host runs 4:4.
- Memory grew without bound while the app was idle (about 19 MB a minute for Realtime): wasi-libc's
  emulated `munmap` frees only an exact `mmap` range, so carriers ERTS released through `erl_mseg`
  stayed in linear memory. Allocators now take their carriers from `malloc`
  (`-M<A>mmmbc 0 -M<A>mmsbc 0`), which reuses them; Realtime also starts about 100 MB smaller.
- The release's `vm.args` was ignored: the runtime starts the VM without `erlexec`, so nothing read
  `-args_file`. Its `+` emulator flags, `-env` variables and `init` arguments now apply, with
  `--schedulers` still taking precedence; distribution flags are left out with a warning.

## [0.1.0] - 2026-10-13

First release: pack an Erlang/Elixir release into one binary per platform, with NIFs rebuilt for
wasm at pack time.

### Changed

- Renamed from beam-wasm to ampoule: the binary, `ampoule.toml`, the `AMPOULE_*` environment variables,
  the `ampoule-cc`/`ampoule-c++` NIF wrappers and the `_build/<env>/ampoule` output directory.

### Added

- SIGTERM and SIGINT stop the packed app cleanly through `init:stop()`, as with a native release
  (`--stop-timeout` / `AMPOULE_STOP_TIMEOUT`, default 30s; a second signal exits at once). SIGQUIT
  halts.
- `scripts/engine.exs`: one reproducible engine build from pinned, checksummed wasi-sdk 34, OTP
  28.5.0.4 and OpenSSL 3.5.9.
- Examples with end-to-end suites: Phoenix + Ecto, Francis, Rustler.
- `scripts/smoke.exs`: pack a fixture app with a C NIF and check the binary end to end.
- Unit tests for the runtime, CI on Linux and macOS, and a release workflow for four targets.

### Security

- Symlinks in host-backed mounts could reach host files outside the sandbox (a link to `/` in
  `/tmp`, say). Host paths are now resolved one component at a time with `openat(O_NOFOLLOW)`, and
  symlinks are resolved inside the guest's namespace.
- The guest could unlink, rename or replace a mount point itself, `/dev/null` included.
- `--deny-connect` and `--rewrite-connect` could be bypassed with IPv4-mapped IPv6 addresses, an
  IPv6 flow label or scope, or an unspecified address; a rewrite could also lead to a denied address.
- Read-only mounts did not refuse `fd_filestat_set_times`.

### Fixed

- A closed guest fd's host fd number could be reused while another thread was still using it,
  sending data to the wrong socket or file.
- A panic in a host function left the VM running without one of its threads; it now ends the
  process.
- Guest-supplied lengths and counts could panic or allocate without bound (`random_get`, iovecs,
  `poll_oneoff`), and a truncated or corrupt payload panicked instead of failing.
- Startup panicked when an environment variable or argument was not UTF-8.
- `fd_renumber` onto itself failed, `accept` and `pipe` leaked fds on errors, `SO_TYPE` and
  `fd_fdstat_get` reported host values, many host errors were reported as EIO, and symlinked
  directories inside the embedded release were not followed.
- Directories opened through a symlink listed the link's path instead of its target.
- Binding `::` with an IPv4 `--listen-host` failed.
- Two runtimes with the same pid sharing a `/tmp` (different PID namespaces) could share or delete
  each other's private directories.

- TLS client connections failed with `malformed_handshake_data`: OTP's static crypto build left
  `CRYPTO_memcmp` out.
- Each run left its private `/tmp` behind in `$TMPDIR`. It is now removed on exit (kept if it holds
  a crash dump), and directories left by killed runs are removed on the next start.
- `<binary> info | head` panicked on the closed pipe.
