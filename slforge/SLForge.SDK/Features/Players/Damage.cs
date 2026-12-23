namespace SLForge.SDK.Features.Players;

/// <summary>
/// Damage handler kinds (`DamageHandler.Kind` declaration order = wire ids).
/// Values not listed may appear from newer hosts and remain castable; switch
/// statements need a default case. Note `default(DamageKind)` is Recontained.
/// </summary>
public enum DamageKind
{
    Recontained = 0,
    Warhead = 1,
    Universal = 2,
    Scp = 3,
    Scp049 = 4,
    Scp096 = 5,
    Scp939 = 6,
    Scp953 = 7,
    GrayCandy = 8,
    Explosion = 9,
    Firearm = 10,
    CustomReasonFirearm = 11,
    MicroHid = 12,
    Scp018 = 13,
    Disruptor = 14,
    Jailbird = 15,
    Snowball = 16,
    Scp1509 = 17,
    Scp1507 = 18,
    Marshmallow = 19,
    Scp956 = 20,
    Scp3114 = 21,
    CustomReason = 22,
}

/// <summary>
/// Death translation IDs (`DeathTranslations`) selecting the kill message shown
/// for universal damage. Values mirror the game's wire ids (gaps are unused
/// game ids); unknown future values remain castable. Note
/// `default(DamageTranslation)` is Recontained (0), not Unknown (3).
/// </summary>
public enum DamageTranslation
{
    Recontained = 0,
    Unknown = 3,
    Asphyxiated = 4,
    Bleeding = 5,
    Falldown = 6,
    PocketDecay = 7,
    Decontamination = 8,
    Poisoned = 9,
    Scp207 = 10,
    SeveredHands = 11,
    MicroHid = 12,
    Tesla = 13,
    Explosion = 14,
    Scp096 = 15,
    Scp173 = 16,
    BulletWounds = 19,
    Crushed = 20,
    FriendlyFire = 22,
    Hypothermia = 23,
    Scp3114Slap = 26,
    Scp1344 = 28,
    Scp1507Peck = 29,
    Scp127Bullets = 30,
    Scp1509 = 31,
}
