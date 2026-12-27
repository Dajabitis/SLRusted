extern alias sdk;
using System.Runtime.CompilerServices;
using CommandSystem;
using InventorySystem.Items;
using InventorySystem.Items.Autosync;
using InventorySystem.Items.Identifiers;
using InventorySystem.Items.Pickups;
using Mirror;
using PlayerRoles;
using PlayerStatsSystem;
using RelativePositioning;
using UnityEngine;
using SdkPocketItems = sdk::SLForge.SDK.World.PocketItems;
using SdkVisuals = sdk::SLForge.SDK.World.GameVisuals;

namespace PlayerRoles.Ragdolls
{
    /// <summary>What a ragdoll was made from.</summary>
    public readonly struct RagdollData : NetworkMessage
    {
        public readonly RoleTypeId RoleType;
        public readonly string Nickname;
        public readonly DamageHandlerBase Handler;
        public readonly RelativePosition StartRelativePosition;
        public readonly Quaternion StartRelativeRotation;
        public readonly Vector3 Scale;
        public readonly double CreationTime;
        /// <summary>Null for nobody's and for one who has left.</summary>
        public readonly ReferenceHub? OwnerHub;
        public readonly ushort Serial;

        internal RagdollData(RoleTypeId role, string nickname, DamageHandlerBase handler, Vector3 position, Quaternion rotation, Vector3 scale,
            double creationTime, ReferenceHub? owner, ushort serial) =>
            (RoleType, Nickname, Handler, StartRelativePosition, StartRelativeRotation, Scale, CreationTime, OwnerHub, Serial) =
            (role, nickname, handler, new(position), rotation, scale, creationTime, owner, serial);
    }

    /// <summary>Changing <see cref="Info"/> changes nothing.</summary>
    public class BasicRagdoll : NetworkBehaviour
    {
        internal BasicRagdoll(uint id, RagdollData info) => (netId, Info) = (id, info);
        public RagdollData Info;
        public RagdollData NetworkInfo => Info;
    }
}

namespace PlayerRoles.PlayableScps.Scp106
{
    /// <summary>
    /// The items that fall out of the Pocket Dimension. The server picks them and their places; they are only here
    /// while a plugin patches <see cref="Update"/>, from the warning until they fall.
    /// </summary>
    public static class Scp106PocketItemManager
    {
        public class PocketItem
        {
            public double TriggerTime;
            public bool Remove;
            public bool WarningSent;
            public RelativePosition DropPosition;
        }

        public struct WarningMessage : NetworkMessage
        {
            public RelativePosition Position;
        }

        public static readonly Dictionary<ItemPickupBase, PocketItem> TrackedItems = [];

        /// <summary>Whose turn it is, and whether it falls or is only announced.</summary>
        private static (ItemPickupBase Pickup, bool Falls) _next;

        /// <summary><c>WarningTime</c>: how long before it falls.</summary>
        private const float WarningSeconds = 3;

        /// <summary>Lets <see cref="Update"/> do what is due for a pickup.</summary>
        internal static void Turn(ItemPickupBase pickup, bool falls, Vector3 position)
        {
            if (!TrackedItems.TryGetValue(pickup, out PocketItem? item))
                TrackedItems.Add(pickup, item = new PocketItem { WarningSent = falls });
            item.DropPosition = new RelativePosition(position);
            item.TriggerTime = Time.time + (falls ? 0 : WarningSeconds);
            _next = (pickup, falls);
            try { ServerCall.Runs(nameof(Update), Update); }
            finally
            {
                if (falls)
                    TrackedItems.Remove(pickup);
            }
        }

        /// <summary>The calls in it are those that plugins look for and replace.</summary>
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        private static void Update()
        {
            ServerCall.Here();
            (ItemPickupBase pickup, bool falls) = _next;
            PocketItem item = TrackedItems[pickup];
            if (!falls)
            {
                NetworkServer.SendToAll(new WarningMessage { Position = item.DropPosition }, 0, true);
                item.WarningSent = true;
            }
            else if (pickup.TryGetComponent<Rigidbody>(out _))
            {
                Vector3 at = item.DropPosition.Position;
                SdkPocketItems.TryReturn(pickup.netId, new(at.x, at.y, at.z));
            }
        }
    }
}

namespace Hazards
{
    /// <summary>One that a plugin has made only looks like it: nothing happens to those who step in.</summary>
    public abstract class EnvironmentalHazard : NetworkBehaviour
    {
        private protected EnvironmentalHazard() { }
        public List<ReferenceHub> AffectedPlayers { get; } = [];
        public virtual bool IsActive { get; set; } = true;
        [MethodImpl(ServerCall.Kept)]
        public virtual bool OnEnter(ReferenceHub player) => false;
    }

    public class SinkholeEnvironmentalHazard : EnvironmentalHazard
    {
        internal SinkholeEnvironmentalHazard() { }

        /// <summary>What <c>NetworkClient.prefabs</c> has of it, for plugins to copy.</summary>
        internal static GameObject MakePrefab()
        {
            GameObject made = new("Sinkhole") { Copy = MakePrefab };
            made.Attach(new SinkholeEnvironmentalHazard());
            return made;
        }

        [MethodImpl(ServerCall.Kept)]
        public override bool OnEnter(ReferenceHub player) => false;

