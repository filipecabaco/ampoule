# What the app sees

A packed app runs inside wasm, on an operating system the runtime implements. It sees a small
filesystem, host sockets behind a network policy, and only the host programs it is allowed to
start.

## Filesystem

The app sees only these paths:

| Guest path | Backed by |
|---|---|
| `/app` | the embedded release (read-only; files are decompressed when opened) |
| `/tmp` | a private host directory (`--tmp`, or `tmp/` in the run's directory, below) |
| `/tmp/.ampoule` | the runtime's own files, read-only: the overlay config, `inetrc`, the source of `/etc/hosts`, programs extracted from `priv/` |
| `/etc/hosts` | the host's file plus `--host` entries |
| `/etc/resolv.conf` | the host's |
| `/etc/ssl/certs/ca-certificates.crt` | the host's CA bundle (or `AMPOULE_CA_BUNDLE`) |
| `/dev/null` | the host's |
| `/proc` | generated in Linux's formats: `meminfo`, `loadavg`, `stat`, `uptime`, `cpuinfo`, `self/{stat,statm,status,limits,fd}` |
| anything from `--mount` or `[[mounts]]` | the host path, optionally read-only |
| each program in `[process] allow` | the host's, read-only, at the path it has on the host |

Symlinks are resolved inside the app's view, never the host's: a link to `/` in `/tmp` points at
the app's own root, and a link to `/etc/passwd` finds nothing unless a mount provides that path.
Host paths are opened one component at a time, so a link created while a lookup is running cannot
redirect it either.

Each mount is opened once, when the runtime starts, and stays the directory (or, for a file, the
name in the directory) it was then: renaming or replacing its host path afterwards, from inside the
app or outside, does not move the mount. A file mount whose name is replaced by a symlink is not
followed. Mount points themselves cannot be removed, renamed or replaced, and their permissions and
times (`/dev/null`'s included) are not the app's to change.

A read-only mount inside a directory that another mount makes writable would protect nothing, since
the app could change it through the writable one, so the runtime refuses to start with one and says
which mounts overlap. Mount both read-write, or mount a narrower directory that leaves the
read-only one out.

### The run's directory

Each run gets a directory of its own, `$TMPDIR/ampoule-<pid>-<random>`: created new (never one
that already exists), mode 0700, and checked to belong to the user running the binary before
anything is put in it. In it, `tmp/` is the app's `/tmp` (unless `--tmp` names another directory)
and `rt/` holds the runtime's own files, seen read-only at `/tmp/.ampoule`. The two are side by
side, so nothing the app writes in `/tmp`, under whatever name, reaches the runtime's files. The
runtime's files are created new, never through a name that already exists.

The run's directory must be out of the app's reach. When a read-write mount (or `--tmp`) contains
the system temp directory, as `$PWD` does for an app started from `/tmp`, the directory goes in
`$XDG_RUNTIME_DIR` or else `~/.cache/ampoule/run` instead. When every one of those is inside a
read-write mount, the runtime refuses to start: set `TMPDIR` to a directory outside them.

When the runtime exits it removes the run's directory. On the next start it also removes those left
by runs of the same user that were killed. A directory whose `tmp/` holds an `erl_crash.dump` is
kept, and the dump's path is printed. With `--tmp`, that directory is the app's to keep; the crash
dump goes there.

The guest reports itself as Linux (`:os.type()` is `{:unix, :linux}`) on every host, so OTP and NIFs
take their Linux code paths, including os_mon reading `/proc`.

## Network

Sockets are host sockets. Binds and connects go through the network policy (`--listen`,
`--port-map`, `--listen-host`, `--rewrite-connect`, `--deny-connect`, and `[network]` in
`ampoule.toml`), and everything else goes straight to the host. TLS uses OTP's `ssl` with the
OpenSSL 3.5 linked into the engine.

UDP broadcast and multicast work as with any OTP release: `add_membership` joins the group on the
host (an IPv6 link-local group by interface index), and a datagram to a link-local group names its
interface in the destination's `scope_id`. `:inet.getifaddrs/0` lists the host's interfaces. OTP's
`socket` and `net` modules are not in the engine.

Unix domain sockets (`{:local, path}` with `gen_tcp` and `gen_udp`) work at the app's own paths:
binding creates the socket in a directory the app may write (`/tmp`, a writable mount), and
connecting reaches a socket file the app can see, such as a host service mounted in with `--mount
/var/run/app:/run/app`. Nothing outside the mounts is reachable, and Linux's abstract names (a
leading NUL byte) are refused with `:eacces`. A socket path is limited to 104 bytes on macOS and
108 on Linux as the host sees it; on macOS that includes the private `/tmp`'s own path. On macOS
the runtime reaches a socket file by its path, so while one is bound or connected the app's
renames, links and removals in its mounts wait for it.

### The network policy

- `listen` (`--listen`) names the ports the app may bind and listen on. Without it, any port. With
  it, a TCP listener on a port outside the list is refused with `:eacces`, an ephemeral one (port
  0) included. A socket may still bind port 0 to send from, as clients and UDP do. Distribution's
  own port is allowed (see [Clustering](../guides/cluster.md#the-network-policy)).
- `--listen-host IP` moves wildcard binds (`0.0.0.0`, `::`) to `IP`, and refuses a bind to any
  other address but loopback.
- `--rewrite-connect A=B` sends connections for `A` to `B`.
- `--deny-connect ADDR` refuses connections to `ADDR`. It is a blocklist of exact addresses and
  ports, matched after IPv4-mapped IPv6 is unwrapped. It is not a firewall: the same service reached
  through another of the host's addresses, a name that resolves elsewhere, or a rewrite to it is not
  covered. Use the host's firewall, or a network namespace, to keep an app off a network.

## Host programs

Ports, `System.cmd/3` and `:os.cmd/1` start host programs, but only the ones the app allows in
`[process] allow` (or `--allow-exec`, which replaces that list). Nothing on the host is allowed by
default. Programs the release ships in its own `priv/` are allowed (see below).

```toml
[process]
allow = ["git", "/bin/sh"]   # a name is looked up on PATH; "*" allows everything on PATH
```

```elixir
System.cmd("git", ["rev-parse", "HEAD"])      # {"1f3c...\n", 0}
:os.cmd(~c"date +%s")                          # needs /bin/sh, which :os.cmd runs
Port.open({:spawn_executable, "/bin/sh"}, [:binary, :exit_status, args: ["-c", "cat"]])
```

Each allowed program is also mounted read-only at its host path, so `System.find_executable/1`
finds it. Programs missing on the host are left out, and the app gets the same `:enoent` it would
get natively. A program that is not allowed fails with `:eacces`.

- The program runs on the host, outside the app's view of the filesystem. Its path and working
  directory (`cd:`) are translated from the app's paths: `cd: "/tmp"` runs it in the host directory
  behind `/tmp`. Arguments and environment pass through unchanged, except `HOME`, which points at
  the host directory behind the app's `/tmp`, or at the host's `HOME` with `home = "host"`. A path
  inside `/app` means nothing to a host program.
- The dynamic loader's variables (`LD_*` on Linux, `DYLD_*` on macOS) are never passed on, since
  they would let the app choose code for the program to load. A program that needs one, such as
  `LD_LIBRARY_PATH`, needs a wrapper script outside the app's mounts that sets it.
- Allowing a program grants the app what that program can do, as the user running the binary, with
  arguments and input the app chooses. A program that runs other programs, loads plugins, or reads
  and writes files where it is told to (a shell, an interpreter, `git`, `find`, `tar`, `curl`)
  reaches beyond the app's mounts. Allow the narrowest program that does the job, and prefer
  shipping it in `priv/`.
- Allowing `/bin/sh` (which `:os.cmd/1` and `{:spawn, Cmd}` ports need) allows whatever the shell
  can start. On busybox systems, allowing one applet allows all of them, since the app chooses
  `argv[0]`.
- An empty `FROM scratch` image has no programs to run, not even `/bin/sh`.
- Exit statuses, `os_pid`, `stderr_to_stdout`, `nouse_stdio` and `{:packet, N}` behave as on a
  native release.

### Programs in `priv/`

Programs the release ships in its own `priv/` directories run without being allowed: they are the
app's code. Start one by its path, as on a native release:

```elixir
System.cmd(Path.join(:code.priv_dir(:my_app), "bin/tool"), ["--version"])
Port.open({:spawn_executable, Path.join(:code.priv_dir(:my_app), "bin/tool")}, [:binary, :exit_status])
```

The release's files exist only inside the binary, so the first time a program from an app's
`priv/` starts, the runtime extracts that app's whole `priv/` to the run's directory (`rt/`, seen as
`/tmp/.ampoule/priv/<app>-<vsn>/`), with the same layout and modes. A program that finds files next
to itself through its own path finds them there. Each app's `priv/` is extracted once per run, and
the app sees the copy read-only, so it cannot change what runs.

- Only a file below `/app/lib/<app>-<vsn>/priv/` qualifies, after symlinks are resolved inside the
  release. A link that leaves the app's `priv/` is not followed when extracting.
- The program runs on the host like any other: the same rules for `cd:`, arguments and environment
  apply, and a `#!` script's interpreter is whatever the host has at that path.
- Packing keeps shell scripts (`.sh`) under `priv/`, where it drops them elsewhere. It also reads
  the header of each executable in `priv/` and warns when one is built for another OS or CPU than
  the target, without failing:
  `==> warning: lib/my_app-0.1.0/priv/bin/tool is a macOS arm64 program; it won't run on x86_64-linux`.
  Build such programs for each target you pack for, or ship a script.
- A shell command line (`:os.cmd/1`, `{:spawn, Cmd}`) goes to the host's `/bin/sh` as it is, and a
  path inside `/app` means nothing there: start priv programs with `System.cmd/3` or
  `{:spawn_executable, Path}`.
- `[process] priv = false` turns this off: then a program in `priv/` fails with `:eacces`, as any
  program that is not allowed does.

[`examples/ports`](../../examples/ports) runs host programs, a program from `priv/`, and a
supervised long-running port.
