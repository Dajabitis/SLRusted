extern alias sdk;
using Interactables.Interobjects.DoorUtils;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;

namespace InventorySystem.Items
{
    public enum ItemType
    {
        None = -1, KeycardJanitor, KeycardScientist, KeycardResearchCoordinator, KeycardZoneManager,
        KeycardGuard, KeycardMTFPrivate, KeycardContainmentEngineer, KeycardMTFOperative, KeycardMTFCaptain,
        KeycardFacilityManager, KeycardChaosInsurgency, KeycardO5, Radio, GunCOM15, Medkit, Flashlight,
        MicroHID, SCP500, SCP207, Ammo12gauge, GunE11SR, GunCrossvec, Ammo556x45, GunFSP9, GunLogicer,
        GrenadeHE, GrenadeFlash, Ammo44cal, Ammo762x39, Ammo9x19, GunCOM18, SCP018, SCP268, Adrenaline,
        Painkillers, Coin, ArmorLight, ArmorCombat, ArmorHeavy, GunRevolver, GunAK, GunShotgun, SCP330,
        SCP2176, SCP244a, SCP244b, SCP1853, ParticleDisruptor, GunCom45, SCP1576, Jailbird, AntiSCP207,
        GunFRMG0, GunA7, Lantern, SCP1344, Snowball, Coal, SpecialCoal, SCP1507Tape, DebugRagdollMover,
        SurfaceAccessPass, GunSCP127, KeycardCustomTaskForce, KeycardCustomSite02, KeycardCustomManagement,
        KeycardCustomMetalCase, MarshmallowItem, SCP1509, Scp021J,
    }

    /// <summary>An item in a player's inventory. It only names the item; it has none of the game's modules.</summary>
    public abstract class ItemBase : MonoBehaviour
    {
        public ItemType ItemTypeId;
        public ushort ItemSerial { get; internal set; }
        internal SdkPlayer Holder { get; private set; }

        internal static ItemBase Of(SdkPlayer holder, ItemType type, ushort serial)
        {
            bool known = SdkDecisions.TryGetItemAccess(holder, serial, false, out ushort permissions, out bool isSingleUse);
            ItemBase item = !known || (permissions == 0 && !isSingleUse) ? new PlainItem()
                : isSingleUse ? new Keycards.SingleUseKeycardItem() : new Keycards.KeycardItem();
            (item.Holder, item.ItemTypeId, item.ItemSerial) = (holder, type, serial);
            return item;
        }
    }

    internal sealed class PlainItem : ItemBase;
}

namespace InventorySystem.Items.Keycards
{
    /// <summary>Any item that opens doors.</summary>
    public class KeycardItem : ItemBase, IDoorPermissionProvider
    {
        internal KeycardItem() { }

        public PermissionUsed PermissionsUsedCallback { get; } = (_, _) => { };

        public virtual DoorPermissionFlags GetPermissions(IDoorPermissionRequester requester)
        {
            bool isOpen = requester is DoorVariant { TargetState: true };
            return SdkDecisions.TryGetItemAccess(Holder, ItemSerial, isOpen, out ushort permissions, out _)
                ? (DoorPermissionFlags)permissions
                : DoorPermissionFlags.None;
        }
    }

    public class SingleUseKeycardItem : KeycardItem
    {
        /// <summary>Those that plugins have been given since the last <see cref="SpendUsed"/>.</summary>
        private static readonly List<SingleUseKeycardItem> Given = [];

#pragma warning disable CS0649 // Plugins set it by its name.
        private bool _destroyed;
#pragma warning restore CS0649

        internal SingleUseKeycardItem() => Given.Add(this);

        public override DoorPermissionFlags GetPermissions(IDoorPermissionRequester requester) =>
            _destroyed ? DoorPermissionFlags.None : base.GetPermissions(requester);

        /// <summary>Uses up the cards that a plugin has marked as destroyed.</summary>
        internal static void SpendUsed()
        {
            foreach (SingleUseKeycardItem card in Given)
                if (card._destroyed)
                    SdkDecisions.TrySpendItem(card.Holder, card.ItemSerial);
            Given.Clear();
        }
    }
}

namespace CustomPlayerEffects
{
    /// <summary>Names an effect for <c>Player.HasEffect</c>.</summary>
    public abstract class StatusEffectBase : MonoBehaviour { internal StatusEffectBase() { } }
    public class AmnesiaVision : StatusEffectBase { internal AmnesiaVision() { } }
    public class Bleeding : StatusEffectBase { internal Bleeding() { } }
    public class MovementBoost : StatusEffectBase { internal MovementBoost() { } }
    public class Scp1853 : StatusEffectBase { internal Scp1853() { } }
    public class Scp207 : StatusEffectBase { internal Scp207() { } }
    public class Traumatized : StatusEffectBase { internal Traumatized() { } }
}
