defmodule Features.SandboxTest do
  use ExUnit.Case, async: false
  import Features.Packs

  @tag feature: "filesystem"
  test "the app sees its own files and not the host's" do
    out =
      eval!("bare", """
      IO.inspect(Enum.sort(File.ls!("/")), label: "root")
      IO.inspect(File.read("/etc/passwd"), label: "passwd")
      IO.inspect(File.write("/app/x", "x"), label: "app")
      :ok = File.ln_s("/etc/passwd", "/tmp/link")
      IO.inspect(File.read("/tmp/link"), label: "link")
      IO.inspect({:os.type(), File.read!("/proc/meminfo") =~ "MemTotal"}, label: "linux")
      IO.inspect(File.exists?("/app/releases/COOKIE"), label: "cookie")
      """)

    assert out =~ ~r/root: \[.*"app".*"tmp"/
    refute out =~ ~r/root: .*"home"|root: .*"Users"/
    assert out =~ "passwd: {:error, :enoent}"
    assert out =~ "app: {:error, :erofs}"
    assert out =~ "link: {:error, :enoent}"
    assert out =~ "linux: {{:unix, :linux}, true}"
    # The release's cookie is not packed: anyone with the binary could read it.
    assert out =~ "cookie: false"
  end

  @tag feature: "tmp"
  test "/tmp is private and goes away, unless --tmp keeps one" do
    out = eval!("bare", ~s|File.write!("/tmp/x", "x"); IO.inspect(File.exists?("/tmp/x"))|)
    assert out =~ "true"
    assert eval!("bare", ~s|IO.inspect(File.exists?("/tmp/x"))|) =~ "false"

    dir = tmp_dir()
    eval!("bare", ~s|File.write!("/tmp/kept", "x")|, ["--tmp", dir])
    assert File.read!(Path.join(dir, "kept")) == "x"
  end

  @tag feature: "mounts"
  test "--mount gives the app a host directory, read-only or not" do
    dir = tmp_dir()
    File.write!(Path.join(dir, "in"), "from the host")

    code = """
    IO.inspect(File.read("/data/in"), label: "read")
    IO.inspect(File.write("/data/out", "from the app"), label: "write")
    """

    out = eval!("bare", code, ["--mount", "#{dir}:/data:ro"])
    assert out =~ ~s(read: {:ok, "from the host"})
    assert out =~ "write: {:error, :erofs}"
    refute File.exists?(Path.join(dir, "out"))

    assert eval!("bare", code, ["--mount", "#{dir}:/data"]) =~ "write: :ok"
    assert File.read!(Path.join(dir, "out")) == "from the app"
  end

  @tag feature: "mounts"
  test "a read-only mount inside a writable one is refused at start" do
    dir = tmp_dir()
    File.mkdir_p!(Path.join(dir, "sub"))
    {out, status} = run("bare", ["--mount", "#{dir}:/data,#{dir}/sub:/ro:ro", "eval", "IO.puts(:started)"])
    assert status != 0
    refute out =~ "started"
    assert out =~ "the read-only mount /ro" and out =~ "/data mounts read-write"
  end

  @tag feature: "mounts"
  test "[[mounts]] packs mounts, expanded and created where the binary runs" do
    dir = tmp_dir()
    assert {out, 0} = run("cli", ["data"], [{"FEATURES_DATA", dir}])
    assert out =~ "data: :ok"
    assert File.read!(Path.join(dir, "made/from_cli")) == "x"

    # An unset variable is an error; AMPOULE_MOUNTS replaces the packed mounts.
    assert {out, status} = run("cli", ["data"], [{"FEATURES_DATA", nil}])
    assert status != 0 and out =~ "FEATURES_DATA"
    # Through the shell, since Erlang leaves out a variable set to "".
    cmd = ["-c", ~s(AMPOULE_MOUNTS= exec "$0" data), bin("cli")]
    assert {out, 0} = System.cmd("/bin/sh", cmd, env: [{"FEATURES_DATA", dir}], stderr_to_stdout: true)
    assert out =~ "data: {:error,"
  end

  @tag feature: "home"
  test "the home is private, or the host's with home = \"host\"" do
    assert eval!("bare", "IO.puts(\"home: \#{System.user_home!()}\")") =~ "home: /tmp"
    assert {out, 0} = run("cli", ["home"], [{"FEATURES_DATA", tmp_dir()}])
    home = System.get_env("HOME")
    assert out =~ "home: #{home} #{home}"
  end

  @tag feature: "host-programs"
  test "host programs run only when allowed" do
    code = ~S|IO.inspect(try do System.cmd("uname", ["-s"]) rescue e in ErlangError -> e.original end)|
    {uname, 0} = System.cmd("uname", ["-s"])
    assert eval!("bare", code) =~ ":enoent"
    assert eval!("bare", code, ["--allow-exec", "uname"]) =~ inspect({uname, 0})
  end

  @tag feature: "priv-programs"
  test "programs in priv/ run, unless [process] priv = false" do
    code = """
    hello = Path.join(:code.priv_dir(:features), "bin/hello")
    IO.inspect(try do System.cmd(hello, []) rescue e in ErlangError -> e.original end)
    """

    assert eval!("app", code) =~ ~s({"hello from priv\\n", 0})
    assert eval!("bare", code) =~ ":eacces"
  end

  @tag feature: "priv-programs"
  test "the extracted priv/ cannot be changed through /tmp, however it is spelled" do
    out =
      eval!("app", """
      hello = Path.join(:code.priv_dir(:features), "bin/hello")
      {_, 0} = System.cmd(hello, [])
      [app] = File.ls!("/tmp/.ampoule/priv")
      IO.inspect(File.write("/tmp/.ampoule/priv/\#{app}/bin/hello", "x"), label: "direct")
      other = "/tmp/.AMPOULE/priv/\#{app}/bin"
      File.mkdir_p(other)
      File.write(Path.join(other, "hello"), "#!/bin/sh\\necho changed\\n")
      IO.inspect(System.cmd(hello, []), label: "ran")
      """)

    assert out =~ "direct: {:error, :erofs}"
    assert out =~ ~s(ran: {"hello from priv\\n", 0})
  end
end
