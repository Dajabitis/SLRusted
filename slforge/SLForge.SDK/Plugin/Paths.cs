namespace SLForge.SDK.Plugin;

/// <summary>SLForge's folders on this server. A plugin keeps its own files in
/// <see cref="Plugin.ConfigurationDirectory"/> and <see cref="Plugin.DataDirectory"/>.</summary>
public static class Paths
{
    private static string? plugins, configs, data;

    /// <summary>The folder with everything of SLForge.</summary>
    public static string SLForge => Path.GetDirectoryName(Path.GetDirectoryName(Configs))!;
    /// <summary>The plugins, in <c>global</c> and a folder for each port. If the owner has chosen another folder for
    /// plugins, that one.</summary>
    public static string Plugins => Known(plugins);
    /// <summary>The settings of the plugins for this server's port.</summary>
    public static string Configs => Known(configs);
    /// <summary>What the plugins for this server's port have stored.</summary>
    public static string Data => Known(data);

    private static string Known(string? path) =>
        path ?? throw new InvalidOperationException("This host did not provide its folders");

    internal static void Use(string plugins, string configs, string data) =>
        (Paths.plugins, Paths.configs, Paths.data) = (plugins, configs, data);
}
