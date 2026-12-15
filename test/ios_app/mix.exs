defmodule IosApp.MixProject do
  use Mix.Project

  # What `scripts/ios.exs app` packs with `--target ios` and boots in the simulator, with each
  # OTP and Elixir of versions.json: the oldest Elixir there is the floor.
  def project do
    [app: :ios_app, version: "0.1.0", elixir: "~> 1.18", start_permanent: true, deps: []]
  end

  def application do
    [extra_applications: [:logger, :crypto], mod: {IosApp.Application, []}]
  end
end
