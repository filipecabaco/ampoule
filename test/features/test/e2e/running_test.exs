defmodule Features.RunningTest do
  use ExUnit.Case, async: false
  import Features.Packs

  @tag feature: "eval"
  test "eval takes arguments and exits with the code's status" do
    {out, 0} = run("bare", ["eval", "IO.inspect(System.argv())", "a", "--b"])
    assert out =~ ~s(["a", "--b"])
    assert {_, 3} = run("bare", ["eval", "System.halt(3)"])
    assert {out, status} = run("bare", ["eval", "raise \"boom\""])
    assert status != 0 and out =~ "boom"
  end

  @tag feature: "elixir"
  test "Elixir and OTP work as they do natively" do
    out =
      eval!("bare", ~S"""
      checks = [
        regex: Features.Regexes.year("on 2026-12") == ["2026"],
        runtime_regex: Regex.replace(Regex.compile!("l+"), "hello", "L") == "heLo",
        tasks: 1..100 |> Task.async_stream(&(&1 * 2)) |> Enum.sum_by(&elem(&1, 1)) == 10_100,
        bignums: rem(Integer.pow(3, 200), 1_000_007) == :binary.decode_unsigned(:crypto.mod_pow(3, 200, 1_000_007)),
        floats: :math.sqrt(2.0) |> Float.round(6) == 1.414214,
        unicode: String.upcase("olá") == "OLÁ",
        ets: (t = :ets.new(:t, [:ordered_set]); :ets.insert(t, [{2}, {1}]); :ets.tab2list(t) == [{1}, {2}]),
        terms: :erlang.binary_to_term(:erlang.term_to_binary(%{a: [1, 2.0, "x"]})) == %{a: [1, 2.0, "x"]},
        zlib: :zlib.gunzip(:zlib.gzip("x")) == "x",
        json: JSON.decode!(JSON.encode!(%{"a" => [1, nil]})) == %{"a" => [1, nil]},
        dates: Date.diff(~D[2028-03-01], ~D[2028-02-28]) == 2,
        compile: match?([{_, _}], Code.compile_string("defmodule Made, do: def x, do: 1")),
        timers: (Process.send_after(self(), :ping, 50); receive do: (:ping -> true), after: (5_000 -> false)),
        hash: Base.encode16(:crypto.hash(:sha256, ""), case: :lower) |> String.starts_with?("e3b0c442"),
        errors: (try do raise(ArgumentError) rescue ArgumentError -> true end)
      ]

      IO.inspect(for({name, ok} <- checks, ok != true, do: name), label: "failed")
      """)

    assert out =~ "failed: []"
  end

  @tag feature: "commands"
  test "a [commands] entry is a command of the binary, and gets its arguments" do
    {out, 0} = run("app", ["args", "a", "--b"])
    assert out =~ ~s(argv: ["a", "--b"])
  end

  @tag feature: "commands"
  test "an unknown command fails" do
    {out, status} = run("app", ["nope"])
    assert status != 0 and out =~ "unknown command nope"
  end

  @tag feature: "serve"
  test "serve runs its steps in order, and a step with `when` only when it holds" do
    {out, 0} = run("app", ["serve"])
    assert out =~ ~r/step ran.*argv: \[\]/s
    refute out =~ "skipped step ran"
    {out, 0} = run("app", ["serve"], [{"RUN_SKIPPED", "yes"}])
    assert out =~ ~r/step ran.*skipped step ran.*argv: \[\]/s
  end

  @tag feature: "env"
  test "[env] gives defaults, the real environment and --env win, reserved variables stay out" do
    code =
      ~s|IO.inspect(Enum.map(~w(FROM_ENV OVERRIDDEN FROM_HOST FROM_FLAG RELEASE_FOO ONLY_START), &System.get_env/1))|

    env = [{"OVERRIDDEN", "host"}, {"FROM_HOST", "host"}, {"RELEASE_FOO", "host"}]
    assert eval!("app", code, ["--env", "FROM_FLAG=flag"], env) =~ ~s(["packed", "host", "host", "flag", nil, nil])
  end

  @tag feature: "env"
  test "[start.env] applies to start" do
    app = PackedApp.start!(bin("app"), ["start"])
    assert ask(app, ~s|{System.get_env("ONLY_START"), System.get_env("FROM_ENV")}|) == ~s({"packed", "packed"})
    PackedApp.stop(app)
  end

  @tag feature: "start-stop"
  test "SIGTERM and SIGINT stop the app in order, SIGQUIT at once" do
    for {signal, clean} <- [{"TERM", true}, {"INT", true}, {"QUIT", false}] do
      app = PackedApp.start!(bin("app"), ["start"])
      System.cmd("kill", ["-#{signal}", app.os_pid])
      gone? = fn -> match?({_, s} when s != 0, System.cmd("kill", ["-0", app.os_pid], stderr_to_stdout: true)) end
      assert eventually?(gone?), "still running after SIG#{signal}"
      # Gone already: this only collects its status and log.
      {status, log} = PackedApp.stop(app)
      if clean, do: assert(status == 0, "status #{status} after SIG#{signal}:\n#{log}")
      assert log =~ "features: stopping cleanly" == clean, "SIG#{signal}:\n#{log}"
    end
  end

  @tag feature: "main"
  test "with main, the command line is the app's" do
    env = [{"FEATURES_DATA", tmp_dir()}]
    assert {out, 0} = run("cli", ["pull", "--help"], env)
    assert out =~ ~s(main: ["pull", "--help"])
    assert {out, 0} = run("cli", [], env)
    assert out =~ "main: []"
    assert {out, 0} = run("cli", ["hook"], env)
    assert out =~ "hook ran"
    assert {_, 4} = run("cli", ["halt", "4"], env)
    assert {out, 1} = run("cli", ["boom"], env)
    assert out =~ "(RuntimeError) boom"
  end

  @tag feature: "main"
  test "--vm reaches the runtime's own commands" do
    env = [{"FEATURES_DATA", tmp_dir()}]
    assert {out, 0} = run("cli", ["--vm", "info"], env)
    assert out =~ ~r/main:\s+Features\.CLI\.main/
    assert {out, 0} = run("cli", ["--vm", "eval", "IO.puts(6 * 7)"], env)
    assert out =~ "42"
  end

  @tag feature: "info"
  test "info and help describe the binary" do
    {out, 0} = run("app", ["info"])
    assert out =~ ~r/commands:\s+args, skipped, step/
    assert out =~ ~r/nifs:\s+features_nif/
    assert out =~ ~r/network:\s+listen \[4000\]/
    {out, _} = run("app", ["help"])
    assert out =~ "eval"
  end

  @tag feature: "vm"
  test "vm runs the VM with erl's own arguments" do
    {out, 0} = run("bare", ["vm", "--", "-noshell", "-eval", ~s|io:format("vm ~p~n", [6 * 7]), halt().|])
    assert out =~ "vm 42"
  end

  @tag feature: "vm-flags"
  test "VM flags: ampoule.toml's, then --vm-args, then --schedulers" do
    code = "IO.puts(\"schedulers: \#{:erlang.system_info(:schedulers)}\")"
    assert eval!("app", code) =~ "schedulers: 2"
    assert eval!("app", code, ["--vm-args", "+S 3:3"]) =~ "schedulers: 3"
    assert eval!("app", code, ["--vm-args", "+S 3:3", "--schedulers", "4"]) =~ "schedulers: 4"
  end

  @tag feature: "mode"
  test "start loads code embedded, or --mode interactive" do
    for {args, mode} <- [{["start"], "embedded"}, {["--mode", "interactive", "start"], "interactive"}] do
      app = PackedApp.start!(bin("app"), args)
      assert ask(app, ":code.get_mode()") == ":#{mode}"
      PackedApp.stop(app)
    end
  end

  @tag feature: "terminal"
  test "on a terminal, the app sees one, and its size" do
    code = ~s|IO.inspect({:io.columns(), :io.rows(), IO.ANSI.enabled?()}, label: "tty")|
    command = "stty cols 101 rows 33; '#{bin("bare")}' eval '#{code}'"

    script =
      case :os.type() do
        {:unix, :darwin} -> ~s(exec script -q /dev/null /bin/sh -c "$0" < /dev/null)
        _ -> ~s(exec script -qec "$0" /dev/null < /dev/null)
      end

    {out, _} = System.cmd("/bin/sh", ["-c", script, command], stderr_to_stdout: true)
    assert out =~ "{:ok, 101}", out
    assert out =~ "{:ok, 33}", out
    assert out =~ "true", out
    # Not on one, it does not.
    assert eval!("bare", code) =~ "enotsup"
  end

  @tag feature: "terminal-raw"
  # On OTP 27 raw mode doesn't take keys, natively too, and its user_drv can stop on start.
  if System.otp_release() < "28", do: @tag(skip: "raw terminal mode needs OTP 28 or later")
  test "on a terminal, raw mode takes it over, resizes arrive, and it is put back at exit" do
    # OTP 27's prim_tty takes SIGWINCH itself, so only 28 and later can watch for it here.
    code = ~S"""
    :ok = :shell.start_interactive({:noshell, :raw})

    if :erlang.system_info(:otp_release) >= ~c"28" do
      defmodule Winch do
        @behaviour :gen_event
        def init(pid), do: {:ok, pid}
        def handle_event(:sigwinch, pid), do: (send(pid, :winch); {:ok, pid})
        def handle_event(_, pid), do: {:ok, pid}
        def handle_call(_, pid), do: {:ok, :ok, pid}
      end

      :gen_event.add_sup_handler(:erl_signal_server, Winch, self())
    end

    IO.write("raw\r\n")
    receive do
      :winch -> IO.write("winch #{elem(:io.columns(), 1)}\r\n")
    after
      5_000 -> IO.write("no winch\r\n")
    end
    """

    modes = ~s[$(stty -a | grep -o -E -- '-?icanon|-?echo ' | tr '\n' ' ')]

    # The app runs alongside so the shell can look at the terminal meanwhile; a non-interactive
    # shell gives such a job /dev/null for stdin unless told otherwise (fd 3: the terminal itself,
    # as macOS cannot poll /dev/tty).
    command =
      "export TERM=xterm-256color; exec 3<&0; stty cols 80 rows 24; echo before #{modes}; " <>
        "'#{bin("bare")}' eval '#{code}' <&3 & " <>
        "sleep 3; echo during #{modes}; stty cols 91 rows 20; wait; echo after #{modes}"

    script =
      case :os.type() do
        {:unix, :darwin} -> ~s(exec script -q /dev/null /bin/sh -c "$0" < /dev/null)
        _ -> ~s(exec script -qec "$0" /dev/null < /dev/null)
      end

    {out, _} = System.cmd("/bin/sh", ["-c", script, command], stderr_to_stdout: true)
    assert out =~ ~r/before icanon echo/, out
    assert out =~ "raw", out
    assert out =~ ~r/during -icanon -echo/, out
    if System.otp_release() >= "28", do: assert(out =~ "winch 91", out)
    assert out =~ ~r/after icanon echo/, out
  end
end
