using System.Buffers.Binary;
using System.Text;
using UnityEngine;

namespace Mirror;

public class NetworkBehaviour : MonoBehaviour
{
    public uint netId { get; protected internal set; }

    /// <summary>The place among the behaviours of its object, which only the server knows: always the first here.</summary>
    public byte ComponentIndex => 0;

    /// <summary>Shows it to the players, for what plugins can make.</summary>
    internal virtual void ServerSpawn() => throw new NotSupportedException($"Plugins cannot spawn a {GetType().Name} yet");
}

public static class NetworkTime
{
    /// <summary>The clock of the plugins, not the one that players see.</summary>
    public static double time => Time.timeAsDouble;
}

public interface NetworkMessage;

/// <summary>What a player has answered to a setting. Other messages the server has read already.</summary>
public class NetworkReader
{
    private readonly byte[] _bytes;
    private int _position;
    internal NetworkReader() : this([]) { }
    internal NetworkReader(byte[] bytes) => _bytes = bytes;
    public int Remaining => _bytes.Length - _position;
    public byte ReadByte() => Take(1)[0];

    internal ReadOnlySpan<byte> Take(int count)
    {
        if (count > Remaining)
            throw new EndOfStreamException($"The message has {Remaining} bytes left, not {count}");
        _position += count;
        return _bytes.AsSpan(_position - count, count);
    }
}

public static class NetworkReaderExtensions
{
    public static byte ReadByte(this NetworkReader reader) => reader.ReadByte();
    public static bool ReadBool(this NetworkReader reader) => reader.ReadByte() != 0;
    public static ushort ReadUShort(this NetworkReader reader) => BinaryPrimitives.ReadUInt16LittleEndian(reader.Take(2));
    public static int ReadInt(this NetworkReader reader) => BinaryPrimitives.ReadInt32LittleEndian(reader.Take(4));
    public static float ReadFloat(this NetworkReader reader) => BinaryPrimitives.ReadSingleLittleEndian(reader.Take(4));
    public static string? ReadString(this NetworkReader reader) =>
        reader.ReadUShort() is var length and > 0 ? Encoding.UTF8.GetString(reader.Take(length - 1)) : null;
}

public static class Extensions
{
    /// <summary>The same on every computer, unlike <c>GetHashCode</c>.</summary>
    public static int GetStableHashCode(this string text) => text.Aggregate(23, (hash, letter) => unchecked(hash * 31 + letter));
}

/// <summary>Plugins only write; the server makes its own messages.</summary>
public class NetworkWriter
{
    private readonly List<byte> _bytes = [];
    internal NetworkWriter() { }
    internal IReadOnlyList<byte> Written => _bytes;
    public void WriteByte(byte value) => _bytes.Add(value);
}

public static class NetworkWriterExtensions
{
    public static void WriteByte(this NetworkWriter writer, byte value) => writer.WriteByte(value);
    public static void WriteBool(this NetworkWriter writer, bool value) => writer.WriteByte(value ? (byte)1 : (byte)0);
    public static void WriteUShort(this NetworkWriter writer, ushort value)
    {
        writer.WriteByte((byte)value);
        writer.WriteByte((byte)(value >> 8));
    }
    public static void WriteInt(this NetworkWriter writer, int value)
    {
        writer.WriteUShort(unchecked((ushort)value));
        writer.WriteUShort(unchecked((ushort)(value >> 16)));
    }
    public static void WriteFloat(this NetworkWriter writer, float value) => writer.WriteInt(BitConverter.SingleToInt32Bits(value));

    /// <summary>The length comes first, one more than it is, so that 0 is for null.</summary>
    public static void WriteString(this NetworkWriter writer, string? value)
    {
        if (value is null)
        {
            writer.WriteUShort(0);
            return;
        }
        byte[] text = Encoding.UTF8.GetBytes(value);
        if (text.Length >= ushort.MaxValue)
            throw new IndexOutOfRangeException($"A text of {text.Length} bytes is too long to be sent");
        writer.WriteUShort((ushort)(text.Length + 1));
        foreach (byte part in text)
            writer.WriteByte(part);
    }
}

public enum TransportError : byte
{
    DnsResolve, Refused, Timeout, Congestion, InvalidReceive, InvalidSend, ConnectionClosed, Unexpected,
}

public static class NetworkServer
{
    public static bool active => true;

    /// <summary>Everybody who is connected, also those who are not let in yet.</summary>
    public static readonly Dictionary<int, NetworkConnectionToClient> connections = [];

    /// <summary>There is one object for a connection. The host and dummies have none.</summary>
    internal static NetworkConnectionToClient Of(int connectionId)
    {
        if (connectionId <= 0)
            return new(connectionId);
        if (!connections.TryGetValue(connectionId, out NetworkConnectionToClient? known))
            connections.Add(connectionId, known = new(connectionId));
        return known;
    }

    /// <summary>What sends the messages that plugins may send.</summary>
    internal static Action<NetworkMessage>? Sending;

    /// <summary>Only for the few messages that the server knows from plugins.</summary>
    public static void SendToAll<T>(T message, int channelId = 0, bool sendToReadyOnly = false) where T : struct, NetworkMessage =>
        Sending?.Invoke(message);

    public static void Spawn(GameObject obj, NetworkConnection? ownerConnection = null) =>
        (obj.GetComponent<NetworkBehaviour>() ?? throw new NotSupportedException($"{obj.name} is nothing that the server could show")).ServerSpawn();

    /// <summary>For ragdolls, pickups and what plugins have spawned.</summary>
    public static void Destroy(GameObject? obj)
    {
        if (!obj)
            return;
        obj!.transform.Real?.Destroy();
        UnityEngine.Object.Destroy(obj);
    }

    /// <summary>The server deals with these itself.</summary>
    [NotYet]
    public static Action<NetworkConnectionToClient, TransportError, string>? OnErrorEvent;
}

public static class NetworkClient
{
    /// <summary>Those that a plugin can copy and spawn. The keys are not those of the game.</summary>
    public static readonly Dictionary<uint, GameObject> prefabs = [];
}

public abstract class NetworkConnection(int connectionId)
{
    internal static Action<NetworkConnection>? Closing;

    public readonly int connectionId = connectionId;

    /// <summary>Whether they have loaded the map. Up to date a few times a second.</summary>
    public bool isReady;

    public void Disconnect() => Closing?.Invoke(this);

    /// <summary>When something has come from the player last, on the clock of <c>Time.time</c>. Up to date a few times a second.</summary>
    public float lastMessageTime = Time.time;
}

public class NetworkConnectionToClient(int connectionId) : NetworkConnection(connectionId)
{
    /// <summary>Seconds to the player and back. Up to date a few times a second.</summary>
    public double rtt { get; internal set; }

    /// <summary>Personal data: keep it out of logs.</summary>
    public string address { get; internal set; } = string.Empty;
}
