defmodule Features.NetworkTest do
  use ExUnit.Case, async: false
  import Features.Packs

  @connect """
  connect = fn port ->
    with {:ok, s} <- :gen_tcp.connect({127, 0, 0, 1}, port, [:binary, active: false], 5_000), do: :gen_tcp.recv(s, 0, 5_000)
  end
  """

  @tag feature: "tcp"
  test "connects to the host, and serves it" do
    port = host_server("hello")
    assert eval!("bare", @connect <> "IO.inspect(connect.(#{port}))") =~ ~s({:ok, "hello"})
    app = PackedApp.start!(bin("app"), ["start"])
    assert ask(app, "6 * 7") == "42"
    PackedApp.stop(app)
  end

  @tag feature: "network-policy"
  test "--deny-connect refuses and --rewrite-connect redirects" do
    port = host_server("hello")
    code = @connect <> "IO.inspect(connect.(#{port}), label: \"direct\"); IO.inspect(connect.(1), label: \"rewritten\")"
    assert eval!("bare", code, ["--deny-connect", "127.0.0.1:#{port}"]) =~ "direct: {:error,"

    assert eval!("bare", code, ["--rewrite-connect", "127.0.0.1:1=127.0.0.1:#{port}"]) =~
             ~s(rewritten: {:ok, "hello"})
  end

  @tag feature: "network-policy"
  test "[network] listen limits what the app binds" do
    code = "IO.inspect(:gen_tcp.listen(5555, []))"
    assert eval!("app", code) =~ "{:error, :eacces}"
    assert eval!("app", code, ["--listen", "5555"]) =~ "{:ok, "
    # An ephemeral port is not in the list either; without a list, any port.
    ephemeral = "IO.inspect(:gen_tcp.listen(0, []))"
    assert eval!("app", ephemeral) =~ "{:error, :eacces}"
    assert eval!("bare", ephemeral) =~ "{:ok, "
  end

  @tag feature: "dns-hosts"
  test "--host names an address" do
    code = ~s|IO.inspect(:inet.getaddr(~c"db.internal", :inet))|
    assert eval!("bare", code, ["--host", "db.internal=127.0.0.9"]) =~ "{:ok, {127, 0, 0, 9}}"
    assert eval!("bare", ~s|IO.inspect(:inet.getaddr(~c"localhost", :inet))|) =~ "{:ok, {127, 0, 0, 1}}"
  end

  @tag feature: "udp"
  test "UDP goes round, and getifaddrs lists the host's interfaces" do
    out =
      eval!("bare", """
      {:ok, a} = :gen_udp.open(0, [:binary, active: false, ip: {127, 0, 0, 1}])
      {:ok, b} = :gen_udp.open(0, [:binary, active: false, ip: {127, 0, 0, 1}])
      {:ok, port} = :inet.port(b)
      :ok = :gen_udp.send(a, {127, 0, 0, 1}, port, "datagram")
      {:ok, {_, _, data}} = :gen_udp.recv(b, 0, 5_000)
      IO.inspect({data, match?({:ok, [_ | _]}, :inet.getifaddrs())})
      """)

    assert out =~ ~s({"datagram", true})
  end

  @tag feature: "unix-sockets"
  test "unix sockets reach a host service mounted in" do
    # A short path: macOS allows a socket 104 bytes.
    dir = "/tmp/features-#{System.pid()}"
    File.mkdir_p!(dir)
    on_exit(fn -> File.rm_rf!(dir) end)
    {:ok, l} = :gen_tcp.listen(0, [:binary, ifaddr: {:local, dir <> "/s"}, active: false])

    spawn_link(fn ->
      {:ok, s} = :gen_tcp.accept(l)
      :gen_tcp.send(s, "hello")
      :gen_tcp.recv(s, 0)
    end)

    out =
      eval!(
        "bare",
        """
        {:ok, s} = :gen_tcp.connect({:local, "/run/app/s"}, 0, [:binary, active: false])
        IO.inspect(:gen_tcp.recv(s, 5, 5_000))
        """,
        ["--mount", "#{dir}:/run/app"]
      )

    assert out =~ ~s({:ok, "hello"})
  end

  @tag feature: "tls"
  test "TLS 1.3 and 1.2, both ends in the app, with peer verification" do
    out =
      eval!("bare", """
      {:ok, _} = Application.ensure_all_started(:ssl)
      ec = [key: {:namedCurve, :secp256r1}, digest: :sha256]
      chain = %{root: ec, intermediates: [], peer: ec}
      %{server_config: server, client_config: client} = :public_key.pkix_test_data(%{server_chain: chain, client_chain: chain})

      for version <- [:"tlsv1.3", :"tlsv1.2"] do
        {:ok, l} = :ssl.listen(0, server ++ [mode: :binary, active: false, versions: [version], ip: {127, 0, 0, 1}])
        {:ok, {_, port}} = :ssl.sockname(l)

        spawn(fn ->
          {:ok, t} = :ssl.transport_accept(l)
          {:ok, s} = :ssl.handshake(t, 10_000)
          :ssl.send(s, "secret")
          Process.sleep(5_000)
        end)

        opts = client ++ [mode: :binary, active: false, versions: [version], verify: :verify_peer, server_name_indication: :disable]
        {:ok, c} = :ssl.connect({127, 0, 0, 1}, port, opts, 10_000)
        {:ok, info} = :ssl.connection_information(c, [:protocol])
        IO.inspect({info[:protocol], :ssl.recv(c, 0, 10_000)})
      end
      """)

    assert out =~ ~s({:"tlsv1.3", {:ok, "secret"}})
    assert out =~ ~s({:"tlsv1.2", {:ok, "secret"}})
  end

  @tag feature: "crypto"
  test "crypto: AEAD, signatures, key agreement, constant-time compare" do
    out =
      eval!("bare", """
      key = :crypto.strong_rand_bytes(32)
      iv = :crypto.strong_rand_bytes(12)
      {sealed, tag} = :crypto.crypto_one_time_aead(:aes_256_gcm, key, iv, "text", "aad", true)
      opened = :crypto.crypto_one_time_aead(:aes_256_gcm, key, iv, sealed, "aad", tag, false)
      {pub, priv} = :crypto.generate_key(:eddsa, :ed25519)
      sig = :crypto.sign(:eddsa, :none, "m", [priv, :ed25519])
      {p1, s1} = :crypto.generate_key(:ecdh, :x25519)
      {p2, s2} = :crypto.generate_key(:ecdh, :x25519)

      IO.inspect([
        opened == "text",
        :crypto.verify(:eddsa, :none, "m", sig, [pub, :ed25519]),
        :crypto.compute_key(:ecdh, p2, s1, :x25519) == :crypto.compute_key(:ecdh, p1, s2, :x25519),
        :crypto.hash_equals("same", "same")
      ])
      """)

    assert out =~ "[true, true, true, true]"
  end

  @tag feature: "epmd"
  test "epmd = host registers with the host's epmd" do
    epmd = System.find_executable("epmd") || Path.join([:code.root_dir(), "bin", "epmd"])
    {_, 0} = System.cmd(epmd, ["-daemon"])
    name = "features#{System.pid()}@127.0.0.1"
    env = [{"RELEASE_COOKIE", "features-#{System.unique_integer([:positive])}"}]
    node = ["--node", name, "--epmd", "host"]
    app = PackedApp.start!(bin("bare"), node ++ ["start"], env: env)
    {names, 0} = System.cmd(epmd, ["-names"])
    result = run("bare", node ++ ["rpc", "IO.puts(\"on \#{node()}\")"], env)
    PackedApp.stop(app)
    assert names =~ "features#{System.pid()}"
    assert {out, 0} = result
    assert out =~ "on #{name}"
  end
end
