# Packaging: the `ampoule` command

| Command | What it does |
|---|---|
| `ampoule release [pack options] [-- mix release args]` | runs `mix release --overwrite` in the current project, then packs it |
| `ampoule pack RELEASE_DIR [pack options]` | packs an existing release directory |
| `ampoule run RELEASE_DIR [--config FILE] [app options] COMMAND` | runs a release directory without packing it, for quick iteration |
| `ampoule setup [--force]` | installs the wasi-sdk and NIF kits that packing NIFs needs into the cache; packing does it by itself when they are missing |
| `ampoule version` | version, target and the OTP majors it packs |

## Pack options

| Option | Default | |
|---|---|---|
| `--config FILE` | `./ampoule.toml` if present | see [Configuration](configuration.md) |
| `--out DIR` | `_build/<env>/ampoule` | where binaries are written |
| `--target T` | the host's | `aarch64-darwin`, `x86_64-darwin`, `aarch64-linux`, `x86_64-linux`, or `ios` (see [iPhone and iPad](../guides/ios.md)); repeatable |
| `--stub T=FILE` | `$AMPOULE_STUBS/ampoule-T`, else `ampoule-T` next to `ampoule`, else downloaded from the same release | the `ampoule` binary built for target `T` |
| `--allow-native` | off | drop native code (NIFs) instead of rebuilding it or refusing to pack |
| `--env ENV` | `$MIX_ENV`, else `prod` | `MIX_ENV` for `release` |
| `--name NAME` | the only release | which release to build or pack when the project defines several |

Each binary is written as `<out>/<release>-<target>`, for example
`_build/prod/ampoule/my_app-aarch64-linux`.

## Requirements

Packing needs Elixir and Erlang/OTP 27, 28 or 29 on the packing machine, since `ampoule release`
runs `mix release`. Apps with NIFs also need wasi-sdk and the NIF kit, which `ampoule setup` (or
packing itself) downloads; see [NIFs](../guides/nifs.md).

## Erlang/OTP versions

`ampoule` carries an engine for each OTP major it packs (`ampoule version` lists them) and picks
the one a release was built with, whatever the patch release: there is nothing to set. It
compiles that engine for the target the first time, which takes a few seconds, and keeps it in
`~/.cache/ampoule/compiled/` (`AMPOULE_NO_CACHE=1` does not). The packed app carries that engine
only. `pack` refuses a release built with any other OTP major.

What packing keeps in `~/.cache/ampoule` ends up in packed apps, so it is used only while it is the
user's alone: each directory and file owned by the user running `ampoule`, not a symlink, and
writable by nobody else. Missing directories are created with mode 0700. One that fails the check
is left alone, with a message, and the engine is compiled or linked again. Any process running as
that user can still change the cache, so never mount it, or a directory containing it, read-write
into an app.

## The lean runtime

Packed apps start from the lean runtime: `ampoule` without the engines and the Cranelift compiler,
which a packed app never needs because the one engine it carries is precompiled. The release archives put it next to `ampoule` as
`ampoule-<target>`. When it is not there, packing starts from `ampoule` itself, and it refuses a
lean runtime from another release.

## Packing for another platform

Packing for another platform uses that platform's lean runtime as the base. Each
[release](https://github.com/filipecabaco/ampoule/releases) publishes them as `ampoule-<target>`.
Name the target:

```sh
ampoule release --target x86_64-linux
```

When `ampoule-x86_64-linux` is not next to `ampoule`, packing downloads it from `ampoule`'s own
release (`v<version>`, never `latest`, so the versions always match), checks it against that
release's `SHA256SUMS`, and keeps it in `~/.cache/ampoule/runtimes/<version>/` (under
`$XDG_CACHE_HOME` when that is set) for the next pack, with the `SHA256SUMS` it was checked
against. Each later pack checks the kept copy against it again, and downloads it again when it no
longer matches. The download uses `curl`. A file that does not match its checksum is refused and
not kept. `SHA256SUMS` comes from the same release as the file it lists, so it catches a damaged
or partial download, not a release whose files were replaced together: for that, compare a
release's checksums with those published with its tag. `AMPOULE_NO_FETCH=1` turns this download off, and those for NIFs and iOS too;
`AMPOULE_RELEASES=URL` downloads from a mirror laid out as `URL/v<version>/ampoule-<target>` with
its `SHA256SUMS`.

Or keep them in one directory and point `AMPOULE_STUBS` at it:
`AMPOULE_STUBS=~/ampoule-stubs ampoule release --target aarch64-darwin --target x86_64-linux`.
NIFs are rebuilt for wasm, so they cross over too: a Mac can pack the Linux binary for a Docker
image.

## What packing leaves out

Packing prunes the release before it compresses it. It drops sources, docs, `.map` files,
precompressed static files (`.gz`, `.br`; `Plug.Static` falls back to the uncompressed file), host
libraries and shell scripts outside `priv/`. `.beam` files lose their `Dbgi`, `Docs`, `ExCk`,
`ExDp` and `Abst` chunks, so `Code.fetch_docs/1` and the debugger's source views have nothing to
show.
