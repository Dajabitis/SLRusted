namespace SLForge.SDK.Events;

/// <summary>A completed native SCP-049 conversion. Identities are snapshots of the committed lives.</summary>
public sealed record Scp049ResurrectionCompletedEvent(
    PlayerIncarnationIdentity Doctor, PlayerIncarnationIdentity Revived);
