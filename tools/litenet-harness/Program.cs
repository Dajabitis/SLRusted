// Runs the game's own LiteNetLib (inside Assembly-CSharp) as a reference peer for the Rust
// transport tests. Nothing else of the game is executed.
//
//   litenet-harness server            echo server; prints "port <n>", then one line per event
//   litenet-harness client <port>     connects to 127.0.0.1:<port> with "accept", runs the traffic
//                                     script against an echoing peer, prints "result ok|fail ..."
//
// Settings match SCP:SL's transport (6 channels, 5 ms update, 1 s ping, 5 s timeout).

using System.Reflection;
using LiteNetLib;

var managed = Environment.GetEnvironmentVariable("SL_MANAGED")
    ?? @"D:\SteamLibrary\steamapps\common\SCP Secret Laboratory Dedicated Server\SCPSL_Data\Managed";
AppDomain.CurrentDomain.AssemblyResolve += (_, e) =>
{
    var path = Path.Combine(managed, new AssemblyName(e.Name).Name + ".dll");
    return File.Exists(path) ? Assembly.LoadFrom(path) : null;
};

return args.FirstOrDefault() switch
{
    "server" => Harness.Server(),
    "client" when args.Length == 2 => Harness.Client(int.Parse(args[1])),
    _ => Harness.Usage(),
};

static class Harness
{
    public static int Usage()
    {
        Console.Error.WriteLine("usage: litenet-harness server | client <port>");
        return 2;
    }

    static NetManager Create(EventBasedNetListener listener) => new(listener)
    {
        ChannelsCount = 6,
        UpdateTime = 5,
        PingInterval = 1000,
        DisconnectTimeout = 5000,
        ReconnectDelay = 1200,
        MaxConnectAttempts = 22,
        IPv6Enabled = false,
    };

    static void Out(string line)
    {
        Console.WriteLine(line);
        Console.Out.Flush();
    }

    public static int Server()
    {
        var listener = new EventBasedNetListener();
        var server = Create(listener);
        listener.ConnectionRequestEvent += request =>
        {
            var data = System.Text.Encoding.ASCII.GetString(request.Data.GetRemainingBytes());
            Out($"request {data}");
            switch (data)
            {
                case "accept": request.Accept(); break;
                case "reject": request.Reject(System.Text.Encoding.ASCII.GetBytes("go away")); break;
                default: request.RejectForce(System.Text.Encoding.ASCII.GetBytes("forced")); break;
            }
        };
        listener.PeerConnectedEvent += peer => Out($"connected {peer.Id}");
        listener.NetworkReceiveEvent += (peer, reader, channel, delivery) =>
        {
            var data = reader.GetRemainingBytes();
            peer.Send(data, 0, data.Length, channel, delivery); // echo on the same channel and delivery method
            reader.Recycle();
        };
        listener.PeerDisconnectedEvent += (peer, info) =>
            Out($"disconnected {info.Reason} {(info.AdditionalData.AvailableBytes > 0 ? Convert.ToHexString(info.AdditionalData.GetRemainingBytes()) : "")}".TrimEnd());
        server.Start(System.Net.IPAddress.Loopback, System.Net.IPAddress.IPv6Loopback, 0);
        Out($"port {server.LocalPort}");
        // Runs until killed by the test (or for at most 90 s).
        var deadline = DateTime.UtcNow.AddSeconds(90);
        while (DateTime.UtcNow < deadline)
        {
            server.PollEvents();
            Thread.Sleep(2);
        }
        server.Stop();
        return 0;
    }

    public static int Client(int port)
    {
        var listener = new EventBasedNetListener();
        var client = Create(listener);
        var script = new Script();
        NetPeer? server = null;
        bool connected = false, done = false;
        listener.PeerConnectedEvent += peer => { server = peer; connected = true; };
        listener.NetworkReceiveEvent += (peer, reader, channel, delivery) =>
        {
            script.Received(channel, delivery, reader.GetRemainingBytes());
            reader.Recycle();
        };
        listener.PeerDisconnectedEvent += (peer, info) => { Out($"disconnected {info.Reason}"); done = true; };
        client.Start();
        // Raw bytes: Connect(..., string key) would prefix the string with its length.
        var request = new LiteNetLib.Utils.NetDataWriter();
        var accept = System.Text.Encoding.ASCII.GetBytes("accept");
        request.Put(accept, 0, accept.Length);
        client.Connect("127.0.0.1", port, request);

        var deadline = DateTime.UtcNow.AddSeconds(60);
        bool sent = false;
        while (!done && DateTime.UtcNow < deadline)
        {
            client.PollEvents();
            if (connected && !sent)
            {
                script.Send(server!);
                sent = true;
            }
            if (sent && script.Complete())
            {
                Out($"result {script.Verdict()}");
                server!.Disconnect(System.Text.Encoding.ASCII.GetBytes("bye"));
                Thread.Sleep(500);
                client.PollEvents();
                client.Stop();
                return 0;
            }
            Thread.Sleep(2);
        }
        Out($"result fail timeout connected={connected} {script.Verdict()}");
        client.Stop();
        return 1;
    }
}

