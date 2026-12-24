using UnityEngine;

namespace Mirror;

public class NetworkBehaviour : MonoBehaviour
{
    public uint netId { get; protected internal set; }
}

/// <summary>Plugins only write; the server makes its own messages.</summary>
public class NetworkWriter
{
    private readonly List<byte> _bytes = [];
    internal NetworkWriter() { }
    internal IReadOnlyList<byte> Written => _bytes;
    public void WriteByte(byte value) => _bytes.Add(value);
}

public abstract class NetworkConnection(int connectionId)
{
    public readonly int connectionId = connectionId;
}

public class NetworkConnectionToClient(int connectionId) : NetworkConnection(connectionId);
