defmodule Features.Packs do
  @moduledoc "The app, released once and packed once per config/*.toml, and how to run what came out."

  def ampoule do
    System.get_env("AMPOULE") || System.find_executable("ampoule") || raise "set AMPOULE to the ampoule binary"
  end

  def release_dir, do: Path.expand("_build/prod/rel/features")
  def out(name), do: Path.expand("_build/packs/#{name}")
  def bin(name), do: Path.join(out(name), "features-#{target()}")

  @doc "This ampoule's target and the OTP majors it packs, from `ampoule version`."
  def version do
    {text, 0} = System.cmd(ampoule(), ["version"])
    [_, target, otps] = Regex.run(~r/\((\S+), OTP ([\d, ]+)\)/, text)
    %{target: target, otps: String.split(otps, ", ")}
  end

  def target, do: version().target

  def build! do
    {:ok, release_log} = ampoule!(["release", "--config", "config/app.toml", "--out", out("app")])
    {:ok, _} = pack("bare", ["--config", "config/bare.toml"])
    {:ok, _} = pack("cli", ["--config", "config/cli.toml"])
    Application.put_env(:features, :release_log, release_log)
  rescue
    e in MatchError -> raise "packing test/features failed:\n#{inspect(e.term, printable_limit: :infinity)}"
  end

  @doc "`ampoule pack` of the release into `out(name)`."
  def pack(name, args, release \\ release_dir()) do
    ampoule!(["pack", release, "--out", out(name) | args])
  end

  def ampoule!(args) do
    case System.cmd(ampoule(), args, env: [{"MIX_ENV", "prod"}], stderr_to_stdout: true) do
      {out, 0} -> {:ok, out}
      {out, status} -> {:error, {status, out}}
    end
  end

  @doc "Runs a packed binary; `{output, status}`."
  def run(name, args, env \\ []), do: PackedApp.run(bin(name), args, env)

  @doc "Evaluates `code` in a packed binary, with run options first; its output, which must come with status 0."
  def eval!(name, code, opts \\ [], env \\ []) do
    case run(name, opts ++ ["eval", code], env) do
      {out, 0} -> out
      {out, status} -> raise ExUnit.AssertionError, message: "eval exited with #{status}:\n#{out}"
    end
  end

  @doc "Evaluates `code` in a started app (Features.Server); the inspected result."
  def ask(app, code) do
    {:ok, s} = :gen_tcp.connect(~c"127.0.0.1", app.port, [:binary, packet: :line, buffer: 65_536, active: false], 5_000)
    :ok = :gen_tcp.send(s, Base.encode64(code) <> "\n")
    {:ok, line} = :gen_tcp.recv(s, 0, 60_000)
    :gen_tcp.close(s)
    line |> String.trim() |> Base.decode64!()
  end

  @doc "A fresh directory, removed after the test."
  def tmp_dir do
    dir = Path.join(System.tmp_dir!(), "features-#{System.pid()}-#{System.unique_integer([:positive])}")
    File.mkdir_p!(dir)
    ExUnit.Callbacks.on_exit(fn -> File.rm_rf!(dir) end)
    dir
  end

  @doc "Waits until `fun` is true, up to `tries` times 250 ms."
  def eventually?(fun, tries \\ 160) do
    cond do
      fun.() -> true
      tries == 0 -> false
      true -> Process.sleep(250) && eventually?(fun, tries - 1)
    end
  end

  @doc "A host TCP server that answers every connection with `text`; its port."
  def host_server(text) do
    {:ok, l} = :gen_tcp.listen(0, [:binary, ip: {127, 0, 0, 1}, active: false, reuseaddr: true])
    {:ok, port} = :inet.port(l)
    pid = spawn(fn -> receive do: (:go -> answer(l, text)) end)
    :ok = :gen_tcp.controlling_process(l, pid)
    send(pid, :go)
    port
  end

  defp answer(l, text) do
    {:ok, s} = :gen_tcp.accept(l)
    :gen_tcp.send(s, text)
    :gen_tcp.close(s)
    answer(l, text)
  end
end

ExUnit.start(timeout: 300_000)
Features.Packs.build!()
