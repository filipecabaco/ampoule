#!/usr/bin/env elixir

# Check every ampoule feature with the Erlang/OTP and Elixir on PATH, and give each a thumbs up or
# down. Runs scripts/smoke.exs, test/features and the examples' suites: a feature passes when every
# test tagged with it (`@tag feature: "..."`) does, and fails when one fails or none ran, so a test
# that is removed, renamed or never reached shows.
#
#   elixir scripts/features.exs run [--ampoule PATH] [--label TEXT] [--out FILE] [--skip FEATURE]...
#   elixir scripts/features.exs report DIR
#
#   --ampoule PATH  the binary to test (default: runner/target/release/ampoule)
#   --label TEXT    what to call this run in the report (default: the OTP and Elixir versions)
#   --out FILE      write the verdicts as JSON
#   --skip FEATURE  leave a feature out (phoenix-ecto without Postgres), and the example with it
#   report DIR      one table, feature by run, from every JSON file in DIR
#
# Tables also go to $GITHUB_STEP_SUMMARY. Needs what scripts/examples.exs needs.

defmodule Features do
  @root Path.expand("..", __DIR__)

  @features [
    {"release", "`ampoule release`"},
    {"pack", "`ampoule pack`, `--out`, `--name`"},
    {"run", "`ampoule run` without packing"},
    {"single-file", "One file, no Erlang installed"},
    {"prune", "Release pruned and stripped"},
    {"config-check", "`ampoule.toml` validated"},
    {"otp-detect", "Engine chosen for the release's OTP"},
    {"otp-check", "Another OTP major refused"},
    {"allow-native", "`--allow-native`"},
    {"cross-target", "Packing for another platform"},
    {"elixir", "Elixir and OTP standard library"},
    {"start-stop", "`start`, clean stop on signals"},
    {"eval", "`eval`"},
    {"commands", "`[commands]`"},
    {"serve", "`serve` sequences"},
    {"env", "`[env]`, `[start.env]`, `--env`"},
    {"main", "CLI mode (`main`, `--vm`)"},
    {"info", "`info`, `help`"},
    {"vm", "`vm` with raw `erl` arguments"},
    {"vm-flags", "VM flags, `--schedulers`"},
    {"mode", "Embedded and interactive code loading"},
    {"terminal", "Terminal size and colours"},
    {"terminal-raw", "Raw terminal mode (TUIs), resizes, terminal restored"},
    {"filesystem", "Filesystem sandbox"},
    {"tmp", "Private `/tmp`, `--tmp`"},
    {"mounts", "`--mount`, `[[mounts]]`"},
    {"home", "`home = \"host\"`"},
    {"host-programs", "Host programs (ports, `System.cmd`)"},
    {"priv-programs", "Programs in `priv/`"},
    {"tcp", "TCP"},
    {"udp", "UDP, interfaces"},
    {"unix-sockets", "Unix sockets"},
    {"dns-hosts", "Name lookup, `--host`"},
    {"network-policy", "Network policy"},
    {"tls", "TLS"},
    {"crypto", "Crypto (OpenSSL)"},
    {"memory-cap", "`--memory-max`"},
    {"memory-alarm", "Memory alarm, `--restart`"},
    {"idle-stop", "`--idle-stop`"},
    {"engine-cache", "Engine cache"},
    {"cluster", "Clustering without epmd"},
    {"epmd", "Clustering with the host's epmd"},
    {"rpc-remote", "`rpc`, `remote`, cookies"},
    {"nif-c", "C NIFs"},
    {"nif-cxx", "C++ NIFs"},
    {"nif-rust", "Rust NIFs"},
    {"sqlite", "SQLite"},
    {"web-app", "Web app (Bandit, Francis, SSE)"},
    {"phoenix-ecto", "Phoenix, Ecto, Postgres"},
    {"smoke", "Smoke test (memory returned, outbound TLS)"}
  ]

  # An example skipped with a feature.
  @examples_of %{"phoenix-ecto" => "phoenix_ecto"}

  def main(["run" | argv]), do: run(argv)
  def main(["report", dir]), do: report(dir)
  def main(_), do: fail("usage: features.exs run [options] | report DIR (see the top of the file)")

  # ---------------------------------------------------------------------------------------------

  defp run(argv) do
    {opts, []} =
      OptionParser.parse!(argv, strict: [ampoule: :string, label: :string, out: :string, skip: [:string, :keep]])

    skip = Keyword.get_values(opts, :skip)
    for s <- skip, not List.keymember?(@features, s, 0), do: fail("unknown feature #{s}")
    # Raw terminal mode needs OTP 28 or later: on 27 single keys don't arrive, natively too.
    skip = if System.otp_release() < "28", do: Enum.uniq(["terminal-raw" | skip]), else: skip
    ampoule = Path.expand(Keyword.get(opts, :ampoule, Path.join(@root, "runner/target/release/ampoule")))
    File.exists?(ampoule) || fail("#{ampoule} not found")
    label = Keyword.get(opts, :label, "OTP #{System.otp_release()}, Elixir #{System.version()}")

    results = Path.join(System.tmp_dir!(), "ampoule-features-#{System.pid()}.jsonl")
    File.write!(results, "")

    env = [
      {"AMPOULE", ampoule},
      {"AMPOULE_WASI_SDK", System.get_env("AMPOULE_WASI_SDK", Path.join(@root, "build/wasi-sdk"))},
      {"AMPOULE_KIT", System.get_env("AMPOULE_KIT", Path.join(@root, "build/engines/otp#{System.otp_release()}/kit"))},
      {"FEATURE_RESULTS", results},
      {"MIX_ENV", "test"}
    ]

    step("smoke")
    smoke = sh("elixir", [Path.join(@root, "scripts/smoke.exs"), "--ampoule", ampoule, "--network"], @root, env)

    skipped_examples = for s <- skip, e = @examples_of[s], do: e

    examples =
      for mix <- @root |> Path.join("examples/*/mix.exs") |> Path.wildcard() |> Enum.sort(),
          dir = Path.dirname(mix),
          Path.basename(dir) not in skipped_examples,
          do: dir

    suites = [Path.join(@root, "test/features") | examples]
    failed = for dir <- suites, not suite(dir, env), do: Path.relative_to(dir, @root)

    tests =
      [%{"feature" => "smoke", "test" => "scripts/smoke.exs", "result" => if(smoke, do: "pass", else: "fail")}] ++
        (results |> File.stream!() |> Enum.map(&JSON.decode!/1))

    File.rm(results)

    for t <- tests,
        not List.keymember?(@features, t["feature"], 0),
        do: fail("#{t["test"]}: unknown feature #{t["feature"]}")

    by_feature = Enum.group_by(tests, & &1["feature"], & &1["result"])

    verdicts =
      Map.new(@features, fn {id, _} ->
        {id,
         cond do
           id in skip -> "skip"
           Enum.any?(by_feature[id] || [], &(&1 == "fail")) -> "fail"
           "pass" in (by_feature[id] || []) -> "pass"
           true -> "missing"
         end}
      end)

    if out = opts[:out] do
      File.mkdir_p!(Path.dirname(out))
      File.write!(out, JSON.encode!(%{label: label, verdicts: verdicts}))
    end

    publish("## #{label}\n\n" <> table([%{"label" => label, "verdicts" => verdicts}]))
    bad = for {id, _} <- @features, verdicts[id] in ["fail", "missing"], do: id
    for t <- tests, t["result"] == "fail", do: IO.puts("👎 #{t["feature"]}: #{t["test"]}")

    # A suite can fail without a feature doing so: a test with no tag.
    if bad != [] or failed != [] do
      fail("features: #{Enum.join(bad, ", ")}; suites: #{Enum.join(failed, ", ")}")
    end
  end

  # The same code and the same dependencies on every version: --check-locked refuses a toolchain that
  # would resolve others.
  defp suite(dir, env) do
    step(Path.relative_to(dir, @root))
    formatter = Path.join(@root, "test/feature_results.exs")
    shared = File.read!(Path.join(@root, "examples/_shared/packed_app.ex"))

    if File.read!(Path.join(dir, "test/support/packed_app.ex")) != shared,
      do: fail("#{dir}/test/support/packed_app.ex differs from examples/_shared/packed_app.ex")

    args = ["-r", formatter, "-S", "mix", "test", "--formatter", "FeatureResults", "--formatter", "ExUnit.CLIFormatter"]
    sh("mix", ["deps.get", "--check-locked"], dir, env) and sh("elixir", args, dir, env)
  end

  # ---------------------------------------------------------------------------------------------

  defp report(dir) do
    runs =
      dir
      |> Path.join("**/*.json")
      |> Path.wildcard()
      |> Enum.map(&(&1 |> File.read!() |> JSON.decode!()))
      |> Enum.sort_by(& &1["label"])

    if runs == [], do: fail("no results in #{dir}")
    publish("## Features by Erlang/OTP and Elixir version\n\n" <> table(runs))
  end

  defp table(runs) do
    header = ["| Feature |" | Enum.map(runs, &" #{&1["label"]} |")]
    rule = ["|---|" | Enum.map(runs, fn _ -> ":-:|" end)]

    rows =
      for {id, title} <- @features do
        ["| #{title} |" | Enum.map(runs, &" #{mark(&1["verdicts"][id])} |")]
      end

    [header, rule | rows]
    |> Enum.map_join("\n", &Enum.join/1)
    |> Kernel.<>("\n\n👍 works · 👎 failed · ❔ no test ran · – left out\n")
  end

  defp mark("pass"), do: "👍"
  defp mark("fail"), do: "👎"
  defp mark("skip"), do: "–"
  defp mark(_), do: "❔"

  defp publish(markdown) do
    IO.puts(markdown)
    if path = System.get_env("GITHUB_STEP_SUMMARY"), do: File.write!(path, markdown <> "\n", [:append])
  end

  defp sh(bin, args, dir, env) do
    {_, status} = System.cmd(bin, args, cd: dir, env: env, into: IO.stream(), stderr_to_stdout: true)
    status == 0
  end

  defp step(name), do: IO.puts("#{IO.ANSI.bright()}==> #{name}#{IO.ANSI.reset()}")

  defp fail(msg) do
    IO.puts(:stderr, "#{IO.ANSI.red()}features: #{msg}#{IO.ANSI.reset()}")
    System.halt(1)
  end
end

Features.main(System.argv())
