using InventorySystem.Items;
using InventorySystem.Items.Scp1509;
using PlayerRoles.PlayableScps.Scp1507;
using PlayerRoles.PlayableScps.Scp3114;
using PlayerRoles.PlayableScps.Scp939;
using PlayerRoles.PlayableScps.Scp953;

// What a hit is or was. Only `Damage` can be changed, and only while the server asks about the hit.

public enum HitboxType { Body, Limb, Headshot }

public class Scp956DamageHandler : PlayerStatsSystem.StandardDamageHandler { internal Scp956DamageHandler() { } }

public class SnowballDamageHandler : PlayerStatsSystem.AttackerDamageHandler { internal SnowballDamageHandler() { } }

namespace PlayerStatsSystem
{
    public readonly struct DeathTranslation
    {
        public readonly byte Id;
        internal DeathTranslation(byte id) => Id = id;
    }

    public static class DeathTranslations
    {
        public static readonly DeathTranslation Recontained = new(0);
        public static readonly DeathTranslation Warhead = new(1);
        public static readonly DeathTranslation Scp049 = new(2);
        public static readonly DeathTranslation Unknown = new(3);
        public static readonly DeathTranslation Asphyxiated = new(4);
        public static readonly DeathTranslation Bleeding = new(5);
        public static readonly DeathTranslation Falldown = new(6);
        public static readonly DeathTranslation PocketDecay = new(7);
        public static readonly DeathTranslation Decontamination = new(8);
        public static readonly DeathTranslation Poisoned = new(9);
        public static readonly DeathTranslation Scp207 = new(10);
        public static readonly DeathTranslation SeveredHands = new(11);
        public static readonly DeathTranslation MicroHID = new(12);
        public static readonly DeathTranslation Tesla = new(13);
        public static readonly DeathTranslation Explosion = new(14);
        public static readonly DeathTranslation Scp096 = new(15);
        public static readonly DeathTranslation Scp173 = new(16);
        public static readonly DeathTranslation Scp939Lunge = new(17);
        public static readonly DeathTranslation Zombie = new(18);
        public static readonly DeathTranslation BulletWounds = new(19);
        public static readonly DeathTranslation Crushed = new(20);
        public static readonly DeathTranslation UsedAs106Bait = new(21);
        public static readonly DeathTranslation FriendlyFireDetector = new(22);
        public static readonly DeathTranslation Hypothermia = new(23);
        public static readonly DeathTranslation CardiacArrest = new(24);
        public static readonly DeathTranslation Scp939Other = new(25);
        public static readonly DeathTranslation Scp3114Slap = new(26);
        public static readonly DeathTranslation MarshmallowMan = new(27);
        public static readonly DeathTranslation Scp1344 = new(28);
        public static readonly DeathTranslation Scp1507Peck = new(29);
        public static readonly DeathTranslation Scp127Bullets = new(30);
        public static readonly DeathTranslation Scp1509 = new(31);
    }

    public abstract class DamageHandlerBase
    {
        internal DamageHandlerBase() { }
        /// <summary>The ragdoll that it was read from, which the server remembers it by.</summary>
        internal uint Ragdoll { get; set; }
    }

    public abstract class StandardDamageHandler : DamageHandlerBase
    {
        public const float KillValue = -1;

        internal StandardDamageHandler() { }

        public HitboxType Hitbox;
        public virtual float Damage { get; set; }
        public float DealtHealthDamage { get; internal set; }
        public float AbsorbedAhpDamage { get; internal set; }
        public float AbsorbedHumeDamage { get; internal set; }
        public float TotalDamageDealt => DealtHealthDamage + AbsorbedAhpDamage + AbsorbedHumeDamage;

