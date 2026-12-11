defmodule Features.RuntimeTest do
  use ExUnit.Case, async: false
  import Features.Packs

  @tag feature: "memory-cap"
  test "--memory-max caps the VM, which sees the cap and dies past it" do
    assert eval!("bare", ~s|IO.puts(File.read!("/proc/meminfo"))|, ["--memory-max", "512M"]) =~
             ~r/MemTotal:\s+524288 kB/

    grow = "for _ <- 1..40, do: :binary.copy(<<1>>, 16 * 1_048_576)"
    dir = tmp_dir()
    assert {out, status} = run("bare", ["--tmp", dir, "--memory-max", "256M", "eval", grow])
    assert status != 0
    assert out =~ "Cannot allocate"
  end

  @tag feature: "idle-stop"
  test "--idle-stop stops an idle VM, and a connection wakes it" do
    app = PackedApp.start!(bin("app"), ["--idle-stop", "3s", "start"])
    assert eventually?(fn -> PackedApp.log(app) =~ "VM stopped; waiting" end), PackedApp.log(app)
    assert ask(app, "6 * 7") == "42"
    assert PackedApp.log(app) =~ "starting the VM"
    {status, _} = PackedApp.stop(app)
    assert status == 0
  end

  @tag feature: "engine-cache"
  test "the engine is kept where --native-cache says, and nowhere with off" do
    dir = tmp_dir()
    cache = Path.join(dir, "cache")
    for _ <- 1..2, do: assert(eval!("bare", "IO.puts(6 * 7)", ["--native-cache", cache]) =~ "42")
    assert File.ls!(cache) != []

    home = Path.join(dir, "home")
    File.mkdir_p!(home)
    env = [{"HOME", home}, {"XDG_CACHE_HOME", nil}, {"CACHE_DIRECTORY", nil}]
    assert eval!("bare", "IO.puts(6 * 7)", ["--native-cache", "off"], env) =~ "42"
    assert File.ls!(home) == []
  end
end
