defmodule Features.CLI do
  @moduledoc "The command line of config/cli.toml."

  def main(["boom"]), do: raise("boom")
  def main(["halt", status]), do: System.halt(String.to_integer(status))
  def main(["hook"]), do: System.at_exit(fn _ -> IO.puts("hook ran") end)
  def main(["home"]), do: IO.puts("home: #{System.user_home!()} #{System.get_env("HOME")}")
  def main(["data"]), do: IO.inspect(File.write("/data/from_cli", "x"), label: "data")
  def main(args), do: IO.inspect(args, label: "main")
end
