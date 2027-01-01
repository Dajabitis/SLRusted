using System.Diagnostics.CodeAnalysis;
using Interactables.Interobjects.DoorUtils;
using BaseChamber = MapGeneration.Distributors.LockerChamber;
using BaseExperimental = MapGeneration.Distributors.ExperimentalWeaponLocker;
using BaseLocker = MapGeneration.Distributors.Locker;
using BasePedestal = MapGeneration.Distributors.PedestalScpLocker;

namespace LabApi.Features.Wrappers;

/// <summary>There is one object for each locker.</summary>
public class Locker : Structure
{
    private protected Locker(BaseLocker locker)
    {
        Base = locker;
        Chambers = [.. locker.Chambers.Select((chamber, index) => new LockerChamber(chamber, (byte)index) { Locker = this })];
        Put("Locker");
    }

    private LockerState? State => LockerState.All.Now.Find(state => state.Id == Id);
    private protected override uint Id => Base.netId;
    private protected override PlaceState? Place => State?.Place;
    private protected override UnityEngine.Component Part => Base;
    internal uint[] ContentsOf(byte chamber) => State?.Contents.ElementAtOrDefault(chamber) ?? [];

    public static new IReadOnlyCollection<Locker> List => [.. LockerState.All.Now.Select(state => Of(state.Id))];
    public bool IsEmpty => Chambers.All(chamber => chamber.IsEmpty);
    public void ClearAllChambers() { foreach (LockerChamber chamber in Chambers) chamber.RemoveAllItems(); }
    public void OpenAllChambers() { foreach (LockerChamber chamber in Chambers) chamber.IsOpen = true; }
    public void CloseAllChambers() { foreach (LockerChamber chamber in Chambers) chamber.IsOpen = false; }

    public static Dictionary<BaseLocker, Locker> Dictionary { get; } = [];

    internal static void ForgetAll()
    {
        Dictionary.Clear();
        RifleRackLocker.Dictionary.Clear();
        BaseLocker.ForgetAll();
    }

    internal static Locker Of(uint netId, bool isPedestal = false) => Get(BaseLocker.Of(netId, isPedestal))!;

    public static Locker? Get(BaseLocker? baseLocker)
    {
        if (baseLocker is null)
            return null;
        if (Dictionary.TryGetValue(baseLocker, out Locker? known))
            return known;
        Locker locker = baseLocker switch
        {
            BasePedestal pedestal => new PedestalLocker(pedestal),
            BaseExperimental experimental => new ExperimentalWeaponLocker(experimental),
            { IsRifleRack: true } => new RifleRackLocker(baseLocker),
            _ => new Locker(baseLocker),
        };
        // One that the server has not told about would stay without chambers.
        if (locker.Chambers.Count > 0)
            Dictionary[baseLocker] = locker;
        return locker;
    }

    public static bool TryGet(BaseLocker? baseLocker, [NotNullWhen(true)] out Locker? locker) => (locker = Get(baseLocker)) is not null;

    public BaseLocker Base { get; }
    public IReadOnlyList<LockerChamber> Chambers { get; }
}

/// <summary>One of the pedestals that hold SCP items.</summary>
public class PedestalLocker : Locker
{
    internal PedestalLocker(BasePedestal locker) : base(locker) => Base = locker;
    public new BasePedestal Base { get; }
    public LockerChamber Chamber => Chambers[0];
    public bool IsOpen { get => Chamber.IsOpen; set => Chamber.IsOpen = value; }
    public bool CanInteract => Chamber.CanInteract;
    public DoorPermissionFlags RequiredPermissions => Chamber.RequiredPermissions;
    public void PlayDeniedSound(DoorPermissionFlags flags = DoorPermissionFlags.None) => Chamber.PlayDeniedSound(flags);
}

public class ExperimentalWeaponLocker : Locker
{
    internal ExperimentalWeaponLocker(BaseExperimental locker) : base(locker) => Base = locker;
    public static ExperimentalWeaponLocker? Get(BaseExperimental? baseLocker) => (ExperimentalWeaponLocker?)Locker.Get(baseLocker);
    public new BaseExperimental Base { get; }
    public LockerChamber Chamber => Chambers[0];
    public bool IsOpen { get => Chamber.IsOpen; set => Chamber.IsOpen = value; }
    public bool CanInteract => Chamber.CanInteract;
    public DoorPermissionFlags RequiredPermissions => Chamber.RequiredPermissions;
    public void PlayDeniedSound(DoorPermissionFlags flags = DoorPermissionFlags.None) => Chamber.PlayDeniedSound(flags);
}

public class RifleRackLocker : Locker
{
    internal RifleRackLocker(BaseLocker locker) : base(locker) => Dictionary[locker] = this;
    public static new Dictionary<BaseLocker, RifleRackLocker> Dictionary { get; } = [];
    public LockerChamber MainChamber => Chambers[0];
    public bool IsOpen { get => MainChamber.IsOpen; set => MainChamber.IsOpen = value; }
    public bool CanInteract => MainChamber.CanInteract;
    public DoorPermissionFlags RequiredPermissions => MainChamber.RequiredPermissions;
}

public class LockerChamber
{
    internal LockerChamber(BaseChamber chamber, byte id) => (Base, Id) = (chamber, id);
    public BaseChamber Base { get; }
    public byte Id { get; }
    /// <summary>Null in an event about one the server does not tell about.</summary>
    public Locker? Locker { get; internal init; }

    /// <summary>What lies in it and has been spawned. The game spawns some of it when the chamber opens.</summary>
    public IEnumerable<Pickup> GetAllItems() => Locker?.ContentsOf(Id).Select(Pickup.At).OfType<Pickup>() ?? [];
    public bool IsEmpty => !GetAllItems().Any();
    public void RemoveAllItems() { foreach (Pickup pickup in GetAllItems().ToArray()) pickup.Destroy(); }
    public void RemoveItem(Pickup pickup)
    {
        if (GetAllItems().Contains(pickup))
            pickup.Destroy();
    }
    public bool IsOpen { get => Base.IsOpen; set => Base.SetDoor(value, null); }
    public bool CanInteract => Base.CanInteract;
    public DoorPermissionFlags RequiredPermissions => Base.RequiredPermissions;
    public void PlayDeniedSound(DoorPermissionFlags permissionUsed) => Base.PlayDenied(permissionUsed);
}
