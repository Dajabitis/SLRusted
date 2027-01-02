extern alias sdk;
using System.Runtime.CompilerServices;
using InventorySystem.Items;
using InventorySystem.Items.Identifiers;
using InventorySystem.Items.Pickups;
using InventorySystem.Items.ThrowableProjectiles;
using UnityEngine;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
using SdkThrowables = sdk::SLForge.SDK.World.Throwables;

namespace Footprinting
{
    /// <summary>Who has done something, as they were then.</summary>
    public readonly struct Footprint(ReferenceHub? hub) : IEquatable<Footprint>
    {
        public readonly ReferenceHub? Hub = hub;
        public readonly bool IsSet = hub is not null;
        public readonly int PlayerId = hub?.PlayerId ?? 0;
        public readonly uint NetId = hub?.netId ?? 0;
        public readonly PlayerRoles.RoleTypeId Role = hub is null ? PlayerRoles.RoleTypeId.None : ReferenceHub.RoleOf(hub);

        public bool Equals(Footprint other) => (NetId, Role) == (other.NetId, other.Role);
        public override bool Equals(object? obj) => obj is Footprint other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(NetId, Role);
    }
}

namespace InventorySystem
{
    public static class InventoryItemLoader
    {
        /// <summary>Only what can be thrown: the others would have nothing to tell yet.</summary>
        public static Dictionary<ItemType, Items.ItemBase> AvailableItems => field ??= new[]
        {
            ItemType.GrenadeHE, ItemType.GrenadeFlash, ItemType.SCP018, ItemType.SCP2176,
        }.ToDictionary(type => type, Items.ItemBase (type) => new ThrowableItem { ItemTypeId = type, Category = type.CategoryOf(), Projectile = ThrownProjectile.Of(type) });

        public static bool TryGetItem<T>(ItemType itemType, out T? result) where T : Items.ItemBase =>
            (result = AvailableItems.GetValueOrDefault(itemType) as T) is not null;
    }
}

namespace InventorySystem.Items.Pickups
{
    public struct PickupSyncInfo(ItemType id, float weight, ushort serial = 0, bool locked = false) : IEquatable<PickupSyncInfo>
    {
        public static PickupSyncInfo None = new(ItemType.None, 0);

        public ItemType ItemId = id;
        public ushort Serial = serial;
        public float WeightKg = weight;
        public bool Locked { get; set; } = locked;
        public bool InUse { get; set; }

        public readonly bool Equals(PickupSyncInfo other) =>
            (ItemId, Serial, WeightKg, Locked, InUse) == (other.ItemId, other.Serial, other.WeightKg, other.Locked, other.InUse);
        public override readonly bool Equals(object? obj) => obj is PickupSyncInfo other && Equals(other);
        public override readonly int GetHashCode() => HashCode.Combine(ItemId, Serial);
        public static bool operator ==(PickupSyncInfo left, PickupSyncInfo right) => left.Equals(right);
        public static bool operator !=(PickupSyncInfo left, PickupSyncInfo right) => !left.Equals(right);
    }

    /// <summary>What moves a pickup.</summary>
    public abstract class PickupPhysicsModule
    {
        private protected PickupPhysicsModule(ItemPickupBase pickup) => Pickup = pickup;
        public ItemPickupBase Pickup { get; }
    }

    public class PickupStandardPhysics : PickupPhysicsModule
    {
        internal PickupStandardPhysics(ItemPickupBase pickup, Rigidbody body) : base(pickup) => Rb = body;
        public Rigidbody Rb { get; }
    }

    /// <summary>A pickup or projectile, of which the server knows most.</summary>
    public class ItemPickupBase : Mirror.NetworkBehaviour
    {
        private protected uint Blamed;

        internal ItemPickupBase() { }

        /// <summary>As it was when the pickup was looked up. The server only gets what <see cref="NetworkInfo"/> is set to.</summary>
        public PickupSyncInfo Info = PickupSyncInfo.None;
        /// <summary>Only what plugins have set. For what can be thrown, the server blames them.</summary>
        public Footprinting.Footprint PreviousOwner;
        public PickupPhysicsModule? PhysicsModule { get; internal set; }
        public ItemIdentifier ItemId => new(Info.ItemId, Info.Serial);
        public Vector3 Position { get => transform.position; set => transform.position = value; }
        public Quaternion Rotation { get => transform.rotation; set => transform.rotation = value; }

        internal Action<PickupSyncInfo>? InfoChanged { get; set; }

        public PickupSyncInfo NetworkInfo
        {
            get => Info;
            set
            {
                Info = value;
                InfoChanged?.Invoke(value);
            }
        }

        /// <summary>LabAPI's way to spawn it.</summary>
        internal Action? Show { get; set; }
        internal override void ServerSpawn() => Show?.Invoke();

        public void DestroySelf() => Mirror.NetworkServer.Destroy(gameObject);

        /// <summary>Plugins set the owner in a field, so the server is told when it matters.</summary>
        internal void TellOwner()
        {
            if (netId == 0 || PreviousOwner is not { IsSet: true, Hub: { } hub } || hub.netId == Blamed)
                return;
            Blamed = hub.netId;
            ServerTurn.Do(() => SdkThrowables.TrySetOwner(netId, hub.Player));
        }
    }
}

namespace InventorySystem.Items.ThrowableProjectiles
{
    public class ThrowableItem : ItemBase
    {
        internal ThrowableItem() { }

        /// <summary>For <c>Object.Instantiate</c>.</summary>
        public ThrownProjectile? Projectile;

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerProcessThrowConfirmation(bool fullForce, Vector3 startPos, Quaternion startRot, Vector3 startVel) => ServerCall.Here();
    }

    /// <summary>A dropped frag or flash grenade.</summary>
    public class TimedGrenadePickup : ItemPickupBase { internal TimedGrenadePickup() { } }