/// The traffic both sides exchange: indexed messages on every delivery method, plus fragments.
class Script
{
    public const int Count = 200;
    public static readonly (byte Channel, DeliveryMethod Delivery)[] Lanes =
    {
        (0, DeliveryMethod.ReliableOrdered),
        (4, DeliveryMethod.ReliableUnordered),
        (2, DeliveryMethod.Sequenced),
        (3, DeliveryMethod.ReliableSequenced),
        (1, DeliveryMethod.Unreliable),
    };
    const byte FragmentChannel = 5;
    const int FragmentEvery = 25;

    readonly Dictionary<(byte, DeliveryMethod), List<byte[]>> _received = new();

    public static byte[] Message(int i, int len)
    {
        var m = new byte[4 + len];
        BitConverter.GetBytes(i).CopyTo(m, 0);
        for (int k = 0; k < len; k++) m[4 + k] = (byte)(k ^ i);
        return m;
    }

    static int Small(int i) => i % 50;
    static int Large(int i) => 6000 + i * 40;

    public void Send(NetPeer peer)
    {
        for (int i = 0; i < Count; i++)
        {
            foreach (var (channel, delivery) in Lanes)
                Send(peer, Message(i, Small(i)), channel, delivery);
            if (i % FragmentEvery == 0)
                Send(peer, Message(i, Large(i)), FragmentChannel, DeliveryMethod.ReliableOrdered);
        }
    }

    // The array overload; the span ones need the game's mscorlib types.
    static void Send(NetPeer peer, byte[] data, byte channel, DeliveryMethod delivery) =>
        peer.Send(data, 0, data.Length, channel, delivery);

    public void Received(byte channel, DeliveryMethod delivery, byte[] data)
    {
        lock (_received)
        {
            if (!_received.TryGetValue((channel, delivery), out var list)) _received[(channel, delivery)] = list = new();
            list.Add(data);
        }
    }

    List<byte[]> Got(byte channel, DeliveryMethod d) => _received.TryGetValue((channel, d), out var l) ? l : new();

    public bool Complete() =>
        Got(0, DeliveryMethod.ReliableOrdered).Count == Count
        && Got(4, DeliveryMethod.ReliableUnordered).Count == Count
        && Got(FragmentChannel, DeliveryMethod.ReliableOrdered).Count == Count / FragmentEvery;

    public string Verdict()
    {
        var problems = new List<string>();
        var ordered = Got(0, DeliveryMethod.ReliableOrdered);
        if (ordered.Count != Count || ordered.Where((m, i) => !m.SequenceEqual(Message(i, Small(i)))).Any())
            problems.Add($"reliable-ordered({ordered.Count})");
        var unordered = Got(4, DeliveryMethod.ReliableUnordered).Select(m => BitConverter.ToInt32(m, 0)).ToHashSet();
        if (unordered.Count != Count) problems.Add($"reliable-unordered({unordered.Count})");
        var fragments = Got(FragmentChannel, DeliveryMethod.ReliableOrdered);
        var expected = Enumerable.Range(0, Count).Where(i => i % FragmentEvery == 0).Select(i => Message(i, Large(i))).ToList();
        if (fragments.Count != expected.Count || fragments.Where((m, k) => !m.SequenceEqual(expected[k])).Any())
            problems.Add($"fragments({fragments.Count})");
        foreach (var d in new[] { DeliveryMethod.Sequenced, DeliveryMethod.ReliableSequenced })
        {
            var ch = d == DeliveryMethod.Sequenced ? (byte)2 : (byte)3;
            var ids = Got(ch, d).Select(m => BitConverter.ToInt32(m, 0)).ToList();
            if (ids.Zip(ids.Skip(1)).Any(p => p.First >= p.Second)) problems.Add($"{d}-order");
        }
        // Unreliable packets carry no channel: they always arrive on channel 0.
        if (Got(0, DeliveryMethod.Unreliable).Count == 0) problems.Add("unreliable(0)");
        return problems.Count == 0 ? "ok" : "fail " + string.Join(" ", problems);
    }
}
