using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using InventorySystem;
using InventorySystem.Items;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Loader.Features.Plugins;
using Logger = LabApi.Features.Console.Logger;

namespace SLRusted.Pb2Observations;

public sealed class WeightObserver : Plugin
{
    private const string TargetVersion = "15.0.0-public-beta-2-78f82a89";
    private const string GameMvid = "089a01e2-f047-4e00-bc30-fadd70a8a3f2";
    private const string LabApiMvid = "6581733d-ea82-4e93-a4d3-9b7e9255341c";
    private const string VersionMvid = "92f0a68b-79b9-47b6-abec-f48465ad9158";
    private static readonly int[] TargetIds =
    {
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 19, 20, 21, 22, 23,
        24, 27, 28, 29, 30, 39, 40, 41, 47, 48, 52, 53, 61, 62, 63, 64, 65, 66
    };

    private string outputDirectory = "";
    private Guid runId;
    private bool subscribed;
    public override string Name => "PB2 registered template weight observer";
    public override string Description => "Reads 36 original item-template weights once after map generation.";
    public override string Author => "SLRusted";
    public override Version Version => new Version(1, 0, 0);
    public override Version RequiredApiVersion => new Version(2, 0, 0);

    public override void Enable()
    {
        if (subscribed || Environment.GetEnvironmentVariable("SLRUSTED_PB2_WEIGHT_ENABLE") != "1")
            return;

        if (GameCore.Version.VersionString != TargetVersion ||
            typeof(ItemBase).Module.ModuleVersionId.ToString("D") != GameMvid ||
            typeof(Plugin).Module.ModuleVersionId.ToString("D") != LabApiMvid ||
            typeof(GameCore.Version).Module.ModuleVersionId.ToString("D") != VersionMvid)
        {
            Logger.Error("Weight observation refused: unrecognized PB2 reference.");
            return;
        }
        outputDirectory = Environment.GetEnvironmentVariable("SLRUSTED_PB2_WEIGHT_OUTPUT") ?? "";
        if (!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_WEIGHT_RUN"), "D", out runId) ||
            runId == Guid.Empty || !Path.IsPathRooted(outputDirectory) || outputDirectory.StartsWith(@"\\", StringComparison.Ordinal) ||
            outputDirectory.StartsWith("//", StringComparison.Ordinal) || !Directory.Exists(outputDirectory) ||
            !String.Equals(Path.GetFullPath(outputDirectory), outputDirectory, StringComparison.Ordinal) ||
            File.Exists(ResultPath))
        {
            Logger.Error("Weight observation requires a new run ID and an existing absolute private local directory.");
            return;
        }
        ServerEvents.MapGenerated += Capture;
        subscribed = true;
    }

    private string ResultPath => Path.Combine(outputDirectory, "template-weights-" + runId.ToString("D") + ".tsv");

    public override void Disable()
    {
        if (subscribed)
            ServerEvents.MapGenerated -= Capture;
        subscribed = false;
    }

    private void Capture(MapGeneratedEventArgs _)
    {
        // Consume one event only. A partial failure must never become a valid observation by retrying.
        Disable();
        try
        {
            var data = new StringBuilder();
            data.Append("pb2-template-weights-v1\t").Append(TargetVersion).Append("\tMapGenerated\t")
                .Append(runId.ToString("D")).Append('\t').Append(typeof(WeightObserver).Module.ModuleVersionId.ToString("D"))
                .Append('\t').Append(GameMvid).Append('\t').Append(LabApiMvid).Append('\t').Append(VersionMvid).Append('\n');
            data.Append("id\titem_type\tprefab\tconcrete_class\tweight_f32_hex\n");
            var templates = InventoryItemLoader.AvailableItems;
            foreach (int id in TargetIds)
            {
                if (!templates.TryGetValue((ItemType)id, out ItemBase item) || item == null || (int)item.ItemTypeId != id)
                    throw new InvalidDataException("Missing or mismatched registered template " + id);
                string name = Token(item.ItemTypeId.ToString());
                string prefab = Token(item.gameObject.name);
                string concrete = Token(item.GetType().FullName);
                float weight = item.Weight;
                if (float.IsNaN(weight) || float.IsInfinity(weight) || weight < 0)
                    throw new InvalidDataException("Invalid template weight for " + id);
                uint bits = BitConverter.ToUInt32(BitConverter.GetBytes(weight), 0);
                data.Append(id.ToString(CultureInfo.InvariantCulture)).Append('\t').Append(name).Append('\t')
                    .Append(prefab).Append('\t').Append(concrete).Append('\t')
                    .Append(bits.ToString("x8", CultureInfo.InvariantCulture)).Append('\n');
            }
            string temporary = ResultPath + "." + Guid.NewGuid().ToString("N") + ".partial";
            byte[] bytes = new UTF8Encoding(false, true).GetBytes(data.ToString());
            using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                stream.Write(bytes, 0, bytes.Length);
                stream.Flush(true);
            }
            File.Move(temporary, ResultPath);
            Logger.Info("PB2 weight capture complete: 36 registered templates; " + runId.ToString("D"));
        }
        catch (Exception ex)
        {
            Logger.Error("PB2 weight capture failed (" + ex.GetType().Name + "). No completed receipt from this invocation.");
        }
    }

    private static string Token(string value)
    {
        if (String.IsNullOrEmpty(value) || value.IndexOfAny(new[] {'\t', '\r', '\n', '\0'}) >= 0)
            throw new InvalidDataException("Invalid template identity token.");
        return value;
    }
}
