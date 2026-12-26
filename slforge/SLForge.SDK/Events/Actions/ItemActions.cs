using System.Numerics;

namespace SLForge.SDK.Events;

/// <summary>An action with an item, a pickup or a projectile.</summary>
public abstract class ItemActionEvent : ActionEvent
{
    public ushort Serial => About.Subject.Serial;
    public ItemTypeId ItemType => (ItemTypeId)About.Subject.ItemType;
}

public sealed class ItemUsingEvent : ItemActionEvent;

public sealed class ItemDroppingEvent : ItemActionEvent
{
    public bool IsThrown { get => About.IsThrown; set => Changing.IsThrown = value; }
}

/// <summary>Another item in hand. <see cref="ItemActionEvent.Serial"/> 0 is for empty hands.</summary>
public sealed class ItemChangingEvent : ItemActionEvent
{
    public ushort OldSerial => About.Subject.OldSerial;
    public ItemTypeId OldItemType => (ItemTypeId)About.Subject.OldItemType;
}

public sealed class PickupActionEvent : ItemActionEvent
{
    public uint PickupNetId => About.Subject.NetId;
    public Vector3 Position => About.Subject.Position;
}

public sealed class AmmoPickingUpEvent : ItemActionEvent
{
    public uint PickupNetId => About.Subject.NetId;
    /// <summary>How much is taken. More than there is does not count.</summary>
    public int Amount { get => About.Detail; set => Changing.Detail = ArgumentChecks.NotNegative(value); }
}

public sealed class AmmoDroppingEvent : ItemActionEvent
{
    public int Amount { get => About.Detail; set => Changing.Detail = ArgumentChecks.NotNegative(value); }
}

/// <summary>Ammo that lies on the ground now.</summary>
public sealed class AmmoDroppedEvent : ItemActionEvent
{
    public uint PickupNetId => About.Subject.NetId;
    public int Amount => About.Detail;
}

public sealed class ProjectileThrowingEvent : ItemActionEvent
{
    public bool IsFullForce => About.Subject.IsSet;
}

/// <summary>A grenade, SCP-018 or SCP-2176. When refused it is gone without an effect. The player is who threw it, 0
/// when they are gone.</summary>
public sealed class ProjectileExplodingEvent : ItemActionEvent
{
    public uint ProjectileNetId => About.Subject.NetId;
    public Vector3 Position => About.Subject.Position;
}

public sealed class CandyTakingEvent : ActionEvent
{
    /// <summary>The game's <c>CandyKindID</c>.</summary>
    public int Candy => About.Subject.Detail;
    public int TakenBefore => About.Subject.Serial;
}

/// <summary>A radio, a flashlight or the light of a weapon.</summary>
public sealed class ItemTogglingEvent : ItemActionEvent
{
    public bool NewState => About.Detail != 0;
}

/// <summary>A flashlight or the light of a weapon.</summary>
public sealed class LightTogglingEvent : ItemActionEvent
{
    public bool NewState { get => About.Detail != 0; set => Changing.Detail = value ? 1 : 0; }
}

public sealed class RadioRangeChangingEvent : ItemActionEvent
{
    public RadioRange Range { get => (RadioRange)About.Detail; set => Changing.Detail = (int)value; }
}

public sealed class FirearmActionEvent : ItemActionEvent;

public sealed class AttachmentsChangingEvent : ItemActionEvent
{
    public uint OldCode => unchecked((uint)About.Subject.OldItemType);
    public uint NewCode { get => unchecked((uint)About.Detail); set => Changing.Detail = unchecked((int)value); }
}

internal static class ArgumentChecks
{
    internal static int NotNegative(int value)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(value);
        return value;
    }
}
