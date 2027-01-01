extern alias sdk;
using SdkWarhead = sdk::SLForge.SDK.World.Warhead;
using SdkState = sdk::SLForge.SDK.World.WarheadSnapshot;

namespace LabApi.Features.Wrappers;

/// <summary>What was known last while the server cannot be asked.</summary>
public static class Warhead
{
    private static SdkState _known;
    private static bool _isAuthorized;

    private static SdkState Now => ServerTurn.IsOpen && SdkWarhead.TryRead(out SdkState now) ? _known = now : _known;

    public static AlphaWarheadController? BaseController => AlphaWarheadController.Singleton;
    public static AlphaWarheadNukesitePanel? BaseNukesitePanel => AlphaWarheadNukesitePanel.One;

    /// <summary>The lever in the silo.</summary>
    public static bool LeverStatus { get => Now.IsEnabled; set => ServerTurn.Do(() => SdkWarhead.TrySetEnabled(value)); }
    public static bool IsLocked { get => Now.IsLocked; set => ServerTurn.Do(() => SdkWarhead.TrySetLocked(value)); }
    public static bool IsDetonated => Now.IsDetonated;
    public static bool IsDetonationInProgress => Now.IsInProgress;

    /// <summary>Whether a card has opened the cover of the button on the surface.</summary>
    public static bool IsAuthorized =>
        ServerTurn.IsOpen && SdkWarhead.TryReadPanel(out _, out bool isUnlocked) ? _isAuthorized = isUnlocked : _isAuthorized;

    /// <summary>Seconds until it goes off. Setting it changes a countdown that runs.</summary>
    public static float DetonationTime { get => (float)Now.SecondsRemaining; set => ServerTurn.Do(() => SdkWarhead.TryForceTime(value)); }
    public static double CooldownTime => ServerTurn.IsOpen && SdkWarhead.TryReadPanel(out float cooldown, out _) ? cooldown : 0;
    public static bool Exists => ServerTurn.IsOpen && SdkWarhead.TryRead(out _);

    /// <summary>At once.</summary>
    public static void Detonate() => ServerTurn.Do(() =>
    {
        if (!Now.IsInProgress)
            SdkWarhead.TryStart();
        SdkWarhead.TryForceTime(0.1f);
    });

    /// <summary>The server announces it as always and names no player.</summary>
    public static void Start(bool isAutomatic = false, bool suppressSubtitles = false, Player? activator = null) =>
        ServerTurn.Do(() => SdkWarhead.TryStart());

    /// <summary>The server names no player.</summary>
    public static void Stop(Player? activator = null) => ServerTurn.Do(() => SdkWarhead.TryCancel());
}
