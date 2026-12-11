defmodule FeatureResults do
  @moduledoc """
  An ExUnit formatter for scripts/features.exs: for each test tagged `feature:` (a name or a list
  of them), a JSON line in $FEATURE_RESULTS with the feature, the test and how it went.
  """
  use GenServer

  @impl true
  def init(_opts), do: {:ok, System.fetch_env!("FEATURE_RESULTS")}

  @impl true
  def handle_cast({:test_finished, test}, path) do
    result =
      case test.state do
        nil -> "pass"
        {skipped, _} when skipped in [:skipped, :excluded] -> "skip"
        _ -> "fail"
      end

    for feature <- List.wrap(test.tags[:feature]) do
      line = JSON.encode!(%{feature: feature, test: "#{inspect(test.module)}: #{test.name}", result: result})
      File.write!(path, line <> "\n", [:append])
    end

    {:noreply, path}
  end

  def handle_cast(_event, path), do: {:noreply, path}
end
