extern alias sdk;
using System.Runtime.CompilerServices;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items.Pickups;
using Mirror;
using UnityEngine;
using SdkKind = sdk::SLForge.SDK.World.LockerKind;
using SdkLocker = sdk::SLForge.SDK.World.LockerSnapshot;
using SdkLockers = sdk::SLForge.SDK.World.Lockers;

namespace MapGeneration.Distributors;

public class SpawnableStructure : NetworkBehaviour { private protected SpawnableStructure() { } }

public static class ItemDistributor
{
    public static void SpawnPickup(ItemPickupBase ipb) => NetworkServer.Spawn(ipb.gameObject);
}

public abstract class BaseLocker : SpawnableStructure
{
    private protected BaseLocker() { }
    public LockerChamber[] Chambers = [];
#pragma warning disable CS0414 // Plugins read it by its name.
    protected AudioClip? _grantedBeep = new();
#pragma warning restore CS0414

    /// <summary>Nothing to do: <see cref="LockerChamber.SetDoor"/> has told the players.</summary>
    public void RefreshOpenedSyncvar() { }
}

/// <summary>There is one object for each locker. Its chambers are brought up to date when it is looked up and when they are asked whether they can be used.</summary>
public class Locker : BaseLocker
{
    private static readonly Dictionary<uint, Locker> Known = [];

    internal Locker() { }

    internal static void ForgetAll() => Known.Clear();

    /// <summary>One that the server does not tell about has no chambers.</summary>
    internal static Locker Of(uint netId, bool isPedestal = false)
    {
        if (Known.TryGetValue(netId, out Locker? known) && !known.Destroyed)
        {
            known.TryRead(out _);
            return known;
        }
        SdkLocker state = default;
        bool isRead = ServerTurn.IsOpen && SdkLockers.TryRead(netId, out state);
        Locker locker = (isRead ? state.Kind : isPedestal ? SdkKind.Pedestal : SdkKind.Other) switch
        {
            SdkKind.Pedestal => new PedestalScpLocker(),
            SdkKind.ExperimentalWeapon => new ExperimentalWeaponLocker(),
            _ => new Locker(),
        };
        locker.netId = netId;
        if (!isRead)
            return locker;
        locker.IsRifleRack = state.Kind == SdkKind.RifleRack;
        locker.Chambers = [.. state.Chambers.Select((_, index) => new LockerChamber(locker, (byte)index))];
        locker.Take(state);
        return Known[netId] = locker;
    }

    /// <summary>The game has no class for these; LabAPI has.</summary>
    internal bool IsRifleRack { get; private set; }

    internal bool TryRead(out SdkLocker state)
    {
        state = default;
        if (!ServerTurn.IsOpen || !SdkLockers.TryRead(netId, out state) || state.Chambers.Count != Chambers.Length)
            return false;
        Take(state);
        return true;
    }

    /// <summary>LabAPI's pickups of a chamber.</summary>
    internal static Func<uint, IEnumerable<ItemPickupBase>> PickupsOf = _ => [];
    /// <summary>A loaded plugin reads what is in the chambers, which are fields and so have to be kept up to date.</summary>
    internal static bool IsContentRead { get; set; }

    private void Take(SdkLocker state)
    {
        foreach (var (chamber, now) in Chambers.Zip(state.Chambers))
            (chamber.RequiredPermissions, chamber.IsOpen) = ((DoorPermissionFlags)now.Permissions, now.IsOpen);
        if (!IsContentRead || LockerState.All.Now.Find(one => one.Id == netId) is not { } known)
            return;
        foreach (var (index, chamber) in Chambers.Index())
        {
            chamber.WasEverOpened = known.Opened.ElementAtOrDefault(index);
            chamber.Content = [.. (known.Contents.ElementAtOrDefault(index) ?? []).SelectMany(PickupsOf)];
        }
    }

    public void RpcPlayDenied(byte chamberId, DoorPermissionFlags perms) =>
        ServerTurn.Do(() => SdkLockers.TryPlayDenied(netId, chamberId, (ushort)perms));

    [ServerCalls, MethodImpl(ServerCall.Kept)]
    public virtual void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();
}

public class PedestalScpLocker : Locker { internal PedestalScpLocker() { } }
public class ExperimentalWeaponLocker : Locker { internal ExperimentalWeaponLocker() { } }

public class LockerChamber : MonoBehaviour, IDoorPermissionRequester
{
    private readonly Locker? _locker;
    private readonly byte _index;
    private readonly bool _requiresAll = true;

    internal LockerChamber(Locker locker, byte index) => (_locker, _index) = (locker, index);

    /// <summary>One of a locker that is not known.</summary>
    internal LockerChamber(DoorPermissionsPolicy policy, bool isOpen) =>
        (RequiredPermissions, _requiresAll, IsOpen) = (policy.RequiredPermissions, policy.RequireAll, isOpen);

    public bool IsOpen;
    public bool WasEverOpened;
    /// <summary>What lies in it. Changing the list changes nothing.</summary>
    public List<ItemPickupBase> Content = [];

    /// <summary>The server keeps these to itself: it spawns what is left when the chamber opens.</summary>
    [NotYet]
    public List<ItemPickupBase> ToBeSpawned = [];
    [NotYet]
    public bool SpawnOnFirstChamberOpening;
    [NotYet]
    public Transform? Spawnpoint;

    public DoorPermissionFlags RequiredPermissions;
    public DoorPermissionsPolicy PermissionsPolicy => new(RequiredPermissions, _requiresAll);
    public string RequesterLogSignature => "LockerChamber";

    /// <summary>Not while it still opens or closes.</summary>
    public bool CanInteract => _locker is not null && _locker.TryRead(out SdkLocker now) && now.Chambers[_index].CanInteract;

    /// <param name="beepClip">The players hear the one of the locker.</param>
    public void SetDoor(bool doorStatus, AudioClip? beepClip)
    {
        if (_locker is null)
            return;
        IsOpen = doorStatus;
        ServerTurn.Do(() => SdkLockers.TrySetOpen(_locker.netId, _index, doorStatus));
    }

    internal void PlayDenied(DoorPermissionFlags flags) => _locker?.RpcPlayDenied(_index, flags);
}
