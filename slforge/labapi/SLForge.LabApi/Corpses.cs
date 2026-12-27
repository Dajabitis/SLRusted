extern alias sdk;
using Hazards;
using InventorySystem.Items.Autosync;
using LabApi.Events.Handlers;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using Mirror;
using PlayerRoles.PlayableScps.Scp106;
using sdk::SLForge.SDK.World;
using Ragdoll = LabApi.Features.Wrappers.Ragdoll;

namespace SLForge.LabApi;

/// <summary>Tells plugins about new ragdolls, and lets them change how items fall out of the Pocket Dimension.</summary>
internal sealed class Corpses
{
    /// <summary>Those that plugins have heard of. Null while nobody listens.</summary>
    private HashSet<uint>? _told;

    public void Start()
    {
        _told = null;
        NetworkClient.prefabs[1] = SinkholeEnvironmentalHazard.MakePrefab();
        ModularAutosyncItem.ReadTemplates();
        NetworkServer.Sending = message =>
        {
            if (message is not Scp106PocketItemManager.WarningMessage warning)
                throw new NotSupportedException($"Plugins cannot send a {message.GetType().Name} yet");
            UnityEngine.Vector3 at = warning.Position.Position;
            ServerTurn.Do(() => PocketItems.Warn(new(at.x, at.y, at.z)));
        };
    }

    public static void Stop()
    {
        NetworkClient.prefabs.Clear();
        SinkholeEnvironmentalHazard.ForgetMade();
        ModularAutosyncItem.ForgetTemplates();
        NetworkServer.Sending = null;
        Scp106PocketItemManager.TrackedItems.Clear();
        Ragdoll.ForgetAll();
    }

    public void Update()
    {
        if (PlayerEvents.SpawnedRagdoll.IsUsed)
            TellOfNew();
        else
            _told = null;
        // Taking one means to carry it out, so only while something is patched.
        if (HarmonyPatches.IsPatched("Scp106PocketItemManager.Update"))
            while (PocketItems.TryTake(out PocketItem item))
                Move(item);
    }

    private void TellOfNew()
    {
        HashSet<uint> now = Ragdoll.ReadAll();
        HashSet<uint> before = _told ?? now;
        _told = now;
        foreach (uint netId in now.Where(id => !before.Contains(id) && !Ragdoll.MadeByPlugins.Contains(id)).Order().ToArray())
        {
            if (Ragdoll.Find(netId) is not { } ragdoll || Player.Get(ragdoll.Base.Info.OwnerHub) is not { } player)
                continue;
            player.AsTheyWere = (ragdoll.Role, ragdoll.Position, ragdoll.Room);
            try { PlayerEvents.SpawnedRagdoll.Invoke(new(player, ragdoll)); }
            finally { player.AsTheyWere = null; }
        }
    }

    private static void Move(PocketItem item)
    {
        if (Pickup.List.FirstOrDefault(pickup => pickup.Base.netId == item.PickupNetId) is not { } pickup)
            return;
        try { Scp106PocketItemManager.Turn(pickup.Base, item.IsReturn, new(item.Position.X, item.Position.Y, item.Position.Z)); }
        catch (Exception e)
        {
            Logger.Write("LabAPI", "ERROR", $"A plugin failed when an item fell out of the Pocket Dimension: {e}");
            if (item.IsReturn)
                PocketItems.TryReturn(item.PickupNetId, item.Position);
        }
    }
}
