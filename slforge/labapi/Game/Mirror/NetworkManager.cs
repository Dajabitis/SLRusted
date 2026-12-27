using UnityEngine;

namespace Mirror;

/// <summary>There so that plugins can hang components of their own on it, as they do in the game.</summary>
public class NetworkManager : MonoBehaviour
{
    private static NetworkManager? _singleton;
    public static NetworkManager singleton
    {
        get
        {
            if (_singleton)
                return _singleton!;
            _singleton = new NetworkManager { name = nameof(NetworkManager) };
            // Gives it its object.
            _ = _singleton.gameObject;
            return _singleton;
        }
    }
}
