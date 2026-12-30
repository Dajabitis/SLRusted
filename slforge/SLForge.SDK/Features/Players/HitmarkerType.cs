namespace SLForge.SDK.Features.Players;

/// <summary>The marks of the game, for <see cref="Player.TryShowHitmarker"/>.</summary>
public enum HitmarkerType
{
    None = 0,
    /// <summary>A hit that did damage.</summary>
    Regular = 1,
    /// <summary>A hit that was blocked.</summary>
    Blocked = 2,
}
