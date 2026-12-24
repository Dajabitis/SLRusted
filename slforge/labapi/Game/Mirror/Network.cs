using UnityEngine;

namespace Mirror;

public class NetworkBehaviour : MonoBehaviour
{
    public uint netId { get; protected internal set; }
}

public abstract class NetworkConnection(int connectionId)
{
    public readonly int connectionId = connectionId;
}

public class NetworkConnectionToClient(int connectionId) : NetworkConnection(connectionId);
