using System;
using System.Globalization;
using LabApi.Loader.Features.Plugins;
using Logger = LabApi.Features.Console.Logger;
using StockVersion = GameCore.Version;

namespace SLRusted.Pb2Observations;

public sealed class VersionObserver : Plugin
{
    private const string BuildLabel = "15.0.0-public-beta-2-78f82a89";
#if PB2_LINUX
    private const string VersioningMvid = "f0e0f183-baa8-480c-a9a8-beef054553d5";
#else
    private const string VersioningMvid = "92f0a68b-79b9-47b6-abec-f48465ad9158";
#endif
    private const string LabApiMvid = "6581733d-ea82-4e93-a4d3-9b7e9255341c";
    private bool emitted;

    public override string Name => "PB2 public version observer";
    public override string Author => "SLRusted";
    public override string Description => "Emits the three public numeric version bytes once when explicitly enabled.";
    public override Version Version => new Version(1, 0, 0);
    public override Version RequiredApiVersion => new Version(2, 0, 0);

    public override void Enable()
    {
        if (emitted || Environment.GetEnvironmentVariable("SLRUSTED_PB2_VERSION_ENABLE") != "1")
            return;
        if (!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_VERSION_RUN"), "D", out Guid run) ||
            run == Guid.Empty || typeof(StockVersion).Module.ModuleVersionId.ToString("D") != VersioningMvid ||
            typeof(Plugin).Module.ModuleVersionId.ToString("D") != LabApiMvid || StockVersion.VersionString != BuildLabel)
        {
            Logger.Error("PB2 public version observation refused: run or reference did not match.");
            return;
        }

        byte major = StockVersion.Major, minor = StockVersion.Minor, revision = StockVersion.Revision;
        Logger.Info(String.Format(CultureInfo.InvariantCulture,
            "SLRUSTED_PB2_PUBLIC_VERSION_V1 run={0:D} observer={1:D} versioning={2} labapi={3} label={4} major={5} minor={6} revision={7}",
            run, typeof(VersionObserver).Module.ModuleVersionId, VersioningMvid, LabApiMvid, BuildLabel, major, minor, revision));
        emitted = true;
    }

    public override void Disable() { }
}
