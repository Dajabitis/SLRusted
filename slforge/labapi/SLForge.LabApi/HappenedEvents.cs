extern alias sdk;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.Scp049Events;
using LabApi.Events.Arguments.Scp914Events;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using MapGeneration.Distributors;
using Scp914;
using sdk::SLForge.SDK.Events;
using Locker = LabApi.Features.Wrappers.Locker;
using LockerChamber = LabApi.Features.Wrappers.LockerChamber;

namespace SLForge.LabApi;

/// <summary>LabAPI's events that say what has happened and need nothing but SLForge's event for it.</summary>
/// <param name="events">SLForge's events.</param>
/// <param name="post">Runs something right after the event, when the game can be used.</param>
internal sealed class HappenedEvents(IPluginEvents events, Action<Action> post)
{
    public void Subscribe()
    {
        Items();
        Weapons();
        Facility();
        Others();
        Announcements();
    }

    private void Items()
    {
        events.Inventory.ItemDropped(drop => Tell(drop.NetId, player =>
        {
            if (drop.Reason is not (ItemDropReason.Voluntary or ItemDropReason.Thrown))
                return;
            Pickup pickup = Pickup.Of((ItemType)drop.ItemType, (ushort)drop.Serial, drop.PickupNetId, player.Position, 0);
            pickup.LastOwner = player;
            PlayerEvents.DroppedItem.Invoke(new(player, pickup, drop.Reason == ItemDropReason.Thrown));
        }));
        events.Inventory.ItemPickedUp(found => Tell(found.NetId, player =>
        {
            if (found.Source == ItemPickupSource.Search && ItemOf<Item>(player, (int)found.ItemType, found.Serial) is { } item)
                PlayerEvents.PickedUpItem.Invoke(new(player, item));
        }));
        events.Inventory.FlippedCoin(flip => Tell(flip.PlayerNetId, player =>
        {
            if (player.CurrentItem is CoinItem { LastFlipResult: { } isHeads } coin)
                PlayerEvents.FlippedCoin.Invoke(new(player, coin, !isHeads));
        }));
        events.Inventory.ItemUseCancelled(use => Tell(use.NetId, player =>
        {
            if (ItemOf<UsableItem>(player, (int)use.ItemType, use.Serial) is { } item)
                PlayerEvents.CancelledUsingItem.Invoke(new(player, item));
        }));
        events.Inventory.ThrowableThrown(thrown => Tell(thrown.NetId, player =>
        {
            // It has left the inventory already.
            if (player.ItemOf((int)thrown.ItemType, (ushort)thrown.Serial) is ThrowableItem item)
                PlayerEvents.ThrewProjectile.Invoke(new(player, item, TimedGrenadeProjectile.Of((ItemType)thrown.ItemType,
                    (ushort)thrown.Serial, player.Position, thrown.ProjectileNetId), thrown.Full));
        }));
    }

    private void Weapons()
    {
        events.Firearm.ShotFired(shot => Tell(shot.NetId, player =>
        {
            if (ItemOf<FirearmItem>(player, (int)shot.ItemType, shot.Serial) is { } weapon)
                PlayerEvents.ShotWeapon.Invoke(new(player, weapon));
        }));
        events.Firearm.DryFired(shot => Tell(shot.NetId, player =>
        {
            if (ItemOf<FirearmItem>(player, (int)shot.ItemType, shot.Serial) is { } weapon)
                PlayerEvents.DryFiredWeapon.Invoke(new(player, weapon));
        }));
        events.Firearm.FirearmAdsChanged(aim => Tell(aim.Player.NetId, player =>
        {
            if (ItemOf<FirearmItem>(player, aim.ItemType, aim.Serial) is { } weapon)
                PlayerEvents.AimedWeapon.Invoke(new(player, weapon, aim.Aimed));
        }));
        events.Firearm.ReloadCompleted(reload => Tell(reload.NetId, player =>
        {
            if (ItemOf<FirearmItem>(player, (int)reload.ItemType, reload.Serial) is not { } weapon)
                return;
            if (reload.Unloading)
                PlayerEvents.UnloadedWeapon.Invoke(new(player, weapon));
            else
                PlayerEvents.ReloadedWeapon.Invoke(new(player, weapon));
        }));
    }

