#!/usr/bin/env elixir

# Build the iOS runtime of one OTP major: ERTS as a static library for iPhone/iPad and the Apple
# Silicon simulator (build/ios/otp<major>/liberlang.xcframework), which `ampoule pack --target ios`
# pairs with a release.
#
#   elixir scripts/ios.exs [STEP...] [--otp MAJOR] [--build DIR] [--jobs N] [--force] [--ampoule PATH]
#
# --otp picks the OTP major (versions.json's "otp"): by default the one running this. --ampoule is
# the packer `app` uses (default: runner/target/release/ampoule).
#
# Steps, run in this order (default: all of them):
# (downloads are pinned and SHA-256 checked, the same as scripts/engine.exs)
#
#   sources    download OTP and OpenSSL
#   openssl    build OpenSSL for each slice (libcrypto.a)
#   erts       build ERTS for each slice from a fresh, patched OTP tree (engine/patches)
#   framework  join the slices into build/ios/otp<major>/liberlang.xcframework, with runtime.json
#              and the crypto.beam matching its crypto NIF
#
# Only when named:
#
#   test       boot it in a simulator, and check OTP's native code loads
#   app        pack test/ios_app with the OTP and Elixir on PATH (`--target ios`, against this
#              runtime) and boot it in a simulator
#   apps       `app` with each OTP and Elixir of versions.json's "matrix" of this major in turn,
#              installed into build/beams (what CI runs)
#
# Why native ERTS and not the wasm engine: a device forbids starting a child process and mapping
# executable memory, and wasmtime's interpreter (Pulley) has no shared memory, which the engine's
# schedulers need. ERTS's own interpreter, linked into the app as ordinary signed code, needs
# neither: the app calls erl_start/2 on a thread of its own.
#
# erts-ios.patch: OTP 27 and 28 compile their static crypto NIF without what configure found
# (@SSL_FLAGS@, @DEFS@), which the shared one gets through CFLAGS. Without HAVE_OPENSSL_CRYPTO_MEMCMP,
# crypto:hash_equals/2 answers notsup, and every TLS record then fails to decode
# ("malformed_handshake_data"). zlib-ios.patch: OTP 27's zlib takes iOS for classic
# Mac OS, as later zlibs do not. The others are scripts/engine.exs's.
#
# Needs macOS with Xcode, and a host Erlang/OTP of the same major on PATH (`mise install`).

Mix.install([{:req, "~> 0.7"}])