        /// <summary>The handler for a kind of <c>DamageHandler::plugin_tag</c> in <c>sl_game::damage</c>.</summary>
        internal static StandardDamageHandler Of(int kind, byte translation, int subtype, int weapon) => kind switch
        {
            0 => new RecontainmentDamageHandler(),
            1 => new WarheadDamageHandler(),
            3 => new ScpDamageHandler(translation),
            4 => new Scp049DamageHandler((Scp049DamageHandler.AttackType)subtype),
            5 => new Scp096DamageHandler(),
            6 => new Scp939DamageHandler(),
            7 => new Scp953DamageHandler(),
            8 => new GrayCandyDamageHandler(),
            9 => new ExplosionDamageHandler(),
            10 or 11 => new FirearmDamageHandler((ItemType)weapon),
            12 => new MicroHidDamageHandler(),
            13 => new Scp018DamageHandler(),
            14 => new DisruptorDamageHandler(),
            15 => new JailbirdDamageHandler(),
            16 => new SnowballDamageHandler(),
            17 => new Scp1509DamageHandler(),
            18 => new Scp1507DamageHandler(),
            19 => new MarshmallowDamageHandler(),
            20 => new Scp956DamageHandler(),
            21 => new Scp3114DamageHandler((Scp3114DamageHandler.HandlerType)subtype),
            22 => new CustomReasonDamageHandler(),
            _ => new UniversalDamageHandler(translation),
        };
    }

    public abstract class AttackerDamageHandler : StandardDamageHandler { internal AttackerDamageHandler() { } }

    public class UniversalDamageHandler : StandardDamageHandler
    {
        public readonly byte TranslationId;
        internal UniversalDamageHandler(byte translation) => TranslationId = translation;
    }

    public class CustomReasonDamageHandler : StandardDamageHandler { internal CustomReasonDamageHandler() { } }
    public class WarheadDamageHandler : StandardDamageHandler { internal WarheadDamageHandler() { } }

    public class FirearmDamageHandler : AttackerDamageHandler
    {
        internal FirearmDamageHandler(ItemType weapon) => WeaponType = weapon;
        public ItemType WeaponType { get; }
    }

    public class ScpDamageHandler : AttackerDamageHandler
    {
        // Plugins read it by its name.
        private readonly byte _translationId;
        internal ScpDamageHandler(byte translation) => _translationId = translation;
        public override string ToString() => $"{GetType().Name} {_translationId}";
    }

    public class Scp049DamageHandler : ScpDamageHandler
    {
        public enum AttackType : byte { Instakill, CardiacArrest, Scp0492 }
        internal Scp049DamageHandler(AttackType type) : base(DeathTranslations.Scp049.Id) => DamageSubType = type;
        public AttackType DamageSubType { get; }
    }

    public class Scp096DamageHandler : ScpDamageHandler { internal Scp096DamageHandler() : base(DeathTranslations.Scp096.Id) { } }

    public class DisruptorDamageHandler : AttackerDamageHandler { internal DisruptorDamageHandler() { } }
    public class ExplosionDamageHandler : AttackerDamageHandler { internal ExplosionDamageHandler() { } }
    public class GrayCandyDamageHandler : AttackerDamageHandler { internal GrayCandyDamageHandler() { } }
    public class JailbirdDamageHandler : AttackerDamageHandler { internal JailbirdDamageHandler() { } }
    public class MicroHidDamageHandler : AttackerDamageHandler { internal MicroHidDamageHandler() { } }
    public class RecontainmentDamageHandler : AttackerDamageHandler { internal RecontainmentDamageHandler() { } }
    public class Scp018DamageHandler : AttackerDamageHandler { internal Scp018DamageHandler() { } }

    /// <summary>The game's class sits elsewhere; plugins only see it as its base.</summary>
    internal class MarshmallowDamageHandler : AttackerDamageHandler;
}

namespace InventorySystem.Items.Scp1509
{
    public class Scp1509DamageHandler : PlayerStatsSystem.AttackerDamageHandler { internal Scp1509DamageHandler() { } }
}

namespace PlayerRoles.PlayableScps.Scp1507
{
    public class Scp1507DamageHandler : PlayerStatsSystem.AttackerDamageHandler { internal Scp1507DamageHandler() { } }
}

namespace PlayerRoles.PlayableScps.Scp3114
{
    public class Scp3114DamageHandler : PlayerStatsSystem.AttackerDamageHandler
    {
        public enum HandlerType : byte { Slap, Strangulation, SkinSteal }
        internal Scp3114DamageHandler(HandlerType type) => Subtype = type;
        public HandlerType Subtype { get; }
    }
}

namespace PlayerRoles.PlayableScps.Scp939
{
    public class Scp939DamageHandler : PlayerStatsSystem.AttackerDamageHandler { internal Scp939DamageHandler() { } }
}

namespace PlayerRoles.PlayableScps.Scp953
{
    public class Scp953DamageHandler : PlayerStatsSystem.AttackerDamageHandler { internal Scp953DamageHandler() { } }
}
