extern alias sdk;
using Mirror;
using SdkHitmarkerType = sdk::SLForge.SDK.Features.Players.HitmarkerType;

public enum HitmarkerType { None, Regular, Blocked }

/// <summary>The mark in the middle of the screen when a player hits something.</summary>
public class Hitmarker : UnityEngine.MonoBehaviour
{
    internal Hitmarker() { }

    public static void SendHitmarkerDirectly(ReferenceHub? hub, float size, bool playAudio = true, HitmarkerType hitmarkerType = HitmarkerType.Regular)
    {
        if (hub is not null && float.IsFinite(size) && Enum.IsDefined(hitmarkerType))
            ServerTurn.Do(() => hub.Player.TryShowHitmarker(size, (SdkHitmarkerType)hitmarkerType, playAudio));
    }

    public static void SendHitmarkerDirectly(NetworkConnection? conn, float size)
    {
        if (ReferenceHub.TryGetHub(conn, out ReferenceHub? hub))
            SendHitmarkerDirectly(hub, size);
    }
}
