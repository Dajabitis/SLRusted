namespace SLForge.SDK.Features.Players;

/// <param name="RoundTrip">To the player and back.</param>
/// <param name="Silence">Since anything has come from the player.</param>
/// <param name="Permissions">Bits of the game's <c>PlayerPermissions</c>.</param>
/// <param name="BodyHeight">Of the role, without the player's scale; 0 without a body.</param>
public readonly record struct PlayerFacts(TimeSpan RoundTrip, TimeSpan Silence, ulong Permissions, float BodyHeight);
