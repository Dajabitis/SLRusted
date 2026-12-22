namespace SLForge.SDK.Features.Items;

/// <summary>Stock item groups for inventory filters, independent of custom item behavior.</summary>
public enum ItemCategory
{
    Unknown,
    Keycard,
    Firearm,
    Ammunition,
    Armor,
    Medical,
    Grenade,
    Scp,
    Utility,
    SpecialWeapon,
    Seasonal
}

public static class ItemTypeExtensions
{
    /// <summary>Classifies a stock type without querying the host. Unknown IDs stay unknown.</summary>
    public static ItemCategory GetCategory(this ItemTypeId type) => type switch
    {
        ItemTypeId.KeycardJanitor or ItemTypeId.KeycardScientist or ItemTypeId.KeycardResearchCoordinator
            or ItemTypeId.KeycardZoneManager or ItemTypeId.KeycardGuard or ItemTypeId.KeycardMtfPrivate
            or ItemTypeId.KeycardContainmentEngineer or ItemTypeId.KeycardMtfOperative
            or ItemTypeId.KeycardMtfCaptain or ItemTypeId.KeycardFacilityManager
            or ItemTypeId.KeycardChaosInsurgency or ItemTypeId.KeycardO5 or ItemTypeId.KeycardCustomTaskForce
            or ItemTypeId.KeycardCustomSite02 or ItemTypeId.KeycardCustomManagement
            or ItemTypeId.KeycardCustomMetalCase => ItemCategory.Keycard,

        ItemTypeId.GunCom15 or ItemTypeId.GunCom18 or ItemTypeId.GunCom45 or ItemTypeId.GunE11sr
            or ItemTypeId.GunCrossvec or ItemTypeId.GunFsp9 or ItemTypeId.GunLogicer or ItemTypeId.GunRevolver
            or ItemTypeId.GunAk or ItemTypeId.GunShotgun or ItemTypeId.GunFrmg0 or ItemTypeId.GunA7
            or ItemTypeId.GunScp127 => ItemCategory.Firearm,

        ItemTypeId.Ammo12gauge or ItemTypeId.Ammo556 or ItemTypeId.Ammo44cal
            or ItemTypeId.Ammo762 or ItemTypeId.Ammo9 => ItemCategory.Ammunition,
        ItemTypeId.ArmorLight or ItemTypeId.ArmorCombat or ItemTypeId.ArmorHeavy => ItemCategory.Armor,
        ItemTypeId.Medkit or ItemTypeId.Painkillers or ItemTypeId.Adrenaline => ItemCategory.Medical,
        ItemTypeId.GrenadeFlash or ItemTypeId.GrenadeHe => ItemCategory.Grenade,
        ItemTypeId.MicroHid or ItemTypeId.ParticleDisruptor or ItemTypeId.Jailbird => ItemCategory.SpecialWeapon,
        ItemTypeId.Scp500 or ItemTypeId.Scp207 or ItemTypeId.Scp018 or ItemTypeId.Scp268 or ItemTypeId.Scp330
            or ItemTypeId.Scp2176 or ItemTypeId.Scp244a or ItemTypeId.Scp244b or ItemTypeId.Scp1853
            or ItemTypeId.Scp1576 or ItemTypeId.AntiScp207 or ItemTypeId.Scp1344 or ItemTypeId.Scp1507Tape
            or ItemTypeId.Scp1509 or ItemTypeId.Scp021j => ItemCategory.Scp,
        ItemTypeId.Radio or ItemTypeId.Flashlight or ItemTypeId.Coin or ItemTypeId.Lantern
            or ItemTypeId.SurfaceAccessPass or ItemTypeId.DebugRagdollMover => ItemCategory.Utility,
        ItemTypeId.Snowball or ItemTypeId.Coal or ItemTypeId.SpecialCoal or ItemTypeId.Marshmallow =>
            ItemCategory.Seasonal,
        _ => ItemCategory.Unknown
    };
}
