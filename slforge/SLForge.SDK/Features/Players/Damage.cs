namespace SLForge.SDK.Features.Players;

/// <summary>
/// Death translation IDs (`DeathTranslations`) selecting the kill message shown
/// for universal damage. Values mirror the game's ids; unknown future values
/// remain castable ints.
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
