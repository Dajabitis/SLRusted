namespace SLForge.SDK.Features.Players;

/// <summary>Copied native health state. A zero shield is not proof of a shield-capable role.</summary>
public readonly record struct CombatStatsSnapshot(float Health, float MaxHealth, float HumeShield, float ArtificialHealth);
