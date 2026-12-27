namespace SLForge.SDK.Events;

/// <summary>Ranks or permissions were changed, by a command, a plugin or the server of another port.</summary>
public sealed class PermissionsChangedEvent
{
    internal PermissionsChangedEvent(string? userId, string? group, string text) => (UserId, Group, Text) = (userId, group, text);

    /// <summary>Whose permissions they are. Null for a rank.</summary>
    public string? UserId { get; }
    /// <summary>The rank. Null for a user; both are null when much has changed at once, so look at everything again.</summary>
    public string? Group { get; }
    /// <summary>What was done, as in <c>perm log</c>. Empty when much has changed at once.</summary>
    public string Text { get; }
}
