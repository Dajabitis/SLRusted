namespace SLForge.SDK.Features.Players;

/// <summary>Admin permission flags (`AdminFlagsStat` bits).</summary>
[System.Flags]
public enum AdminFlag
{
    NoClip = 1,
    GodMode = 2,
    BypassMode = 4,
}

/// <summary>Voice mute flag bits (`VoiceChatMutes` wire values).</summary>
[System.Flags]
public enum VoiceMuteFlags
{
    None = 0,
    LocalRegular = 1,
    LocalIntercom = 2,
    GlobalRegular = 4,
    GlobalIntercom = 8,
}