        internal override void ServerSpawn()
        {
            if (netId != 0)
                return;
            var (at, turn, size) = (transform.position, transform.rotation, transform.lossyScale);
            if (!SdkVisuals.TrySpawnSinkhole(new(at.x, at.y, at.z), new(turn.x, turn.y, turn.z, turn.w), new(size.x, size.y, size.z), out uint id))
                throw new InvalidOperationException("The server could not make a sinkhole");
            netId = id;
            transform.Real = new Spawned(id, at, turn, size);
        }

        private sealed class Spawned(uint id, Vector3 position, Quaternion rotation, Vector3 scale) : IPlace
        {
            private bool _isGone;
            public uint Id => id;
            public string Name => "Sinkhole(Clone)";
            public bool Exists => !_isGone;
            public Vector3 Position { get => position; set => throw Stays(); }
            public Quaternion Rotation { get => rotation; set => throw Stays(); }
            public Vector3 Scale { get => scale; set => throw Stays(); }
            public void Destroy()
            {
                if (!_isGone)
                    ServerTurn.Do(() => SdkVisuals.TryDestroySinkhole(id));
                _isGone = true;
            }

            private static NotSupportedException Stays() => new("A sinkhole stays as it was spawned");
        }
    }
}

namespace Decals
{
    public enum DecalPoolType { None, Bullet, Blood, Buckshot, GlassCrack }
}

namespace InventorySystem.Items.Identifiers
{
    public readonly record struct ItemIdentifier
    {
        public static readonly ItemIdentifier None = new(ItemType.None, 0);
        public readonly ItemType TypeId;
        public readonly ushort SerialNumber;
        public ItemIdentifier(ItemType t, ushort s) => (TypeId, SerialNumber) = (t, s);
        public ItemIdentifier(ItemBase item) : this(item.ItemTypeId, item.ItemSerial) { }
    }
}

namespace InventorySystem.Items.Autosync
{
    public abstract class AutosyncItem : ItemBase { private protected AutosyncItem() { } }

    public abstract class ModularAutosyncItem : AutosyncItem
    {
        private protected ModularAutosyncItem() { }

        /// <summary>Plugins read it by its name.</summary>
        private static readonly List<ModularAutosyncItem> AllTemplates = [];

        /// <summary>By their number in messages. Only a template has them.</summary>
        public SubcomponentBase[] AllSubcomponents { get; protected set; } = [];

        internal static void ForgetTemplates() => AllTemplates.Clear();

        /// <summary>One weapon, for plugins that show impacts with it.</summary>
        internal static void ReadTemplates()
        {
            AllTemplates.Clear();
            if (SdkVisuals.TryGetImpactModule(out var weapon, out byte index))
                AllTemplates.Add(new Firearms.FirearmTemplate((ItemType)weapon, index));
        }
    }

    public abstract class SubcomponentBase : MonoBehaviour { private protected SubcomponentBase() { } }

    public static class AutosyncMessageUtils
    {
        public static void WriteSubheader(this NetworkWriter writer, Enum val) => writer.WriteByte(Convert.ToByte(val));
    }

    /// <summary>Sends what has been written when it is disposed.</summary>
    public abstract class AutosyncWriterBase : IDisposable
    {
        private readonly NetworkWriter _writer = new();
        private readonly ItemIdentifier _item;
        private bool _isSent;

        private protected AutosyncWriterBase(ItemIdentifier item, out NetworkWriter writer) => (_item, writer) = (item, _writer);

        public void Dispose()
        {
            if (_isSent)
                return;
            _isSent = true;
            byte[] payload = [.. _writer.Written];
            ServerTurn.Do(() => SdkVisuals.SendItemMessage((sdk::SLForge.SDK.Features.Items.ItemTypeId)_item.TypeId, _item.SerialNumber, payload));
        }
    }

    /// <summary>Only to everybody.</summary>
    public class AutosyncRpc(ItemIdentifier item, out NetworkWriter writer) : AutosyncWriterBase(item, out writer);
}

namespace InventorySystem.Items.Firearms
{
    internal sealed class FirearmTemplate : Firearm
    {
        public FirearmTemplate(ItemType type, byte impactModule)
        {
            ItemTypeId = type;
            AllSubcomponents = [.. Enumerable.Range(0, impactModule).Select(_ => new Modules.OtherModule(this)), new Modules.ImpactEffectsModule(this)];
        }
    }
}

namespace InventorySystem.Items.Firearms.Modules
{
    internal sealed class OtherModule(Firearm firearm) : ModuleBase(firearm);

    public class ImpactEffectsModule : ModuleBase
    {
        internal ImpactEffectsModule(Firearm firearm) : base(firearm) { }
        /// <summary>Plugins read it by its name.</summary>
        private enum RpcType { ImpactDecal, TracerDefault, TracerOverride, PlayerHit }
    }
}

namespace CommandSystem.Commands.RemoteAdmin.Cleanup
{
    /// <summary>The server has this command itself.</summary>
    public class CorpsesCommand : ICommand
    {
        public string Command => "corpses";
        public string[] Aliases => ["corpse", "ragdolls", "ragdoll", "r", "c", "0"];
        public string Description => "Cleans up ragdolls from the map.";

        [MethodImpl(ServerCall.Kept)]
        public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response) =>
            throw new NotSupportedException("Use Server.RunCommand of LabAPI to clean up ragdolls");
    }
}
