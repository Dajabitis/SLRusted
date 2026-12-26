using UnityEngine;

namespace Mirror;

public class NetworkBehaviour : MonoBehaviour
{
    public uint netId { get; protected internal set; }
}

public interface NetworkMessage;

/// <summary>The server has read the message already, so there is nothing left in it.</summary>
public class NetworkReader
{
    internal NetworkReader() { }
    public int Remaining => 0;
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
}

public enum TransportError : byte
{
    DnsResolve, Refused, Timeout, Congestion, InvalidReceive, InvalidSend, ConnectionClosed, Unexpected,
}

public static class NetworkServer
{
    public static bool active => true;

    /// <summary>The server deals with these itself.</summary>
    [NotYet]
    public static Action<NetworkConnectionToClient, TransportError, string>? OnErrorEvent;
}

public abstract class NetworkConnection(int connectionId)
{
    public readonly int connectionId = connectionId;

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
