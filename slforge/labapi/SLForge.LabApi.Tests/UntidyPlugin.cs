using HarmonyLib;
using Interactables.Interobjects.DoorUtils;
using LabApi.Features.Permissions;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Plugins;
using MEC;
using UserSettings.ServerSpecific;

namespace SLForge.LabApi.Tests;

public sealed class UntidyConfig
{
    public int Number { get; set; } = 1;
}

/// <summary>Uses what can hold a plugin in memory, and leaves all of it behind.</summary>
public sealed class UntidyPlugin : Plugin<UntidyConfig>
{
    public override string Name => "Untidy";
    public override string Description => "Leaves everything behind";
    public override string Author => "SLRusted";
    public override Version RequiredApiVersion => new(2, 0, 0);

    public override void Enable()
    {
        new Harmony("untidy").PatchAll();
        Timing.RunCoroutine(Forever());
        DoorEvents.OnDoorAction += (_, _, _) => { };
        ServerSpecificSettingsSync.ServerOnStatusReceived += (_, _) => { };
        Mirror.NetworkServer.OnErrorEvent += (_, _, _) => { };
        PermissionsManager.RegisterProvider<Everything>();
        Console.WriteLine("Untidy is enabled");
    }

    public override void Disable() { }

    private static IEnumerator<float> Forever()
    {
        Timing.CallDelayed(0, Once);
        while (true)
            yield return Timing.WaitForSeconds(1);
    }

    private static void Once() { }
}

[HarmonyPatch(typeof(DoorEvents), nameof(DoorEvents.TriggerAction))]
internal static class DoorPatch
{
    private static void Prefix() { }
}

/// <summary>A second patch of the same method makes Harmony look up the first one again.</summary>
[HarmonyPatch(typeof(DoorEvents), nameof(DoorEvents.TriggerAction))]
internal static class SecondDoorPatch
{
    private static void Postfix() { }
}

public sealed class Everything : IPermissionsProvider
{
    public string[] GetPermissions(Player player) => [];
    public bool HasPermissions(Player player, params string[] permissions) => true;
    public bool HasAnyPermission(Player player, params string[] permissions) => true;
    public void AddPermissions(Player player, params string[] permissions) { }
    public void RemovePermissions(Player player, params string[] permissions) { }
}
