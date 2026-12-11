defmodule Features.Server do
  @moduledoc """
  Lets the suite look inside a started app: evaluates each line (Base64 of an Elixir expression)
  and answers with Base64 of the inspected result. A test fixture, on loopback only.
  """
  use Task, restart: :permanent

  def start_link(port), do: Task.start_link(__MODULE__, :listen, [port])

  def listen(port) do
    opts = [:binary, packet: :line, buffer: 65_536, active: false, reuseaddr: true, ip: {127, 0, 0, 1}]
    {:ok, socket} = :gen_tcp.listen(port, opts)
    accept(socket)
  end

  defp accept(socket) do
    {:ok, client} = :gen_tcp.accept(socket)
    pid = spawn(fn -> receive do: (:go -> serve(client)) end)
    :gen_tcp.controlling_process(client, pid)
    send(pid, :go)
    accept(socket)
  end

  defp serve(client) do
    with {:ok, line} <- :gen_tcp.recv(client, 0) do
      {value, _} = line |> String.trim() |> Base.decode64!() |> Code.eval_string()
      :gen_tcp.send(client, Base.encode64(inspect(value, limit: :infinity)) <> "\n")
      serve(client)
    end
  end
end