    /// <summary>
    /// One that is flying, or a copy that a plugin has made. The server knows a copy from <see cref="ServerActivate"/> on:
    /// it has no grenades that lie there without being active. Plugins can only throw frag and flash grenades.
    /// </summary>
    public class ThrownProjectile : ItemPickupBase
    {
        private readonly List<Vector3> _forces = [];
        private Vector3 _velocity;

        internal ThrownProjectile() { }

        internal static ThrownProjectile New(ItemType type, uint netId = 0)
        {
            ThrownProjectile made = type switch
            {
                ItemType.GrenadeHE => new ExplosionGrenade(),
                ItemType.GrenadeFlash => new FlashbangGrenade(),
                ItemType.SCP2176 => new Scp2176Projectile(),
                ItemType.SCP018 => new Scp018Projectile(),
                _ => new TimeGrenade(),
            };
            (made.netId, made.Info) = (netId, new(type, 0));
            // SCP-018 moves itself once it is active.
            made.PhysicsModule = type == ItemType.SCP018 && netId != 0
                ? new Scp018Physics(made)
                : new PickupStandardPhysics(made, new Rigidbody(new Body(made)));
            return made;
        }

        /// <summary>One that <c>Object.Instantiate</c> can copy.</summary>
        internal static ThrownProjectile Of(ItemType type)
        {
            ThrownProjectile made = New(type);
            GameObject whole = new($"{type}Projectile") { Copy = () => Of(type).gameObject };
            whole.Attach(made);
            if (made.PhysicsModule is PickupStandardPhysics { Rb: { } body })
                whole.Attach(body);
            return made;
        }

        /// <summary>Seconds, or none when nothing was set.</summary>
        private protected virtual float? Fuse => null;

        internal override void ServerSpawn() { }

        public virtual void ServerActivate()
        {
            if (netId != 0)
            {
                TellOwner();
                float left = Fuse ?? throw new NotSupportedException("What is on the server already can only be started with a fuse of the plugin's");
                ServerTurn.Do(() => SdkThrowables.TrySetFuse(netId, left));
                return;
            }
            if (PreviousOwner.Hub is not { } thrower)
                throw new NotSupportedException("Set PreviousOwner first: the server only throws grenades of players");
            var (at, turn, fuse) = (Position, Rotation, Fuse ?? -1);
            ServerTurn.Do(() =>
            {
                if (netId != 0 || !SdkThrowables.TryThrow((SdkItemType)Info.ItemId, new(at.x, at.y, at.z), new(turn.x, turn.y, turn.z, turn.w),
                        new(_velocity.x, _velocity.y, _velocity.z), thrower.Player, out uint id, fuse))
                    return;
                netId = id;
                Blamed = thrower.netId;
                foreach (Vector3 force in _forces)
                    SdkThrowables.TryAddForce(id, new(force.x, force.y, force.z));
                _forces.Clear();
            });
        }

        private sealed class Body(ThrownProjectile projectile) : IBody
        {
            public Vector3 Position { get => projectile.Position; set => projectile.Position = value; }
            public Quaternion Rotation { get => projectile.Rotation; set => projectile.Rotation = value; }
            public float Mass => projectile.Info.WeightKg;

            public Vector3 Velocity
            {
                get => projectile.netId == 0 ? projectile._velocity : throw Flying();
                set => projectile._velocity = projectile.netId == 0 ? value : throw Flying();
            }

            /// <summary>It never sleeps.</summary>
            public void Wake() { }

            public Vector3 AngularVelocity { get => Vector3.zero; set => throw new NotSupportedException("Plugins cannot spin grenades yet"); }

            public void AddForce(Vector3 force)
            {
                if (projectile.netId == 0)
                {
                    projectile._forces.Add(force);
                    return;
                }
                projectile.TellOwner();
                ServerTurn.Do(() => SdkThrowables.TryAddForce(projectile.netId, new(force.x, force.y, force.z)));
            }

            private static NotSupportedException Flying() => new("The speed of a flying grenade can only be changed with AddForce");
        }
    }

    public class TimeGrenade : ThrownProjectile
    {
        /// <summary>Plugins set it by its name. The grenade's own while it is negative.</summary>
        private float _fuseTime = -1;

        internal TimeGrenade() { }
        private protected override float? Fuse => _fuseTime >= 0 ? _fuseTime : null;

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public virtual bool ServerFuseEnd() => ServerCall.Is();
    }

    public class EffectGrenade : TimeGrenade { internal EffectGrenade() { } }
    public class ExplosionGrenade : EffectGrenade { internal ExplosionGrenade() { } }
    public class FlashbangGrenade : EffectGrenade { internal FlashbangGrenade() { } }

    public class Scp2176Projectile : EffectGrenade
    {
        internal Scp2176Projectile() { }
        public void ServerImmediatelyShatter()
        {
            TellOwner();
            ServerTurn.Do(() => SdkThrowables.TryShatter(netId));
        }
    }

    public class Scp018Projectile : TimeGrenade { internal Scp018Projectile() { } }
    public class Scp018Physics : PickupPhysicsModule { internal Scp018Physics(ItemPickupBase pickup) : base(pickup) { } }
}

namespace InventorySystem.Items.Usables.Scp244
{
    public class Scp244DeployablePickup : ItemPickupBase
    {
        internal Scp244DeployablePickup() { }

        /// <summary>Plugins can only break it, which does nothing to one that is broken already.</summary>
        public Scp244State State
        {
            set
            {
                if (value != Scp244State.Destroyed)
                    throw new NotSupportedException($"SCP-244 cannot be set to {value} by a plugin");
                ServerTurn.Do(() => SdkThrowables.TryShatter(netId));
            }
        }
    }
}
