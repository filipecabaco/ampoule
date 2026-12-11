defmodule Features.Application do
  @moduledoc false
  use Application

  @impl true
  def start(_type, _args) do
    Supervisor.start_link([{Features.Server, 4000}], strategy: :one_for_one)
  end

  # Runs only when the release shuts down through init:stop().
  @impl true
  def prep_stop(state) do
    IO.puts("features: stopping cleanly")
    state
  end
end