defmodule Ios do
  @root Path.expand("..", __DIR__)
  @steps ~w(sources openssl erts framework)
  @extra ~w(test app apps)

  # The same sources as scripts/engine.exs, both from versions.json, with the patches each needs.
  @patches %{
    "27" => ~w(erts-ios ycf-cross hostname-domain zlib-ios),
    "28" => ~w(erts-ios),
    "29" => []
  }
  @versions @root |> Path.join("versions.json") |> File.read!() |> :json.decode()
  @otps Map.new(@versions["otp"], fn {major, o} ->
          patches = Map.get(@patches, major) || raise "versions.json has OTP #{major}: give it a patch list in scripts/ios.exs"
          {major, %{vsn: o["vsn"], sha256: o["sha256"], patches: patches}}
        end)
  @openssl @versions["openssl"]["vsn"]
  @openssl_sha256 @versions["openssl"]["sha256"]

  # The oldest iOS the slices run on; an app may require a newer one, not an older one.
  @min_ios "15.0"

  @slices [
    %{id: "ios-arm64", xcomp: "arm64-ios", openssl: "ios64-xcrun", host: "aarch64-apple-ios", min: "-mios-version-min=#{@min_ios}"},
    %{
      id: "ios-arm64-simulator",
      xcomp: "arm64-iossimulator",
      openssl: "iossimulator-arm64-xcrun",
      host: "aarch64-apple-iossimulator",
      min: "-mios-simulator-version-min=#{@min_ios}"
    }
  ]

  @openssl_options ~w(no-shared no-tests no-apps no-docs no-dso no-engine no-ui-console)

  def run(argv) do
    Logger.configure(level: :info)
    {opts, steps} = OptionParser.parse!(argv, strict: [otp: :string, build: :string, jobs: :integer, force: :boolean, ampoule: :string])
    steps = if steps == [], do: @steps, else: steps
    for s <- steps, s not in (@steps ++ @extra), do: fail("unknown step #{s} (steps: #{Enum.join(@steps ++ @extra, ", ")})")
    if not match?({:unix, :darwin}, :os.type()), do: fail("the iOS runtime builds on macOS only (it needs Xcode)")

    b = Path.expand(Keyword.get(opts, :build, Path.join(@root, "build")))

    major = Keyword.get(opts, :otp, System.otp_release())
    otp = Map.get(@otps, major) || fail("no iOS runtime for OTP #{major} (--otp: #{@otps |> Map.keys() |> Enum.sort() |> Enum.join(", ")})")

    ctx = %{
      build: b,
      major: major,
      otp: otp,
      jobs: Keyword.get(opts, :jobs, System.schedulers_online()),
      force: Keyword.get(opts, :force, false),
      ampoule: Path.expand(Keyword.get(opts, :ampoule, Path.join(@root, "runner/target/release/ampoule")))
    }

    for s <- @steps ++ @extra, s in steps do
      step(String.to_atom(s), ctx)
    end
  end

  # ---------------------------------------------------------------------------------------------
  # Steps

  defp step(:sources, ctx) do
    tarballs = [download_path(ctx, otp_url(ctx)), download_path(ctx, openssl_url())]

    once(ctx, :"ios_sources_#{ctx.major}", [ctx.otp.vsn, @openssl], tarballs, fn ->
      download(ctx, otp_url(ctx), ctx.otp.sha256)
      download(ctx, openssl_url(), @openssl_sha256)
    end)
  end

  defp step(:openssl, ctx) do
    for s <- @slices do
      once(ctx, :"ios_openssl_#{s.id}", [@openssl, @openssl_options, s, xcode(ctx)], [libcrypto(ctx, s)], fn ->
        src = Path.join(ios(ctx), "openssl-src-#{s.id}")
        extract(download_path(ctx, openssl_url()), src)

        cmd!(
          "perl",
          ["Configure", s.openssl | @openssl_options] ++ ["--prefix=#{openssl(ctx, s)}", "--libdir=lib", s.min],
          cd: src,
          log: log_file(ctx, "openssl-#{s.id}")
        )

        cmd!("make", ["-j#{ctx.jobs}", "build_libs"], cd: src, log: log_file(ctx, "openssl-#{s.id}"))
        cmd!("make", ["install_dev"], cd: src, log: log_file(ctx, "openssl-#{s.id}"))
        File.rm_rf!(src)
      end)
    end
  end

  defp step(:erts, ctx) do
    check_host_otp!(ctx)
    patches = for p <- ctx.otp.patches, do: Path.join(@root, "engine/patches/#{p}.patch")

    for s <- @slices do
      inputs = [ctx.otp.vsn, Enum.map(patches, &File.read!/1), s, xcode(ctx), stamp(ctx, :"ios_openssl_#{s.id}")]

      once(ctx, erts_step(ctx, s), inputs, [slice_lib(ctx, s)], fn ->
        # Always a fresh tree: OTP's Makefiles do not track flags, and objects left from an
        # earlier configuration silently keep its feature macros.
        otp = Path.join(ios(ctx), "otp#{ctx.major}-#{s.id}")
        File.rm_rf!(otp)
        extract(download_path(ctx, otp_url(ctx)), otp)
        # Not `git apply`: inside this repository it would resolve paths against the repository root.
        for p <- patches, do: cmd!("patch", ["-p1", "--forward", "--batch", "-i", p], cd: otp)

        conf = Path.join(ios(ctx), "erl-xcomp-#{s.xcomp}.conf")

        Path.join(otp, "xcomp/erl-xcomp-#{s.xcomp}.conf")
        |> File.read!()
        |> String.replace(~r/-mios(-simulator)?-version-min=[0-9.]+/, s.min)
        |> then(&File.write!(conf, &1))

        nifs = static_nifs(otp, s)
        log("configure ERTS for #{s.id} (log: #{log_file(ctx, "erts-#{s.id}")})")

        cmd!(
          Path.join(otp, "otp_build"),
          [
            "configure",
            "--xcomp-conf=#{conf}",
            "--with-ssl=#{openssl(ctx, s)}",
            "--disable-dynamic-ssl-lib",
            "--enable-static-nifs=#{Enum.join(nifs, ",")}"
          ],
          cd: otp,
          env: [{"ERL_TOP", otp}, {"LIBS", libcrypto(ctx, s)}, {"TARGET", nil}],
          log: log_file(ctx, "erts-#{s.id}")
        )

        # Only the emulator (libbeam.a) and what it links: it builds its static NIFs itself. The
        # rest of OTP is not needed, the app bringing the release's own .beam files, and its
        # dynamic drivers do not even link for iOS (OTP passes ld a compiler flag).
        for dir <- ["erts/lib_src", "erts/emulator"] do
          log("make #{dir} for #{s.id}")

          cmd!("make", ["-j#{ctx.jobs}", "opt", "FLAVOR=emu"],
            cd: Path.join(otp, dir),
            env: [{"ERL_TOP", otp}, {"TARGET", s.host}],
            log: log_file(ctx, "erts-#{s.id}")
          )
        end

        # One archive per slice: the emulator, its support libraries, the static NIFs and OpenSSL.
        archives = slice_archives(otp, s) ++ nifs ++ [libcrypto(ctx, s)]
        log("#{s.id}: #{archives |> Enum.map(&Path.basename/1) |> Enum.sort() |> Enum.join(" ")}")
        File.mkdir_p!(Path.dirname(slice_lib(ctx, s)))
        File.rm(slice_lib(ctx, s))
        cmd!("libtool", ["-static", "-o", slice_lib(ctx, s) | archives], log: log_file(ctx, "erts-#{s.id}"))

        File.write!(Path.join(Path.dirname(slice_lib(ctx, s)), "erts_vsn"), erts_vsn(otp) <> "\n")
        File.rm_rf!(otp)
      end)
    end
  end

  defp step(:framework, ctx) do
    out = framework(ctx)
    inputs = for s <- @slices, do: stamp(ctx, erts_step(ctx, s))

    once(ctx, :"ios_framework_#{ctx.major}", inputs, [out, runtime_json(ctx), crypto_beam(ctx)], fn ->
      File.rm_rf!(out)
      compile_crypto(ctx)
      libraries = Enum.flat_map(@slices, &["-library", slice_lib(ctx, &1)])
      File.mkdir_p!(Path.dirname(out))
      cmd!("xcodebuild", ["-create-xcframework" | libraries] ++ ["-output", out])

      [erts | _] = for s <- @slices, uniq: true, do: slice_erts_vsn(ctx, s)

      runtime = %{
        format: 1,
        otp: ctx.otp.vsn,
        erts_vsn: erts,
        openssl: @openssl,
        min_ios: @min_ios,
        # erl_start(argc, argv) runs the VM on the calling thread until it halts.
        entry: "erl_start",
        # Linked with every slice beside liberlang.a.
        system_libs: ["c++"]
      }

      File.write!(runtime_json(ctx), JSON.encode!(runtime))

      size = for s <- @slices, reduce: 0, do: (acc -> acc + File.stat!(slice_lib(ctx, s)).size)
      log("liberlang.xcframework: OTP #{ctx.otp.vsn}, ERTS #{erts}, #{length(@slices)} slices, #{div(size, 1_048_576)} MiB")
    end)
  end

  # The host's OTP, of the same major, is the release: its .beam files and nothing native.
  defp step(:test, ctx) do
    check_host_otp!(ctx)
    bin = simulator_program(framework(ctx), Path.join(ios(ctx), "test-otp#{ctx.major}"))

    # crypto:hash_equals/2 is what erts-ios.patch is for.
    check = ~S"""
    {module, _} = code:ensure_loaded(asn1rt_nif),
    true = crypto:hash_equals(crypto:hash(sha256, <<"a">>), crypto:hash(sha256, <<"a">>)),
    {ok, _} = inet:gethostname(),
    erlang:display({booted, erlang:system_info(otp_release)}),
    halt(0).
    """

    root = to_string(:code.root_dir())
    boot = Path.join(root, "bin/start_clean")
    out = in_simulator(bin, root, ["-noshell", "-boot", boot, "-eval", String.replace(check, "\n", " ")])
    if not String.contains?(out, ~s({booted,"#{ctx.major}"})), do: fail("ERTS did not boot in the simulator:\n#{out}")
    log("OTP #{ctx.major} boots in the simulator")
  end

  # An Elixir app (test/ios_app) released with the OTP and Elixir on PATH, packed with
  # `ampoule pack --target ios` against this runtime, and booted in the simulator the way an app
  # boots it: the release's own boot script, with Elixir's CLI.
  defp step(:app, ctx) do
    check_host_otp!(ctx)
    boot_app(ctx, System.otp_release(), System.version(), [])
  end

  # `app` with each OTP and Elixir of versions.json's "matrix" of this major, one after another,
  # whatever runs this script. Each is installed into build/beams from the builds setup-beam
  # installs (erlef/otp_builds, builds.hex.pm), SHA-256 checked against their lists. CI runs it on
  # main and nightly, one job per major.
  defp step(:apps, ctx) do
    pairs = for p <- @versions["matrix"], p["otp"] |> String.split(".") |> hd() == ctx.major, do: p
    if pairs == [], do: fail("versions.json's \"matrix\" has no OTP #{ctx.major}")

    for %{"otp" => otp, "elixir" => elixir} <- pairs do
      boot_app(ctx, otp, elixir, [install_otp(ctx, otp), install_elixir(ctx, elixir)])
    end
  end

  # `bins` go first on PATH for the release, so it is built with their OTP and Elixir; empty, the
  # ones already on PATH.
  defp boot_app(ctx, otp, elixir, bins) do
    File.exists?(ctx.ampoule) || fail("#{ctx.ampoule} not found: build it with `cargo build --release` in runner/, or pass --ampoule")
    log("ios_app with OTP #{otp} and Elixir #{elixir}")
    work = Path.join(ios(ctx), "app-otp#{ctx.major}")
    File.rm_rf!(work)
    project = Path.join(work, "ios_app")
    File.mkdir_p!(work)
    File.cp_r!(Path.join(@root, "test/ios_app"), project)
    path = Enum.join(bins ++ [System.get_env("PATH")], ":")
    # System.cmd looks its program up on this script's PATH, not the one it is given.
    mix = if bins == [], do: "mix", else: Path.join(List.last(bins), "mix")
    cmd!(mix, ~w(release --overwrite), cd: project, env: [{"MIX_ENV", "prod"}, {"PATH", path}])

    out = Path.join(work, "out")
    cmd!(ctx.ampoule, ["pack", Path.join(project, "_build/prod/rel/ios_app"), "--target", "ios", "--out", out], env: [{"AMPOULE_IOS_RUNTIME", runtime(ctx)}])
    packed = Path.join(out, "ios_app-ios")
    bin = simulator_program(Path.join(packed, "liberlang.xcframework"), Path.join(work, "boot"))

    release = Path.join(packed, "release")
    rel = Path.join(release, "releases/0.1.0")
    boot = ["-boot", Path.join(rel, "start"), "-boot_var", "RELEASE_LIB", Path.join(release, "lib"), "-config", Path.join(rel, "sys")]
    out = in_simulator(bin, release, ~w(-noshell -s elixir start_cli -mode embedded) ++ boot ++ ["-extra", "--eval", "IO.puts(:halting)"])

    # ios_app prints it when it starts (test/ios_app/lib/ios_app/application.ex): ca978112 begins
    # SHA-256("a"), from OTP's crypto NIF linked into the runtime.
    want = "ios_app booted: OTP #{ctx.major}, Elixir #{elixir}, sha256 ca978112"
    if not String.contains?(out, want), do: fail("the app did not boot in the simulator (looked for #{inspect(want)}):\n#{out}")
    log("an Elixir #{elixir} app on OTP #{otp} boots in the simulator")
  end

  # OTP `vsn` for macOS on Apple Silicon, from erlef/otp_builds; its bin directory.
  defp install_otp(ctx, vsn) do
    tag = "OTP-#{vsn}"

    install(ctx, "otp-#{vsn}", fn ->
      # ref_name,ref,datetime,sha256,...
      list = Req.get!("https://raw.githubusercontent.com/erlef/otp_builds/refs/heads/main/builds/aarch64-apple-darwin.csv").body
      sha = listed_sha256(list, ",", tag) || fail("erlef/otp_builds has no #{tag} for aarch64-apple-darwin")
      {download(ctx, "https://github.com/erlef/otp_builds/releases/download/#{tag}/#{tag}-macos-arm64.tar.gz", sha), &extract/2}
    end)
  end

  # Elixir `vsn` built for this OTP major, from builds.hex.pm; its bin directory.
  defp install_elixir(ctx, vsn) do
    build = "v#{vsn}-otp-#{ctx.major}"

    install(ctx, "elixir-#{vsn}-otp-#{ctx.major}", fn ->
      # build sha1 datetime sha256
      list = Req.get!("https://builds.hex.pm/builds/elixir/builds.txt").body
      sha = listed_sha256(list, " ", build) || fail("builds.hex.pm has no Elixir #{build}")
      # unzip, not :zip: it keeps the scripts' executable bit.
      {download(ctx, "https://builds.hex.pm/builds/elixir/#{build}.zip", sha), &cmd!("unzip", ["-q", &1, "-d", &2])}
    end)
  end

  # The SHA-256 (4th field) of the line for `name` (1st field) in a list of builds.
  defp listed_sha256(list, sep, name) do
    Enum.find_value(String.split(list, "\n"), fn line ->
      case String.split(line, sep) do
        [^name, _, _, sha | _] -> sha
        _ -> nil
      end
    end)
  end

  # build/beams/<name>, unpacked from what `fetch` downloads unless there already; its bin directory.
  defp install(ctx, name, fetch) do
    dest = Path.join([ctx.build, "beams", name])

    if not File.dir?(Path.join(dest, "bin")) do
      {archive, unpack} = fetch.()
      partial = dest <> ".partial"
      File.rm_rf!(partial)
      File.mkdir_p!(partial)
      unpack.(archive, partial)
      File.rm_rf!(dest)
      File.rename!(partial, dest)
    end

    Path.join(dest, "bin")
  end

  # ios-test.c linked against the simulator slice of `framework`, at `bin`.
  defp simulator_program(framework, bin) do
    slice = Enum.find(@slices, &(&1.id == "ios-arm64-simulator"))
    File.mkdir_p!(Path.dirname(bin))

    cmd!(
      "xcrun",
      ~w(--sdk iphonesimulator clang -arch arm64 #{slice.min} -o) ++
        [bin, Path.join(@root, "engine/ios-test.c"), Path.join(framework, "#{slice.id}/liberlang.a"), "-lc++"]
    )

    bin
  end

  # Run `bin` in a booted simulator with OTP's root `root` and the init arguments `args`; its output.
  defp in_simulator(bin, root, args) do
    device = simulator()
    cmd!("xcrun", ["simctl", "bootstatus", device, "-b"])
    args = ["--", "-root", root, "-bindir", "/nonexistent", "-progname", "erl", "--", "-home", "/tmp", "--" | args]
    cmd!("xcrun", ["simctl", "spawn", device, bin | args], env: [{"SIMCTL_CHILD_BINDIR", "/nonexistent"}])
  end

  defp simulator do
    json = cmd!("xcrun", ~w(simctl list devices available -j), stderr_to_stdout: false)
    devices = for {runtime, ds} <- JSON.decode!(json)["devices"], runtime =~ "iOS", d <- ds, do: d["udid"]
    List.last(devices) || fail("Xcode has no iOS simulator")
  end

  # ---------------------------------------------------------------------------------------------
  # OTP

  # OTP's own NIFs, linked in: a device loads no shared library an app did not ship signed.
  defp static_nifs(otp, s) do
    [
      Path.join(otp, "lib/asn1/priv/lib/#{s.host}/asn1rt_nif.a"),
      Path.join(otp, "lib/crypto/priv/lib/#{s.host}/crypto.a")
    ]
  end

  # Every archive built for the slice: the emulator (libbeam.a, from RELEASE_LIBBEAM) and the
  # libraries it links. Variants (_st, _r) and anything built for the host are left out.
  defp slice_archives(otp, s) do
    {host, 0} = System.cmd(Path.join(otp, "erts/autoconf/config.guess"), [])
    host = String.trim(host)

    otp
    |> Path.join("**/*.a")
    |> Path.wildcard()
    |> Enum.filter(&String.contains?(&1, "/#{s.host}/"))
    |> Enum.reject(&(String.contains?(&1, host) or String.ends_with?(&1, ["_st.a", "_r.a"])))
    |> Enum.reject(&(&1 in static_nifs(otp, s)))
    |> Enum.uniq_by(&Path.basename/1)
  end

  defp check_host_otp!(ctx) do
    want = ctx.major
    have = System.otp_release()

    if have != want,
      do:
        fail("building ERTS #{ctx.otp.vsn} needs a host Erlang/OTP #{want} on PATH, found #{have} (run through `mise exec --`)")
  end

  # crypto.beam of the OTP the runtime links: its NIF functions change between patch releases, so
  # a release's own crypto.beam, from another patch, can fail to load against the runtime's NIF.
  # `pack --target ios` puts this one in its place.
  defp compile_crypto(ctx) do
    check_host_otp!(ctx)
    src = Path.join(ios(ctx), "crypto-src-otp#{ctx.major}")
    File.rm_rf!(src)
    File.mkdir_p!(src)
    cmd!("tar", ["-xzf", download_path(ctx, otp_url(ctx)), "-C", src, "--strip-components=3", "otp_src_#{ctx.otp.vsn}/lib/crypto"])
    [_, vsn] = Regex.run(~r/CRYPTO_VSN = (\S+)/, File.read!(Path.join(src, "vsn.mk")))
    File.mkdir_p!(runtime(ctx))
    cmd!("erlc", ["+deterministic", ~s(-DCRYPTO_VSN="#{vsn}"), "-o", runtime(ctx), Path.join(src, "src/crypto.erl")])
    File.rm_rf!(src)
  end

  defp erts_vsn(otp) do
    ~r/^VSN = (.+)$/m
    |> Regex.run(File.read!(Path.join(otp, "erts/vsn.mk")), capture: :all_but_first)
    |> hd()
    |> String.trim()
  end

  defp slice_erts_vsn(ctx, s), do: ctx |> slice_lib(s) |> Path.dirname() |> Path.join("erts_vsn") |> File.read!() |> String.trim()

  # The Xcode the slices were built with: a new SDK rebuilds them.
  defp xcode(_ctx) do
    {out, 0} = System.cmd("xcodebuild", ["-version"])
    out
  end

  # ---------------------------------------------------------------------------------------------
  # Paths

  defp ios(ctx), do: Path.join(ctx.build, "ios")
  defp runtime(ctx), do: Path.join(ios(ctx), "otp#{ctx.major}")
  defp framework(ctx), do: Path.join(runtime(ctx), "liberlang.xcframework")
  defp runtime_json(ctx), do: Path.join(runtime(ctx), "runtime.json")
  defp crypto_beam(ctx), do: Path.join(runtime(ctx), "crypto.beam")
  defp erts_step(ctx, s), do: :"ios_erts_#{ctx.major}_#{s.id}"
  defp slice_lib(ctx, s), do: Path.join([ios(ctx), "slices", "otp#{ctx.major}", s.id, "liberlang.a"])
  defp openssl(ctx, s), do: Path.join(ios(ctx), "openssl-#{s.id}")
  defp libcrypto(ctx, s), do: Path.join(openssl(ctx, s), "lib/libcrypto.a")
  defp log_file(ctx, name), do: Path.join(ios(ctx), "#{name}.log")
  defp downloads(ctx), do: Path.join(ctx.build, "downloads")
  defp download_path(ctx, url), do: Path.join(downloads(ctx), Path.basename(url))
  defp otp_url(ctx), do: "https://github.com/erlang/otp/releases/download/OTP-#{ctx.otp.vsn}/otp_src_#{ctx.otp.vsn}.tar.gz"

  defp openssl_url,
    do: "https://github.com/openssl/openssl/releases/download/openssl-#{@openssl}/openssl-#{@openssl}.tar.gz"

  # ---------------------------------------------------------------------------------------------
  # Helpers (as in scripts/engine.exs)

  # Run `fun` unless the step's inputs match the last successful run and its outputs exist.
  defp once(ctx, name, inputs, outputs, fun) do
    fingerprint = :crypto.hash(:sha256, :erlang.term_to_binary(inputs)) |> Base.encode16(case: :lower)
    path = Path.join([ctx.build, ".stamps", Atom.to_string(name)])

    if not ctx.force and File.read(path) == {:ok, fingerprint} and Enum.all?(outputs, &File.exists?/1) do
      log("#{name}: up to date")
    else
      log("#{name}")
      started = System.monotonic_time(:second)
      File.rm(path)
      File.mkdir_p!(ios(ctx))
      fun.()
      File.mkdir_p!(Path.dirname(path))
      File.write!(path, fingerprint)
      log("#{name}: done in #{System.monotonic_time(:second) - started}s")
    end
  end

  defp stamp(ctx, name), do: File.read!(Path.join([ctx.build, ".stamps", Atom.to_string(name)]))

  defp download(ctx, url, sha256) do
    dest = download_path(ctx, url)

    if not (File.exists?(dest) and sha256(dest) == sha256) do
      File.mkdir_p!(downloads(ctx))
      log("downloading #{url}")
      partial = dest <> ".partial"
      Req.get!(url, into: File.stream!(partial), retry: :transient, max_retries: 3, receive_timeout: 120_000)
      got = sha256(partial)
      if got != sha256, do: fail("#{Path.basename(url)}: SHA-256 #{got}, expected #{sha256}")
      File.rename!(partial, dest)
    end

    dest
  end

  defp sha256(path) do
    path
    |> File.stream!(65_536)
    |> Enum.reduce(:crypto.hash_init(:sha256), &:crypto.hash_update(&2, &1))
    |> :crypto.hash_final()
    |> Base.encode16(case: :lower)
  end

  defp extract(tarball, dest) do
    File.rm_rf!(dest)
    File.mkdir_p!(dest)
    cmd!("tar", ["-xzf", tarball, "-C", dest, "--strip-components=1"])
  end

  # Run a command; its output goes to `log:` (appended) when given, and is returned.
  defp cmd!(bin, args, opts \\ []) do
    {log_path, opts} = Keyword.pop(opts, :log)
    {out, status} = System.cmd(bin, args, Keyword.merge([stderr_to_stdout: true], opts))
    if log_path, do: File.write!(log_path, out, [:append])

    if status != 0 do
      tail = out |> String.split("\n") |> Enum.take(-30) |> Enum.join("\n")

      fail(
        "#{Path.basename(bin)} #{Enum.join(args, " ")} exited with #{status}#{if log_path, do: " (full log: #{log_path})"}\n#{tail}"
      )
    end

    out
  end

  defp log(msg), do: IO.puts(:stderr, "#{IO.ANSI.bright()}==> #{msg}#{IO.ANSI.reset()}")

  defp fail(msg) do
    IO.puts(:stderr, "#{IO.ANSI.red()}ios: #{msg}#{IO.ANSI.reset()}")
    System.halt(1)
  end
end

Ios.run(System.argv())