    private void Facility()
    {
        events.Facility.DoorInteracted(use => Tell(use.NetId, player =>
            PlayerEvents.InteractedDoor.Invoke(new(player, Door.Of(DoorVariant.Of(use.DoorNetId, isOpen: use.Opened)), true))));
        events.Facility.ElevatorUsed(use => Tell(use.NetId, player => PlayerEvents.InteractedElevator.Invoke(new(player, new Elevator()))));
        events.Facility.LockerToggled(use => Tell(use.NetId, player =>
        {
            Locker locker = Locker.Of(use.LockerNetId);
            LockerChamber chamber = use.Chamber < locker.Chambers.Count ? locker.Chambers[(int)use.Chamber]
                : new(new(default, use.Opened), (byte)use.Chamber);
            PlayerEvents.InteractedLocker.Invoke(new(player, locker, chamber, true));
        }));
        events.Facility.GeneratorDoorToggled(use => Tell(use.NetId, player =>
        {
            if (use.Opened)
                PlayerEvents.OpenedGenerator.Invoke(new(player, GeneratorOf(use.GeneratorNetId)));
            else
                PlayerEvents.ClosedGenerator.Invoke(new(player, GeneratorOf(use.GeneratorNetId)));
        }));
        events.Facility.GeneratorStarted(use => Tell(use.NetId, player =>
            PlayerEvents.ActivatedGenerator.Invoke(new(player, GeneratorOf(use.GeneratorNetId)))));
        events.Facility.GeneratorActivationStopped(use => Tell(use.NetId, player =>
            PlayerEvents.DeactivatedGenerator.Invoke(new(player, GeneratorOf(use.GeneratorNetId)))));
        events.Facility.GeneratorUnlocked(use => Tell(use.NetId, player =>
            PlayerEvents.UnlockedGenerator.Invoke(new(player, GeneratorOf(use.GeneratorNetId)))));
        events.Facility.GeneratorEngaged(done => post(() => ServerEvents.GeneratorActivated.Invoke(new(GeneratorOf(done.GeneratorNetId)))));
        events.Facility.WarheadPanelUnlocked(use => Tell(use.NetId, player => PlayerEvents.UnlockedWarheadButton.Invoke(new(player))));
        events.Facility.WarheadLeverToggled(use => Tell(use.NetId, player => PlayerEvents.InteractedWarheadLever.Invoke(new(player, use.Enabled))));
        events.Facility.AdminToyInteracted(use => Tell(use.NetId, player =>
        {
            if (!use.Permitted || AdminToy.Find(use.ToyNetId) is not InteractableToy toy)
                return;
            if (toy.InteractionDuration > 0)
            {
                PlayerEvents.SearchedToy.Invoke(new(player, toy));
                toy.Searched(player);
            }
            else
            {
                PlayerEvents.InteractedToy.Invoke(new(player, toy));
                toy.Used(player);
            }
        }));
        events.Facility.DecontaminationPhaseChanged(change => post(() => ServerEvents.LczDecontaminationAnnounced.Invoke(new(change.PhaseIndex))));
    }

    private void Others()
    {
        events.Player.SpectatingTargetChanged(change => Tell(change.NetId, player =>
            PlayerEvents.ChangedSpectator.Invoke(new(player, Player.Find(change.PreviousTargetNetId), Player.Find(change.NewTargetNetId)))));
        events.Scp.PocketDimensionCaptured(victim => Tell(victim.NetId, player => PlayerEvents.EnteredPocketDimension.Invoke(new(player))));
        events.Scp.PocketDimensionEscaped(victim => Tell(victim.NetId, player => PlayerEvents.LeftPocketDimension.Invoke(new(player, true))));
        events.Scp.PocketDimensionFailed(victim => Tell(victim.NetId, player => PlayerEvents.LeftPocketDimension.Invoke(new(player, false))));
        events.Scp.Scp914Activated(use => Tell(use.NetId, player => Scp914Events.Activated.Invoke(new((Scp914KnobSetting)use.Setting, player))));
        events.Scp.Scp914KnobChanged(use => Tell(use.NetId, player =>
            Scp914Events.KnobChanged.Invoke(new((Scp914KnobSetting)use.Previous, (Scp914KnobSetting)use.Current, player))));
        events.Scp.Scp914ItemOutcome(done => post(() =>
        {
            ItemType old = (ItemType)done.Source.ItemType;
            Scp914KnobSetting setting = (Scp914KnobSetting)done.Setting;
            if (done.Source.Kind == Scp914ItemSourceKind.WorldPickup && done.Outputs.Count == 0)
                Scp914Events.ProcessedPickup.Invoke(new(old, default, setting, null));
            foreach (Scp914ItemOutput made in done.Outputs)
                if (made.Kind == Scp914ItemOutputKind.WorldPickup && made.NetId is { } netId)
                    Scp914Events.ProcessedPickup.Invoke(new(old,
                        made.Position is { } at ? new(at.X, at.Y, at.Z) : default, setting, Pickup.At(netId)));
                else if (made.Kind == Scp914ItemOutputKind.InventoryItem && Item.List.FirstOrDefault(item => item.Serial == made.Serial) is { CurrentOwner: { } owner } item)
                    Scp914Events.ProcessedInventoryItem.Invoke(new(old, item, setting, owner));
        }));
        events.Scp.Scp049ResurrectionCompleted(revival => Tell(revival.Doctor.NetId, doctor =>
        {
            if (Player.Find(revival.Revived.NetId) is { } revived)
                Scp049Events.ResurrectedBody.Invoke(new(revived, doctor));
        }));
    }

    private void Announcements() => events.Communication.CassieAnnouncementQueued(queued => post(() =>
        ServerEvents.CassieQueuedAnnouncement.Invoke(new(global::Cassie.CassieAnnouncement.Of(queued.Content, -1)))));

    private void Tell(uint netId, Action<Player> tell) => post(() =>
    {
        if (Player.Find(netId) is { } player)
            tell(player);
    });

    private static T? ItemOf<T>(Player player, int type, uint serial) where T : Item => PlayerActions.ItemOf(player, type, (ushort)serial) as T;

    private static Generator GeneratorOf(uint netId) => Generator.Of(netId);
}
