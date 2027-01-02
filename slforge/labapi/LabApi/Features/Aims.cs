extern alias sdk;
using Interactables;
using Interactables.Interobjects;
using Interactables.Interobjects.DoorButtons;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items.Pickups;
using UnityEngine;
using AimHit = sdk::SLForge.SDK.World.AimHit;
using AimTarget = sdk::SLForge.SDK.World.AimTarget;
using BaseLocker = MapGeneration.Distributors.Locker;

namespace LabApi.Features.Wrappers;

/// <summary>
/// The objects of what rays meet, with the components above them that plugins look for. Each has only the object that was
/// met and what it belongs to, not everything in between.
/// </summary>
internal static class Aims
{
    private static readonly Dictionary<(AimTarget, uint, int, string), GameObject> Known = [];
    private static readonly Dictionary<uint, TimedGrenadeProjectile> Flying = [];
    /// <summary>Changes with every map.</summary>
    private static int _map;

    public static void Follow()
    {
        Physics.ObjectOf = Of;
        Physics.TouchesCapsule = (start, end, radius, layers, triggers) => ServerTurn.IsOpen && GameWorld.Ask<bool>(new
        {
            Op = "check_capsule", Start = GameWorld.Numbers(start), End = GameWorld.Numbers(end), Radius = radius,
            Layers = unchecked((uint)layers), Triggers = triggers,
        });
        LayerMask.Find = name => ServerTurn.IsOpen ? GameWorld.Ask<int?>(new { Op = "layer", Name = name }) : null;
        BaseLocker.PickupsOf = netId => Pickup.At(netId) is { } pickup ? [pickup.Base] : [];
        UnityEngine.Object.OfServer = OfServer;
    }

    /// <summary>The objects of a type. Nobody is asked for those of another.</summary>
    private static IEnumerable<Component> OfServer(Type type)
    {
        return [
            .. All(() => Player.List.Select(player => player.ReferenceHub)),
            .. All(() => Room.List.Select(room => room.Base)),
            .. All(() => Door.List.Select(door => door.Base)),
            .. All(() => Pickup.List.Select(pickup => pickup.Base)),
            .. All(() => Generator.List.Select(generator => generator.Base)),
            .. All(() => Locker.List.Select(locker => locker.Base)),
        ];

        IEnumerable<Component> All<T>(Func<IEnumerable<T>> list) where T : Component =>
            type.IsAssignableFrom(typeof(T)) || typeof(T).IsAssignableFrom(type) ? list() : [];
    }

    /// <summary>With every new map: its objects have the numbers of others.</summary>
    public static void ForgetAll()
    {
        _map++;
        foreach (GameObject known in Known.Values.Concat(Flying.Values.Select(projectile => projectile.GameObject)).ToArray())
            UnityEngine.Object.DestroyImmediate(known);
        Known.Clear();
        Flying.Clear();
        Locker.ForgetAll();
        DoorVariant.ForgetAll();
        ElevatorChamber.ForgetAll();
    }

    private static GameObject Of(AimHit hit)
    {
        switch (hit.Target)
        {
            case AimTarget.Pickup when Pickup.At(hit.NetId) is { } pickup:
                return Thrown(pickup, hit);
            case AimTarget.Projectile:
                if (!Flying.TryGetValue(hit.NetId, out TimedGrenadeProjectile? projectile) || projectile.Base.Destroyed)
                    Flying[hit.NetId] = projectile = TimedGrenadeProjectile.Of((InventorySystem.Items.ItemType)hit.Part, 0, PointOf(hit), hit.NetId);
                return Thrown(projectile, hit);
        }
        var key = (hit.Target, hit.NetId, hit.Part, hit.Name);
        if (hit.Target != AimTarget.Map && Known.TryGetValue(key, out GameObject? known) && !known.Destroyed)
        {
            Refresh(hit);
            return known;
        }
        GameObject met = new(hit.Name) { layer = hit.Layer };
        met.transform.position = PointOf(hit);
        if (Above(hit, met) is { } above)
        {
            met.transform.SetParent(above.transform);
            Known[key] = met;
        }
        return met;
    }

    private static Vector3 PointOf(AimHit hit) => new(hit.Point.X, hit.Point.Y, hit.Point.Z);

    private static GameObject Thrown(Pickup pickup, AimHit hit)
    {
        GameObject whole = pickup.GameObject;
        (whole.name, whole.layer) = ($"{hit.Name}(Clone)", hit.Layer);
        // Plugins may set the owner in a field.
        if (whole.GetComponent<ItemPickupBase>() is { } thrown)
            ServerTurn.Later(thrown.TellOwner);
        return whole;
    }

    /// <summary>Brings the fields up to date that plugins read without asking.</summary>
    private static void Refresh(AimHit hit)
    {
        switch (hit.Target)
        {
            case AimTarget.Door or AimTarget.DoorButton: DoorVariant.Of(hit.NetId); break;
            case AimTarget.ElevatorPanel: ElevatorChamber.Of((ElevatorGroup)hit.Part); break;
            case AimTarget.Locker: BaseLocker.Of(hit.NetId); break;
        }
    }

    /// <summary>What the object belongs to. Gives the object the components of its own.</summary>
    private static GameObject? Above(AimHit hit, GameObject met)
    {
        switch (hit.Target)
        {
            case AimTarget.Door or AimTarget.DoorButton:
                Door door = new(DoorVariant.Of(hit.NetId));
                if (hit.Target == AimTarget.DoorButton)
                    met.Attach(new HitDoorButton(door.Base));
                return door.GameObject;
            case AimTarget.ElevatorPanel:
                met.Attach(new ElevatorPanel(ElevatorChamber.Of((ElevatorGroup)hit.Part)));
                return new GameObject("Elevator");
            case AimTarget.Locker:
                BaseLocker locker = Locker.Of(hit.NetId).Base;
                GameObject whole = Whole(locker, hit);
                if (hit.Part < 0 || hit.Part >= locker.Chambers.Length)
                    return whole;
                MapGeneration.Distributors.LockerChamber chamber = locker.Chambers[hit.Part];
                if (chamber.Owner is null)
                {
                    GameObject part = new("Chamber");
                    part.transform.SetParent(whole.transform);
                    part.Attach(chamber);
                }
                return chamber.gameObject;
            case AimTarget.WarheadLever:
                Button(AlphaWarheadNukesitePanel.One);
                return Whole(AlphaWarheadNukesitePanel.One, hit);
            case AimTarget.WarheadStart:
                Button(AlphaWarheadActivationPanel.Instance);
                return Whole(AlphaWarheadActivationPanel.Instance, hit);
            default:
                return null;
        }

        // The rest of the panel is no button.
        void Button(MonoBehaviour panel)
        {
            if (hit.Part >= 0)
                met.Attach(new InteractableCollider { Target = panel, ColliderId = (byte)hit.Part });
        }
    }

    /// <summary>The server does not tell where it stands, so it is where it was met first.</summary>
    private static GameObject Whole(Component component, AimHit hit)
    {
        int map = _map;
        component.Real = component.Owner is null
            ? new FixedPlace(hit.NetId, component.GetType().Name, PointOf(hit), Quaternion.identity, () => map == _map)
            : component.Real;
        return component.gameObject;
    }
}
