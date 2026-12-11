defmodule Features.Regexes do
  @moduledoc "A regex in a function body, compiled with the module: its form changed with OTP 28."

  def year(text), do: Regex.run(~r/(?<year>\d{4})-\d{2}/u, text, capture: ["year"])
end
