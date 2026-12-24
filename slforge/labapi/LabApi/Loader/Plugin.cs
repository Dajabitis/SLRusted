using System.ComponentModel;
using LabApi.Features.Console;
using LabApi.Loader.Features.Plugins.Configuration;
using LabApi.Loader.Features.Plugins.Enums;

namespace LabApi.Loader.Features.Plugins.Enums
{
    /// <summary>Lower goes first.</summary>
    public enum LoadPriority : byte { Highest = 64, High = 96, Medium = 128, Low = 160, Lowest = 192 }

    public enum OptionalBoolean { Default = -1, False = 0, True = 1 }
}

namespace LabApi.Loader.Features.Plugins.Configuration
{
    /// <summary>A plugin's <c>properties.yml</c>.</summary>
    public class Properties
    {
        [Description("Whether or not the plugin is enabled.")]
        public bool IsEnabled { get; set; } = true;

        [Description("Whether to load the plugin even if it was built for another major version of LabAPI.")]
        public OptionalBoolean UnsupportedLoading { get; set; } = OptionalBoolean.Default;
    }
}

namespace LabApi.Loader.Features.Plugins
{
    public abstract class Plugin
    {
        public abstract string Name { get; }
        public abstract string Description { get; }
        public abstract string Author { get; }
        public virtual Version Version => GetType().Assembly.GetName().Version ?? new Version(0, 0);
        public abstract Version RequiredApiVersion { get; }
        public virtual LoadPriority Priority => LoadPriority.Medium;
        public virtual bool IsTransparent => false;
        public Properties? Properties { get; internal set; }
        public string FilePath { get; internal set; } = string.Empty;

        public abstract void Enable();
        public abstract void Disable();
        public virtual void LoadConfigs() { }

        public override string ToString() => $"'{Name}', Version: {Version}, Author: '{Author}'";
    }

    public abstract class Plugin<TConfig> : Plugin where TConfig : class, new()
    {
        public TConfig? Config { get; set; } = new();
        public virtual string ConfigFileName { get; set; } = "config.yml";
        public virtual bool UseGlobalConfig { get; set; }

        /// <summary>A file that cannot be read is left alone, and the defaults are used.</summary>
        public override void LoadConfigs()
        {
            if (!this.TryLoadConfig(ConfigFileName, out TConfig? config, UseGlobalConfig))
                Logger.Write(Name, "WARN", "The configuration could not be loaded, using the defaults");
            Config = config ?? new TConfig();
        }

        public void SaveConfig()
        {
            if (Config is { } config)
                this.SaveConfig(config, ConfigFileName, UseGlobalConfig);
        }
    }
}
