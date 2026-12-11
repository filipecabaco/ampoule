defmodule Features.Nif do
  @moduledoc "The NIFs in c_src/."
  @on_load :load_nif

  @doc false
  def load_nif do
    :code.priv_dir(:features) |> Path.join("features_nif") |> String.to_charlist() |> :erlang.load_nif(0)
  end

  def longjmp(_n), do: :erlang.nif_error(:not_loaded)
  def thread(_n), do: :erlang.nif_error(:not_loaded)
  def divide(_a, _b), do: :erlang.nif_error(:not_loaded)
end
