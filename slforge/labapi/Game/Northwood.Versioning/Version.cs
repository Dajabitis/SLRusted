namespace GameCore;

/// <summary>The game's version that the server stands in for.</summary>
public static class Version
{
    public static readonly byte Major = 15;
    public static readonly byte Minor = 0;
    public static readonly byte Revision = 0;

    /// <summary>As <c>sl_admin::config_file::GAME_VERSION</c>.</summary>
    public static readonly string VersionString = "15.0.0-public-beta-2-78f82a89";
}
