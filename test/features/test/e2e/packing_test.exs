defmodule Features.PackingTest do
  use ExUnit.Case, async: false
  import Features.Packs

  @tag feature: "release"
  test "`ampoule release` builds and packs the project, for this OTP" do
    assert File.regular?(bin("app"))
    {out, 0} = run("app", ["info"])
    assert out =~ ~r/app:\s+features 0\.1\.0 \(Elixir\)/

    assert eval!("app", "IO.puts(System.otp_release() <> \" \" <> System.version())") =~
             "#{System.otp_release()} #{System.version()}"
  end

  @tag feature: "pack"
  test "`ampoule pack` packs a release directory into --out" do
    assert File.ls!(out("bare")) == ["features-#{target()}"]
  end

  @tag feature: "pack"
  test "--name picks one of several releases" do
    {:ok, _} = ampoule!(["release", "--name", "other", "--config", "config/bare.toml", "--out", out("other")])
    {out, 0} = System.cmd(Path.join(out("other"), "other-#{target()}"), ["eval", "IO.puts(:other)"])
    assert out =~ "other"
  end

  @tag feature: "run"
  test "`ampoule run` runs a release directory without packing it" do
    # Its NIFs are not linked in, and nothing here calls them.
    {:ok, out} = ampoule!(["run", release_dir(), "--config", "config/bare.toml", "eval", "IO.puts(6 * 7)"])
    assert out =~ "42"
  end

  @tag feature: "single-file"
  test "the binary runs on its own: copied elsewhere, with no Erlang on PATH" do
    dir = tmp_dir()
    File.cp!(bin("bare"), Path.join(dir, "copy"))
    File.chmod!(Path.join(dir, "copy"), 0o755)
    env = ["-i", "HOME=#{dir}", "TMPDIR=#{dir}", "PATH=/nonexistent"]

    {out, status} =
      System.cmd("/usr/bin/env", env ++ [Path.join(dir, "copy"), "eval", "IO.puts(6 * 7)"],
        cd: dir,
        stderr_to_stdout: true
      )

    assert {status, out =~ "42"} == {0, true}, out
  end

  @tag feature: "prune"
  test "packing leaves out docs and precompressed files" do
    assert eval!("bare", "IO.inspect(Code.fetch_docs(Features.Nif), label: \"docs\")") =~ "docs: {:error,"

    out =
      eval!("bare", """
      static = Path.join(:code.priv_dir(:features), "static")
      IO.inspect(File.ls!(static), label: "static")
      """)

    assert out =~ ~s(static: ["page.txt"])
  end

  @tag feature: "config-check"
  test "packing refuses an ampoule.toml with an unknown key" do
    assert {:error, {_, out}} = pack("bad", ["--config", "config/bad.toml"])
    assert out =~ "no_such_key"
  end

  @tag feature: "otp-detect"
  test "one ampoule packs every OTP, each release with its own engine only" do
    assert version().otps == ["27", "28", "29"]
    {out, 0} = run("app", ["info"])
    [_, engine] = Regex.run(~r/runtime: .* ERTS (\d+)\./, out)
    assert engine == :erlang.system_info(:version) |> to_string() |> String.split(".") |> hd()
    # A packed app is the runtime and one compiled engine (about 8 MB) and itself, where ampoule
    # with every engine and the compiler is more.
    assert File.stat!(bin("bare")).size < File.stat!(ampoule()).size
  end

  @tag feature: "otp-check"
  test "packing refuses a release built with another OTP major" do
    release = Path.join(tmp_dir(), "features")
    File.cp_r!(release_dir(), release)
    File.write!(Path.join(release, "releases/start_erl.data"), "9.9 0.1.0\n")
    assert {:error, {_, out}} = pack("mismatch", ["--config", "config/bare.toml"], release)
    assert out =~ "was built with ERTS 9.9"
  end

  @tag feature: "allow-native"
  test "--allow-native leaves the NIFs out and the rest works" do
    {:ok, log} = pack("no_native", ["--allow-native", "--config", "config/bare.toml"])
    assert log =~ "dropping native code"
    assert {out, 0} = run("no_native", ["eval", "IO.puts(6 * 7)"])
    assert out =~ "42"
    {_, status} = run("no_native", ["eval", "Features.Nif.longjmp(1)"])
    assert status != 0
  end

  @tag feature: "cross-target"
  test "packs for another platform, the NIF engine precompiled for it" do
    # The other platform's own runtime is not built here, so this ampoule stands in for it
    # (--stub): the file cannot run, but its engine is this OTP's, compiled for that CPU.
    other = if target() == "aarch64-linux", do: "x86_64-linux", else: "aarch64-linux"
    {:ok, log} = pack("cross", ["--config", "config/bare.toml", "--target", other, "--stub", "#{other}=#{ampoule()}"])
    assert log =~ "precompiling the engine for #{other}"
    assert File.regular?(Path.join(out("cross"), "features-#{other}"))
  end

  @tag feature: "nif-c"
  test "C NIFs: longjmp and threads" do
    assert eval!("bare", "IO.inspect({Features.Nif.longjmp(7), Features.Nif.thread(21)})") =~ "{7, 42}"
  end

  @tag feature: "nif-cxx"
  test "C++ NIFs: an exception is caught" do
    assert eval!("bare", "IO.inspect({Features.Nif.divide(42, 6), Features.Nif.divide(1, 0)})") =~ "{7, :caught}"
  end
end
