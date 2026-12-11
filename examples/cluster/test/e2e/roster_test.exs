defmodule Roster.E2ETest do
  # Packs the app once and starts two nodes from the binary, a and b, without epmd. Both listen on
  # the distribution port 9100 inside, mapped to two free host ports (--port-map); a reaches b's
  # 9100 through --rewrite-connect, the way two machines would each have their own 9100.
  use ExUnit.Case, async: false

  @moduletag feature: "cluster"

  @a :"a@127.0.0.1"
  @b :"b@127.0.0.1"

  setup_all do
    bin = PackedApp.pack!()
    cookie = "roster-e2e-#{System.unique_integer([:positive])}"
    env = [{"RELEASE_COOKIE", cookie}]
    b = PackedApp.start!(bin, ["--node", "#{@b}", "start"], guest_port: 9100, env: env)

    # --listen leaves out the distribution port; the runtime allows it all the same.
    a_args = ["--node", "#{@a}", "--listen", "4000", "--rewrite-connect", "127.0.0.1:9100=127.0.0.1:#{b.port}", "start"]
    a = PackedApp.start!(bin, a_args, guest_port: 9100, env: [{"ROSTER_PEERS", "#{@b}"} | env])

    on_exit(fn ->
      PackedApp.stop(a)
      PackedApp.stop(b)
    end)

    %{bin: bin, a: a, b: b, env: env, cookie: cookie}
  end

  # `rpc` on a node: a hidden node from the same binary, connecting to the node's host port.
  defp rpc(bin, node, app, expr, env, opts \\ []) do
    PackedApp.run(bin, opts ++ ["--node", "#{node}", "--dist-port", "#{app.port}", "rpc", expr], env)
  end

  defp eventually(fun, tries \\ 40) do
    case fun.() do
      {:ok, v} -> v
      {:error, _} when tries > 0 -> Process.sleep(500) && eventually(fun, tries - 1)
      {:error, last} -> flunk("never happened; last: #{inspect(last)}")
    end
  end

  test "info shows the distribution settings", %{bin: bin} do
    {out, 0} = PackedApp.run(bin, ["info"])
    assert out =~ "dist:      -name roster (port 9100, no epmd)"
  end

  test "the nodes connect, and each sees the other's member", %{bin: bin, a: a, b: b, env: env} do
    for {node, app} <- [{@a, a}, {@b, b}] do
      eventually(fn ->
        case rpc(bin, node, app, "IO.inspect(Roster.members())", env) do
          {out, 0} -> if out =~ ~s([:"a@127.0.0.1", :"b@127.0.0.1"]), do: {:ok, out}, else: {:error, out}
          other -> {:error, other}
        end
      end)
    end
  end

  test "calls go both ways", %{bin: bin, a: a, b: b, env: env} do
    eventually(fn ->
      if elem(rpc(bin, @a, a, "IO.inspect(Node.list())", env), 0) =~ "b@", do: {:ok, nil}, else: {:error, nil}
    end)

    {out, 0} = rpc(bin, @a, a, ~s|IO.inspect(:erpc.call(:"#{@b}", Roster, :roll_call, []))|, env)
    assert out =~ ~s([here: :"a@127.0.0.1", here: :"b@127.0.0.1"])
    {out, 0} = rpc(bin, @b, b, ~s|IO.inspect(:erpc.call(:"#{@a}", :erlang, :node, []))|, env)
    assert out =~ ~s(:"a@127.0.0.1")
  end

  @tag feature: "rpc-remote"
  test "rpc runs where the node is, with its environment", %{bin: bin, a: a, env: env} do
    {out, 0} =
      rpc(bin, @a, a, ~s|IO.inspect({node(), System.get_env("RELEASE_NODE"), System.get_env("RELEASE_COOKIE")})|, env)

    assert out =~ ~s({:"a@127.0.0.1", "a@127.0.0.1", nil})
  end

  test "a native node joins with the same cookie, and the packed node calls it back", %{a: a, cookie: cookie} do
    # Hidden, not listening, reaching a on its mapped port.
    flags = "-start_epmd false -erl_epmd_port #{a.port} -dist_listen false -hidden"

    code = """
    true = Node.connect(:"#{@a}")
    IO.inspect(:erpc.call(:"#{@a}", Roster, :members, []), label: "members")
    IO.inspect(:erpc.call(:"#{@a}", :erpc, :call, [node(), System, :otp_release, []]), label: "called back")
    """

    args = ["--name", "native@127.0.0.1", "--cookie", cookie, "--erl", flags, "-e", code]
    {out, status} = System.cmd("elixir", args, stderr_to_stdout: true)
    assert status == 0, out
    assert out =~ ~r/members: .*:"a@127\.0\.0\.1"/
    assert out =~ ~s(called back: "#{System.otp_release()}")
  end

  @tag feature: "rpc-remote"
  test "the cookie comes from a file as well, and a wrong one is refused", %{bin: bin, a: a, cookie: cookie} do
    file = Path.join(System.tmp_dir!(), "roster-cookie-#{System.unique_integer([:positive])}")
    File.write!(file, cookie <> "\n")

    try do
      {out, 0} = rpc(bin, @a, a, "IO.inspect(node())", [], ["--cookie-file", file])
      assert out =~ ~s(:"a@127.0.0.1")
    after
      File.rm(file)
    end

    {out, status} = rpc(bin, @a, a, "IO.inspect(node())", [{"RELEASE_COOKIE", "wrong"}])
    assert status != 0
    assert out =~ "noconnection"
    refute out =~ cookie
  end

  @tag feature: "rpc-remote"
  test "remote opens a shell on a running node", %{bin: bin, env: env} do
    # A node of its own: ending a remote shell can stop the node it is attached to.
    c = PackedApp.start!(bin, ["--node", "c@127.0.0.1", "start"], guest_port: 9100, env: env)
    args = ["--node", "c@127.0.0.1", "--dist-port", "#{c.port}", "remote"]
    charlists = for {k, v} <- env, do: {String.to_charlist(k), String.to_charlist(v)}
    shell = Port.open({:spawn_executable, bin}, [:binary, :exit_status, :stderr_to_stdout, args: args, env: charlists])
    {:os_pid, pid} = Port.info(shell, :os_pid)

    try do
      Port.command(shell, "Roster.members()\n")
      out = read_until(shell, ~s([:"c@127.0.0.1"]))
      assert out =~ "iex(c@127.0.0.1)1>"
      assert out =~ ~s([:"c@127.0.0.1"])
    after
      # Killed: the remote shell of OTP 27.0 and 28.0 does not exit when its input ends.
      System.cmd("kill", ["-KILL", "#{pid}"], stderr_to_stdout: true)
      PackedApp.stop(c)
    end
  end

  # The port's output up to `text`, or all there was when it exits or falls silent.
  defp read_until(port, text, out \\ "") do
    receive do
      {^port, {:data, data}} ->
        if String.contains?(out <> data, text), do: out <> data, else: read_until(port, text, out <> data)

      {^port, {:exit_status, _}} ->
        out
    after
      60_000 -> out
    end
  end
end
