using System.Diagnostics.CodeAnalysis;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Paths;
using LabApi.Loader.Features.Plugins;
using LabApi.Loader.Features.Yaml;

namespace LabApi.Loader.Features.Paths
{
    /// <summary>LabAPI's folders. The server keeps them in its own application folder.</summary>
    public static class PathManager
    {
        private static DirectoryInfo? _root;

        internal static void Use(string root)
        {
            _root = Directory.CreateDirectory(root);
            _ = (Plugins, Dependencies, Configs);
        }

        public static DirectoryInfo LabApi => _root ?? throw new InvalidOperationException("The bridge has not started");
        public static DirectoryInfo Plugins => LabApi.CreateSubdirectory("plugins");
        public static DirectoryInfo Dependencies => LabApi.CreateSubdirectory("dependencies");
        public static DirectoryInfo Configs => LabApi.CreateSubdirectory("configs");
    }
}

namespace LabApi.Loader
{
    public static class ConfigurationLoader
    {
        public static DirectoryInfo GetConfigDirectory(this Plugin plugin, bool isGlobal = false) =>
            PathManager.Configs.CreateSubdirectory(isGlobal ? "global" : Server.Port.ToString()).CreateSubdirectory(plugin.Name);

        public static string GetConfigPath(this Plugin plugin, string fileName, bool isGlobal = false)
        {
            bool isYaml = Path.GetExtension(fileName).ToLowerInvariant() is ".yml" or ".yaml";
            return Path.Combine(plugin.GetConfigDirectory(isGlobal).FullName, isYaml ? fileName : fileName + ".yml");
        }

        public static bool TrySaveConfig<TConfig>(this Plugin plugin, TConfig config, string fileName, bool isGlobal = false)
            where TConfig : class, new()
        {
            try
            {
                File.WriteAllText(plugin.GetConfigPath(fileName, isGlobal), YamlConfigParser.Serializer.Serialize(config));
                return true;
            }
            catch (Exception e)
            {
                Logger.Write(plugin.Name, "ERROR", $"{fileName} could not be saved: {e.GetBaseException().Message}");
                return false;
            }
        }

        public static bool TryReadConfig<TConfig>(this Plugin plugin, string fileName, [NotNullWhen(true)] out TConfig? config, bool isGlobal = false)
            where TConfig : class, new()
        {
            config = null;
            string path = plugin.GetConfigPath(fileName, isGlobal);
            if (!File.Exists(path))
                return false;
            try
            {
                // An empty file means the defaults.
                config = YamlConfigParser.Deserializer.Deserialize<TConfig>(File.ReadAllText(path)) ?? new TConfig();
                return true;
            }
            catch (Exception e)
            {
                Logger.Write(plugin.Name, "ERROR", $"{fileName} could not be read: {e.Message} {e.InnerException?.Message}");
                return false;
            }
        }

        /// <summary>Reads the file, or starts one with the defaults. Saving it again adds new options.</summary>
        public static bool TryLoadConfig<TConfig>(this Plugin plugin, string fileName, [NotNullWhen(true)] out TConfig? config, bool isGlobal = false)
            where TConfig : class, new()
        {
            if (!File.Exists(plugin.GetConfigPath(fileName, isGlobal)))
                config = new TConfig();
            else if (!plugin.TryReadConfig(fileName, out config, isGlobal))
                return false;
            return plugin.TrySaveConfig(config, fileName, isGlobal);
        }

        public static void SaveConfig<TConfig>(this Plugin plugin, TConfig config, string fileName, bool isGlobal = false)
            where TConfig : class, new() => plugin.TrySaveConfig(config, fileName, isGlobal);
        public static TConfig? ReadConfig<TConfig>(this Plugin plugin, string fileName, bool isGlobal = false)
            where TConfig : class, new() => plugin.TryReadConfig(fileName, out TConfig? config, isGlobal) ? config : null;
        public static TConfig? LoadConfig<TConfig>(this Plugin plugin, string fileName, bool isGlobal = false)
            where TConfig : class, new() => plugin.TryLoadConfig(fileName, out TConfig? config, isGlobal) ? config : null;
    }
}
