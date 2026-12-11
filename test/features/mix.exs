defmodule Features.MixProject do
  use Mix.Project

  # The app scripts/features.exs packs to check ampoule's features one by one (test/e2e): a C and
  # C++ NIF, a small server, and one ampoule.toml per way of packing it (config/*.toml).
  def project do
    [
      app: :features,
      version: "0.1.0",
      elixir: "~> 1.18",
      start_permanent: Mix.env() == :prod,
      compilers: [:elixir_make] ++ Mix.compilers(),
      make_targets: ["all"],
      make_clean: ["clean"],
      elixirc_paths: if(Mix.env() == :test, do: ["lib", "../../examples/_shared"], else: ["lib"]),
      deps: [{:elixir_make, "~> 0.9", runtime: false}],
      # Two, for `ampoule release --name`.
      default_release: :features,
      releases: [features: [], other: []],
      # The suite tests the packed binary, not the app inside `mix test`.
      aliases: [test: "test --no-start"]
    ]
  end

  def application do
    [extra_applications: [:logger, :crypto, :public_key, :ssl], mod: {Features.Application, []}]
  end
end
