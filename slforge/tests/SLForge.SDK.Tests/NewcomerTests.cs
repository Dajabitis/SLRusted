using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    static readonly Queue<int> Connecting = new();
    static readonly Dictionary<int, int> Connections = [];
    static readonly List<string> Told = [];
    static bool isHolding;

    static void NewcomerTests()
    {
        List<string> failed = [];
        PluginEventSubscriptions first = new(action => action(), (name, _) => failed.Add(name));
        PluginEventSubscriptions second = new(action => action(), (name, _) => failed.Add(name));
        List<PlayerAuthenticatingEvent> seen = [];
        IDisposable? hold = null;
        bool hasLeft = false;

        Check(!NewcomerHub.NeedsTurn && Server.MaxPlayers == 20, "nobody listens to newcomers");
        Check(Server.PlayerCount == 7, "players are counted by the server, without the host");
        first.Player.Authenticating(args =>
        {
            seen.Add(args);
            if (args.ConnectionId < 10) hold = args.Hold();
        });
        second.Player.Authenticating(args =>
        {
            args.Hold();
            args.Reject("broken");
            throw new InvalidOperationException();
        });
        Connect(1);
        Check(isHolding && seen is [{ ConnectionId: 1, UserId: "1@steam", IpAddress: "127.0.0.1", IsRejected: false }], "newcomer seen");
        Check(Told.Count == 0 && failed is ["Authenticating"], "a handler that fails has no say");

        seen[0].ShowMessage("Wait");
        seen[0].ShowMessage("Wait ł");
        NewcomerHub.Turn();
        NewcomerHub.Turn();
        Expect("1 shows Wait ł", "the last text, once");
        seen[0].ClearMessage();
        NewcomerHub.Turn();
        Expect("1 clears", "text taken away");
        hold!.Dispose();
        hold.Dispose();
        NewcomerHub.Turn();
        Expect("1 enters", "let in");

        Connect(11);
        Expect("11 enters", "let in at once without a hold");

        Connect(2);
        seen[^1].Reject("no");
        seen[^1].Reject("later");
        Check(seen[^1] is { IsRejected: true, RejectionReason: "no" }, "the first reason stays");
        NewcomerHub.Turn();
        Expect("2 refused no", "turned away while on hold");

        Connect(3);
        seen[^1].Left.Register(() => hasLeft = true);
        // Someone else has the number before anyone looked.
        Connect(3);
        Check(hasLeft && !seen[^1].Left.IsCancellationRequested && Told.Count == 0, "a number used again is someone else");
        Connections.Remove(3);
        NewcomerHub.Turn();
        Check(seen[^1].Left.IsCancellationRequested && Told.Count == 0, "left while waiting");

        Connect(4);
        first.Clear();
        seen[^1].Hold();
        NewcomerHub.Turn();
        Expect("4 enters", "a plugin that is gone keeps nobody waiting");
        Check(NewcomerHub.NeedsTurn && isHolding, "the other plugin still listens");
        second.Clear();
        NewcomerHub.Turn();
        Check(!NewcomerHub.NeedsTurn && !isHolding, "nobody listens any more");

        static void Connect(int id)
        {
            Connections[id] = (int)ConnectionState.Waiting;
            Connecting.Enqueue(id);
            NewcomerHub.Turn();
        }
        static void Expect(string told, string what)
        {
            Check(Told.Count == 1 && Told[0] == told, $"{what}: {string.Join(", ", Told)}");
            Told.Clear();
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GNewcomersListen(IntPtr c, int listen)
    {
        isHolding = listen != 0;
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GNewcomerNext(IntPtr c, int* values, byte* names, int cap)
    {
        values[0] = values[1] = values[2] = 0;
        if (!Connecting.TryDequeue(out int id)) return 0;
        string user = $"{id}@steam", address = "127.0.0.1";
        Encoding.UTF8.GetBytes(user + address).CopyTo(new Span<byte>(names, cap));
        (values[0], values[1], values[2]) = (id, user.Length, address.Length);
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GNewcomerAnswer(IntPtr c, int id, byte* reason, int len)
    {
        Told.Add(reason == null ? $"{id} enters" : $"{id} refused {Encoding.UTF8.GetString(reason, len)}");
        Connections[id] = (int)(reason == null ? ConnectionState.Loading : ConnectionState.Gone);
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GNewcomerPopup(IntPtr c, int id, byte* p, int len)
    {
        Told.Add(p == null ? $"{id} clears" : $"{id} shows {Encoding.UTF8.GetString(p, len)}");
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GConnectionState(IntPtr c, int id, int* state)
    {
        *state = Connections.GetValueOrDefault(id);
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GServerPlayers(IntPtr c, int* players)
    {
        *players = 7;
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GServerSlots(IntPtr c, int* slots)
    {
        *slots = 20;
        return 0;
    }
}
