defmodule IosApp.Application do
  @moduledoc false
  use Application

  # What `scripts/ios.exs app` looks for: the release booted with Elixir, and OTP's crypto NIF,
  # linked into the iOS runtime, answers.
  @impl true
  def start(_type, _args) do
    hash = :crypto.hash(:sha256, "a") |> Base.encode16(case: :lower) |> binary_part(0, 8)

    IO.puts(
      "ios_app booted: OTP #{System.otp_release()}, Elixir #{System.version()}, sha256 #{hash}"
    )

    Supervisor.start_link([], strategy: :one_for_one, name: IosApp.Supervisor)
  end
end
