using System.Reflection;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text.Json;
using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.InProcess;

sealed record Manifest(string Id, string EntryAssembly, string EntryType, int ApiVersion,
    string[]? Dependencies, string[]? SharedAssemblies);

sealed record Scope(string Plugins, string[] Dependencies, string Configs, string Data, string? EmbeddedRoot = null);

/// Runs only on the thread that created it. Plugin methods may not reenter lifecycle operations.
sealed unsafe partial class PluginManager : IDisposable
{
    static readonly JsonSerializerOptions JsonOptions = new() { PropertyNameCaseInsensitive = true };
    readonly int thread = System.Environment.CurrentManagedThreadId;
    readonly Dictionary<string, Scope> scopes = new(
        OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal);
    readonly Dictionary<string, Loaded> plugins = new(StringComparer.Ordinal);
    readonly Dictionary<Type, (Context Owner, object Value)> services = new();
    readonly Dictionary<(string Id, uint Version), (Context Owner, ISlForgeAbiService Service)> abiServices = new();
    readonly Dictionary<string, (Assembly Assembly, string Hash)> shared = new(StringComparer.OrdinalIgnoreCase);
    // All plugin generations in this manager share one revocable event lifetime.
    readonly ServiceEventLifetime serviceEventLifetime = new();
    int dispatchDepth;
    IntPtr costContext;
    delegate* unmanaged[Cdecl]<IntPtr, byte*, int, byte*, int, ulong, void> costSink;
    IntPtr interest512Context;
    delegate* unmanaged[Cdecl]<IntPtr, ulong*, uint, void> interestSink512;
    // Interest capacity: 512 independently gated events (eight u64 words). Word 0
    // bits 0/1 mirror the ABI 22 mask (damage, before-role-change).
    internal const int InterestWords = 8;
    IntPtr interestContext;
    delegate* unmanaged[Cdecl]<IntPtr, ulong, void> interestSink;
    string[] idsCache = [];
    long loadSequence;

    internal string[] Ids => idsCache;

    /// <summary>One line per loaded plugin for `slforge list`.</summary>
    internal string ListText()
    {
        CheckThread();
        if (Ids.Length == 0) return "no plugins loaded";
        return string.Join("\n", Ids.Select(id =>
        {
            var item = plugins[id];
            return $"{id} api={item.Manifest.ApiVersion} seq={item.Sequence}";
        }));
    }

    /// <summary>Detail lines for one plugin (`slforge info`), or null when unknown.</summary>
    internal string? InfoText(string id)
    {
        CheckThread();
        if (!plugins.TryGetValue(id, out var item)) return null;
        var manifest = item.Manifest;
        var lines = new[]
        {
            $"id: {manifest.Id}",
            $"entry: {manifest.EntryAssembly} ({manifest.EntryType})",
            $"apiVersion: {manifest.ApiVersion}",
            $"directory: {item.Directory}",
            $"sequence: {item.Sequence}",
            $"dependencies: {(manifest.Dependencies is { Length: > 0 } ? string.Join(", ", manifest.Dependencies) : "-")}",
            $"sharedAssemblies: {(manifest.SharedAssemblies is { Length: > 0 } ? string.Join(", ", manifest.SharedAssemblies) : "-")}",
        };
        return string.Join("\n", lines);
    }

    /// <summary>Host summary for `slforge status`.</summary>
    internal string StatusText()
    {
        CheckThread();
        return $"plugins={Ids.Length} ids={(Ids.Length == 0 ? "-" : string.Join(",", Ids))} scopes={scopes.Count} pendingWork={HasPendingWork()}\nembedded_scope_layout_v1=true";
    }

    readonly Dictionary<Plugin, Action> damageInterestHandlers = new();

    volatile bool interestDirty;

    void PublishDamageInterest(Plugin? extra = null)
    {
        // Subscription changes can arrive from background threads; the plugins
        // dictionary is owner-thread state. Off-thread changes only mark the
        // interest mask dirty; the owner thread republishes on the next tick
        // poll (HasPendingWork) or work drain, so a background subscriber's
        // handlers become reachable without any lifecycle event.
        if (System.Environment.CurrentManagedThreadId != thread)
        {
            interestDirty = true;
            return;
        }
        interestDirty = false;
        // Bits mirror the INTEREST_* constants in production.rs (keep in sync):
        // 1 damage, 2 before-role, 4 died, 8 healed, 16 effect, 32 picked-up,
        // 64 dropped, 128 selected, 256 removed, 512 item-use, 1024 shot,
        // 2048 attachment, 4096 reload, 8192 door, 16384 elevator, 32768 locker,
        // 65536 round-started, 131072 round-ended, 262144 wave, 524288 warhead,
        // 1048576 ability, 2097152 generator-started, 4194304 generator-engaged,
        // 8388608 tesla-shocked, 16777216 decontamination-phase, 33554432 escaped,
        // 67108864 teleported, 134217728 admin-toy, 268435456 landline,
        // 536870912 pocket-captured, 1073741824 pocket-escaped, 2147483648 pocket-failed,
        // 4294967296 intercom-started, 8589934592 intercom-ended, 17179869184 scp914,
        // 34359738368 throwable, 68719476736 warhead-cancelled, 137438953472 handcuffed,
        // 274877906944 handcuffs-removed, 549755813888 cassie-queued, 1099511627776 spectating,
        // 2199023255552 radio, 4398046511104 warhead-lever, 8796093022208 generator-unlocked,
        // 17592186044416 generator-door, 35184372088832 generator-stopped,
        // 70368744177664 voice-channel, 140737488355328 mute-flags,
        // 281474976710656 round-restart-requested, 562949953421312 round-restarted,
        // 1125899906842624 scp914-knob, 2251799813685248 grenade-exploded. Mask is ulong.
        ulong mask = 0;
        if (plugins.Values.Any(p => p.DamageOverride || p.Instance.HasDamageSubscribers)
            || extra?.HasDamageSubscribers == true)
            mask |= 1u;
        if (plugins.Values.Any(p => p.BeforeRoleOverride || p.Instance.HasBeforeRoleSubscribers)
            || extra?.HasBeforeRoleSubscribers == true)
            mask |= 2u;
        if (plugins.Values.Any(p => p.DiedOverride || p.Instance.HasDiedSubscribers)
            || extra?.HasDiedSubscribers == true)
            mask |= 4u;
        if (plugins.Values.Any(p => p.HealedOverride || p.Instance.HasHealedSubscribers)
            || extra?.HasHealedSubscribers == true)
            mask |= 8u;
        if (plugins.Values.Any(p => p.EffectOverride || p.Instance.HasEffectSubscribers)
            || extra?.HasEffectSubscribers == true)
            mask |= 16u;
        if (plugins.Values.Any(p => p.ItemPickedUpOverride || p.Instance.HasItemPickedUpSubscribers)
            || extra?.HasItemPickedUpSubscribers == true)
            mask |= 32u;
        if (plugins.Values.Any(p => p.ItemDroppedOverride || p.Instance.HasItemDroppedSubscribers)
            || extra?.HasItemDroppedSubscribers == true)
            mask |= 64u;
        if (plugins.Values.Any(p => p.ItemSelectedOverride || p.Instance.HasItemSelectedSubscribers)
            || extra?.HasItemSelectedSubscribers == true)
            mask |= 128u;
        if (plugins.Values.Any(p => p.ItemRemovedOverride || p.Instance.HasItemRemovedSubscribers)
            || extra?.HasItemRemovedSubscribers == true)
            mask |= 256u;
        if (plugins.Values.Any(p => p.ItemUseStartedOverride || p.ItemUseActivatedOverride
                || p.ItemUseCompletedOverride || p.ItemUseCancelledOverride
                || p.Instance.HasItemUseSubscribers)
            || extra?.HasItemUseSubscribers == true)
            mask |= 512u;
        if (plugins.Values.Any(p => p.ShotFiredOverride || p.Instance.HasShotFiredSubscribers)
            || extra?.HasShotFiredSubscribers == true)
            mask |= 1024u;
        if (plugins.Values.Any(p => p.AttachmentChangedOverride || p.Instance.HasAttachmentChangedSubscribers)
            || extra?.HasAttachmentChangedSubscribers == true)
            mask |= 2048u;
        if (plugins.Values.Any(p => p.ReloadStartedOverride || p.ReloadCompletedOverride
                || p.ReloadCancelledOverride || p.Instance.HasReloadSubscribers)
            || extra?.HasReloadSubscribers == true)
            mask |= 4096u;
        if (plugins.Values.Any(p => p.DoorInteractedOverride || p.Instance.HasDoorInteractedSubscribers)
            || extra?.HasDoorInteractedSubscribers == true)
            mask |= 8192u;
        if (plugins.Values.Any(p => p.ElevatorUsedOverride || p.Instance.HasElevatorUsedSubscribers)
            || extra?.HasElevatorUsedSubscribers == true)
            mask |= 16384u;
        if (plugins.Values.Any(p => p.LockerToggledOverride || p.Instance.HasLockerToggledSubscribers)
            || extra?.HasLockerToggledSubscribers == true)
            mask |= 32768u;
        if (plugins.Values.Any(p => p.RoundStartedOverride || p.Instance.HasRoundStartedSubscribers)
            || extra?.HasRoundStartedSubscribers == true)
            mask |= 65536u;
        if (plugins.Values.Any(p => p.RoundEndedOverride || p.Instance.HasRoundEndedSubscribers)
            || extra?.HasRoundEndedSubscribers == true)
            mask |= 131072u;
        if (plugins.Values.Any(p => p.WaveSpawnedOverride || p.Instance.HasWaveSpawnedSubscribers)
            || extra?.HasWaveSpawnedSubscribers == true)
            mask |= 262144u;
        if (plugins.Values.Any(p => p.WarheadStartedOverride || p.WarheadDetonatedOverride
                || p.Instance.HasWarheadSubscribers)
            || extra?.HasWarheadSubscribers == true)
            mask |= 524288u;
        if (plugins.Values.Any(p => p.AbilityUsedOverride || p.Instance.HasAbilityUsedSubscribers)
            || extra?.HasAbilityUsedSubscribers == true)
            mask |= 1048576u;
        if (plugins.Values.Any(p => p.GeneratorStartedOverride || p.Instance.HasGeneratorStartedSubscribers)
            || extra?.HasGeneratorStartedSubscribers == true)
            mask |= 2097152u;
        if (plugins.Values.Any(p => p.GeneratorEngagedOverride || p.Instance.HasGeneratorEngagedSubscribers)
            || extra?.HasGeneratorEngagedSubscribers == true)
            mask |= 4194304u;
        if (plugins.Values.Any(p => p.TeslaShockedOverride || p.Instance.HasTeslaShockedSubscribers)
            || extra?.HasTeslaShockedSubscribers == true)
            mask |= 8388608u;
        if (plugins.Values.Any(p => p.DecontaminationPhaseChangedOverride || p.Instance.HasDecontaminationPhaseChangedSubscribers)
            || extra?.HasDecontaminationPhaseChangedSubscribers == true)
            mask |= 16777216u;
        if (plugins.Values.Any(p => p.PlayerEscapedOverride || p.Instance.HasPlayerEscapedSubscribers)
            || extra?.HasPlayerEscapedSubscribers == true)
            mask |= 33554432u;
        if (plugins.Values.Any(p => p.PlayerTeleportedOverride || p.Instance.HasPlayerTeleportedSubscribers)
            || extra?.HasPlayerTeleportedSubscribers == true)
            mask |= 67108864u;
        if (plugins.Values.Any(p => p.AdminToyInteractedOverride || p.Instance.HasAdminToyInteractedSubscribers)
            || extra?.HasAdminToyInteractedSubscribers == true)
            mask |= 134217728u;
        if (plugins.Values.Any(p => p.LandlineUsedOverride || p.Instance.HasLandlineUsedSubscribers)
            || extra?.HasLandlineUsedSubscribers == true)
            mask |= 268435456u;
        if (plugins.Values.Any(p => p.PocketDimensionCapturedOverride || p.Instance.HasPocketDimensionCapturedSubscribers)
            || extra?.HasPocketDimensionCapturedSubscribers == true)
            mask |= 536870912u;
        if (plugins.Values.Any(p => p.PocketDimensionEscapedOverride || p.Instance.HasPocketDimensionEscapedSubscribers)
            || extra?.HasPocketDimensionEscapedSubscribers == true)
            mask |= 1073741824u;
        if (plugins.Values.Any(p => p.PocketDimensionFailedOverride || p.Instance.HasPocketDimensionFailedSubscribers)
            || extra?.HasPocketDimensionFailedSubscribers == true)
            mask |= 2147483648u;
        if (plugins.Values.Any(p => p.IntercomUsageStartedOverride || p.Instance.HasIntercomUsageStartedSubscribers)
            || extra?.HasIntercomUsageStartedSubscribers == true)
            mask |= 4294967296u;
        if (plugins.Values.Any(p => p.IntercomUsageEndedOverride || p.Instance.HasIntercomUsageEndedSubscribers)
            || extra?.HasIntercomUsageEndedSubscribers == true)
            mask |= 8589934592u;
        if (plugins.Values.Any(p => p.Scp914ActivatedOverride || p.Instance.HasScp914ActivatedSubscribers)
            || extra?.HasScp914ActivatedSubscribers == true)
            mask |= 17179869184u;
        if (plugins.Values.Any(p => p.ThrowableThrownOverride || p.Instance.HasThrowableThrownSubscribers)
            || extra?.HasThrowableThrownSubscribers == true)
            mask |= 34359738368u;
        if (plugins.Values.Any(p => p.WarheadCancelledOverride || p.Instance.HasWarheadCancelledSubscribers)
            || extra?.HasWarheadCancelledSubscribers == true)
            mask |= 68719476736u;
        if (plugins.Values.Any(p => p.PlayerHandcuffedOverride || p.Instance.HasPlayerHandcuffedSubscribers)
            || extra?.HasPlayerHandcuffedSubscribers == true)
            mask |= 137438953472u;
        if (plugins.Values.Any(p => p.PlayerHandcuffsRemovedOverride || p.Instance.HasPlayerHandcuffsRemovedSubscribers)
            || extra?.HasPlayerHandcuffsRemovedSubscribers == true)
            mask |= 274877906944u;
        if (plugins.Values.Any(p => p.CassieAnnouncementQueuedOverride || p.Instance.HasCassieAnnouncementQueuedSubscribers)
            || extra?.HasCassieAnnouncementQueuedSubscribers == true)
            mask |= 549755813888u;
        if (plugins.Values.Any(p => p.SpectatingTargetChangedOverride || p.Instance.HasSpectatingTargetChangedSubscribers)
            || extra?.HasSpectatingTargetChangedSubscribers == true)
            mask |= 1099511627776u;
        if (plugins.Values.Any(p => p.RadioToggledOverride || p.Instance.HasRadioToggledSubscribers)
            || extra?.HasRadioToggledSubscribers == true)
            mask |= 2199023255552u;
        if (plugins.Values.Any(p => p.WarheadLeverToggledOverride || p.Instance.HasWarheadLeverToggledSubscribers)
            || extra?.HasWarheadLeverToggledSubscribers == true)
            mask |= 4398046511104u;
        if (plugins.Values.Any(p => p.GeneratorUnlockedOverride || p.Instance.HasGeneratorUnlockedSubscribers)
            || extra?.HasGeneratorUnlockedSubscribers == true)
            mask |= 8796093022208u;
        if (plugins.Values.Any(p => p.GeneratorDoorToggledOverride || p.Instance.HasGeneratorDoorToggledSubscribers)
            || extra?.HasGeneratorDoorToggledSubscribers == true)
            mask |= 17592186044416u;
        if (plugins.Values.Any(p => p.GeneratorActivationStoppedOverride || p.Instance.HasGeneratorActivationStoppedSubscribers)
            || extra?.HasGeneratorActivationStoppedSubscribers == true)
            mask |= 35184372088832u;
        if (plugins.Values.Any(p => p.VoiceChannelChangedOverride || p.Instance.HasVoiceChannelChangedSubscribers)
            || extra?.HasVoiceChannelChangedSubscribers == true)
            mask |= 70368744177664u;
        if (plugins.Values.Any(p => p.MuteFlagsChangedOverride || p.Instance.HasMuteFlagsChangedSubscribers)
            || extra?.HasMuteFlagsChangedSubscribers == true)
            mask |= 140737488355328u;
        if (plugins.Values.Any(p => p.RoundRestartRequestedOverride || p.Instance.HasRoundRestartRequestedSubscribers)
            || extra?.HasRoundRestartRequestedSubscribers == true)
            mask |= 281474976710656u;
        if (plugins.Values.Any(p => p.RoundRestartedOverride || p.Instance.HasRoundRestartedSubscribers)
            || extra?.HasRoundRestartedSubscribers == true)
            mask |= 562949953421312u;
        if (plugins.Values.Any(p => p.Scp914KnobChangedOverride || p.Instance.HasScp914KnobChangedSubscribers)
            || extra?.HasScp914KnobChangedSubscribers == true)
            mask |= 1125899906842624u;
        if (plugins.Values.Any(p => p.GrenadeExplodedOverride || p.Instance.HasGrenadeExplodedSubscribers)
            || extra?.HasGrenadeExplodedSubscribers == true)
            mask |= 2251799813685248u;
        if (plugins.Values.Any(p => p.JailbirdAttackedOverride || p.Instance.HasJailbirdAttackedSubscribers)
            || extra?.HasJailbirdAttackedSubscribers == true)
            mask |= 4503599627370496u;
        if (plugins.Values.Any(p => p.JailbirdExplodedOverride || p.Instance.HasJailbirdExplodedSubscribers)
            || extra?.HasJailbirdExplodedSubscribers == true)
            mask |= 9007199254740992u;
        if (plugins.Values.Any(p => p.Scp914CycleCompletedOverride || p.Instance.HasScp914CycleCompletedSubscribers)
            || extra?.HasScp914CycleCompletedSubscribers == true)
            mask |= 18014398509481984u;
        if (plugins.Values.Any(p => p.WarheadPanelUnlockedOverride || p.Instance.HasWarheadPanelUnlockedSubscribers)
            || extra?.HasWarheadPanelUnlockedSubscribers == true)
            mask |= 36028797018963968u;
        if (plugins.Values.Any(p => p.VoiceStartedTransmittingOverride || p.Instance.HasVoiceStartedTransmittingSubscribers)
            || extra?.HasVoiceStartedTransmittingSubscribers == true)
            mask |= 72057594037927936u;
        if (plugins.Values.Any(p => p.DryFiredOverride || p.Instance.HasDryFiredSubscribers)
            || extra?.HasDryFiredSubscribers == true)
            mask |= 144115188075855872u;
        if (plugins.Values.Any(p => p.MicroHidExplodedOverride || p.Instance.HasMicroHidExplodedSubscribers)
            || extra?.HasMicroHidExplodedSubscribers == true)
            mask |= 288230376151711744u;
        if (plugins.Values.Any(p => p.MicroHidWindDownOverride || p.Instance.HasMicroHidWindDownSubscribers)
            || extra?.HasMicroHidWindDownSubscribers == true)
            mask |= 576460752303423488u;
        if (plugins.Values.Any(p => p.BeforeCustomEffectAppliedOverride || p.Instance.HasBeforeCustomEffectAppliedSubscribers)
            || extra?.HasBeforeCustomEffectAppliedSubscribers == true)
            mask |= 1152921504606846976u;
        if (plugins.Values.Any(p => p.CustomEffectAppliedOverride || p.Instance.HasCustomEffectAppliedSubscribers)
            || extra?.HasCustomEffectAppliedSubscribers == true)
            mask |= 2305843009213693952u;
        if (plugins.Values.Any(p => p.CustomEffectRemovedOverride || p.Instance.HasCustomEffectRemovedSubscribers)
            || extra?.HasCustomEffectRemovedSubscribers == true)
            mask |= 4611686018427387904u;
        if (plugins.Values.Any(p => p.CustomEffectTickedOverride || p.Instance.HasCustomEffectTickedSubscribers)
            || extra?.HasCustomEffectTickedSubscribers == true)
            mask |= 9223372036854775808u;
        var sink512 = interestSink512;
        if (sink512 != null)
        {
            ulong[] words = new ulong[InterestWords];
            words[0] = mask;
            unsafe
            {
                fixed (ulong* pinned = words)
                    sink512(interest512Context, pinned, (uint)words.Length);
            }
            return;
        }
        var sink = interestSink;
        if (sink != null) sink(interestContext, mask);
    }

    void RebuildIds()
    {
        idsCache = plugins.Keys.Order(StringComparer.Ordinal).ToArray();
        PublishDamageInterest();
    }

    void FlushInterestDirty()
    {
        if (interestDirty) PublishDamageInterest();
    }

    internal void SetInterestSink(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, ulong, void> sink)
    {
        CheckThread();
        if (dispatchDepth != 0) throw new InvalidOperationException("Interest sink setup during a callback is not allowed");
        interestContext = context;
        interestSink = sink;
        RebuildIds();
    }

    internal void ClearInterestSink()
    {
        CheckThread();
        interestContext = IntPtr.Zero;
        interestSink = null;
    }

    internal void SetInterestSink512(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, ulong*, uint, void> sink)
    {
        CheckThread();
        if (dispatchDepth != 0) throw new InvalidOperationException("Interest sink setup during a callback is not allowed");
        interest512Context = context;
        interestSink512 = sink;
        RebuildIds();
    }

    internal void ClearInterestSink512()
    {
        CheckThread();
        interest512Context = IntPtr.Zero;
        interestSink512 = null;
    }

    internal void SetCostSink(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, byte*, int, byte*, int, ulong, void> sink)
    {
        CheckThread();
        if (dispatchDepth != 0) throw new InvalidOperationException("Cost sink setup during a callback is not allowed");
        costContext = context;
        costSink = sink;
    }

    internal void ClearCostSink()
    {
        CheckThread();
        costContext = IntPtr.Zero;
        costSink = null;
    }

    static readonly System.Collections.Concurrent.ConcurrentDictionary<string, byte[]> MeasureBytes = new();

    static byte[] Utf8Cached(string value) =>
        MeasureBytes.GetOrAdd(value, static v => System.Text.Encoding.UTF8.GetBytes(v));

    void Measure(string id, string operation, long started)
    {
        var sink = costSink;
        if (sink == null) return;
        try
        {
            long elapsed = System.Diagnostics.Stopwatch.GetTimestamp() - started;
            ulong nanos = elapsed <= 0 ? 0 : (ulong)((elapsed * 1_000_000_000L) / System.Diagnostics.Stopwatch.Frequency);
            var pluginBytes = Utf8Cached(id);
            var operationBytes = Utf8Cached(operation);
            fixed (byte* plugin = pluginBytes, name = operationBytes)
                sink(costContext, plugin, pluginBytes.Length, name, operationBytes.Length, nanos);
        }
        catch { }
    }

    void CheckThread()
    {
        if (System.Environment.CurrentManagedThreadId != thread) throw new InvalidOperationException("SLForge is restricted to the server thread");
    }
    internal void RetireServiceEventLifetime() => serviceEventLifetime.Retire();

    internal void CheckLifecycle()
    {
        CheckThread();
        if (dispatchDepth != 0) throw new InvalidOperationException("Lifecycle changes during a callback are not allowed");
    }

    // Mirrors slforge_inprocess::resources::is_valid_plugin_id: one short UTF-8 token.
    static bool IsValidId(string? id)
    {
        if (string.IsNullOrEmpty(id) || id is "." or "..") return false;
        if (System.Text.Encoding.UTF8.GetByteCount(id) > 128) return false;
        foreach (var character in id)
        {
            if (char.IsWhiteSpace(character) || char.IsControl(character) || character is '/' or '\\') return false;
        }
        return true;
    }

    static Manifest ReadManifest(string directory)
    {
        return ValidateManifest(JsonSerializer.Deserialize<Manifest>(
            File.ReadAllText(Path.Combine(directory, "plugin.json")), JsonOptions));
    }

    // Shared field semantics; format-specific PE and JSON checks stay in the reader.
    internal static Manifest ValidateManifest(Manifest? manifest)
    {
        if (manifest is null) throw new InvalidDataException("Empty manifest");
        if (!IsValidId(manifest.Id) || string.IsNullOrWhiteSpace(manifest.EntryAssembly) || string.IsNullOrWhiteSpace(manifest.EntryType))
            throw new InvalidDataException("Invalid manifest");
        var dependencies = manifest.Dependencies ?? [];
        if (dependencies.Any(d => !IsValidId(d)) ||
            dependencies.Distinct(StringComparer.Ordinal).Count() != dependencies.Length)
            throw new InvalidDataException($"Invalid or duplicate dependencies in plugin {manifest.Id}");
        var shared = manifest.SharedAssemblies ?? [];
        if (shared.Any(f => f is null || !IsDllName(f)) ||
            shared.Distinct(StringComparer.OrdinalIgnoreCase).Count() != shared.Length)
            throw new InvalidDataException($"Invalid or duplicate sharedAssemblies in plugin {manifest.Id}");
        return manifest;
    }

    internal void LoadScopes(string json)
    {
        CheckLifecycle();
        var configured = JsonSerializer.Deserialize<Scope[]>(json, JsonOptions)
            ?? throw new InvalidDataException("Missing SLForge scopes");
        foreach (var scope in configured) scopes.TryAdd(Path.GetFullPath(scope.Plugins), scope);
        if (scopes.Values.Any(scope => scope.EmbeddedRoot is not null))
        {
            LoadMixedScopes();
            return;
        }
        var pending = new Dictionary<string, (string Dir, Manifest Manifest)>(StringComparer.Ordinal);
        foreach (var root in scopes.Keys)
        {
            if (!Directory.Exists(root)) continue;
            try
            {
                foreach (var directory in Directory.GetDirectories(root).Order(StringComparer.Ordinal))
                {
                    if (!File.Exists(Path.Combine(directory, "plugin.json"))) continue;
                    try
                    {
                        if (new DirectoryInfo(directory).ResolveLinkTarget(false) is not null)
                            throw new InvalidDataException("Plugin directory must be a direct child of its scope");
                        var manifest = ReadManifest(directory);
                        if (!pending.TryAdd(manifest.Id, (directory, manifest)))
                            throw new InvalidDataException($"Duplicate plugin ID {manifest.Id}");
                    }
                    catch (Exception error) { Console.Error.WriteLine($"SLForge discovery {directory}: {error.Message}"); }
                }
            }
            catch (Exception error) { Console.Error.WriteLine($"SLForge discovery {root}: {error.Message}"); }
        }
        while (pending.Count != 0)
        {
            var ready = pending.FirstOrDefault(item =>
                (item.Value.Manifest.Dependencies ?? []).All(plugins.ContainsKey));
            if (ready.Key is null)
            {
                foreach (var (id, item) in pending)
                    Console.Error.WriteLine($"SLForge loading {id}: missing or cyclic dependencies ({string.Join(", ", item.Manifest.Dependencies ?? [])})");
                break;
            }
            pending.Remove(ready.Key);
            try { Load(ready.Value.Dir); }
            catch (Exception error) { Console.Error.WriteLine($"SLForge loading {ready.Key}: {error}"); }
        }
    }

    // Immutable shadow generations allow the installed DLL to be replaced on Windows.
    // Retired directories can remain locked by a live ALC; bound the retained set rather than
    // forcing collection or deleting code still in use. No filesystem watcher in this slice.
    readonly HashSet<string> retiredShadows = new(StringComparer.Ordinal);
    readonly Dictionary<string,List<WeakReference>> shadowContexts = new(StringComparer.Ordinal);
    const int ShadowFileLimit=2048;
    const long ShadowByteLimit=256L*1024*1024;
    const int RetiredShadowLimit=32;

    bool SharedPinned(string path) =>
        shared.Values.Any(s=>s.Assembly.Location.StartsWith(path+Path.DirectorySeparatorChar,StringComparison.Ordinal));

    void RetireShadow(string path)
    {
        // Do not remove files from underneath a surviving collectible context (including on Linux).
        if (shadowContexts.TryGetValue(path,out var contexts))
        {
            contexts.RemoveAll(c=>!c.IsAlive);
            if(contexts.Count!=0) { retiredShadows.Add(path); return; }
        }
        if (SharedPinned(path))
        { retiredShadows.Add(path); return; }
        try { if(Directory.Exists(path)) Directory.Delete(path,true); retiredShadows.Remove(path); shadowContexts.Remove(path); }
        catch(IOException) { retiredShadows.Add(path); }
        catch(UnauthorizedAccessException) { retiredShadows.Add(path); }
    }

    string CopyShadow(string directory)
    {
        foreach(var path in retiredShadows.ToArray()) RetireShadow(path);
        // Shared contracts are process-lifetime by design: their shadows stay pinned
        // forever and must not consume the bounded budget for collectible generations.
        var unpinned = retiredShadows.Count(path=>!SharedPinned(path));
        if(unpinned>=RetiredShadowLimit)
            throw new InvalidOperationException("Too many retained plugin generations; restart required");
        var shadow=Path.Combine(Path.GetTempPath(),"SLForge",System.Environment.ProcessId.ToString(),Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(shadow);
        try
        {
            int count=0;
            long bytes=0;
            var buffer=new byte[64*1024];
            var pending=new Stack<(string Source,string Target)>();
            pending.Push((directory,shadow));
            while(pending.TryPop(out var entry))
            {
                if((File.GetAttributes(entry.Source)&FileAttributes.ReparsePoint)!=0)
                    throw new InvalidDataException("Plugin package contains a reparse point");
                foreach(var source in Directory.EnumerateFileSystemEntries(entry.Source))
                {
                    var attrs=File.GetAttributes(source);
                    if((attrs&FileAttributes.ReparsePoint)!=0 || ++count>ShadowFileLimit)
                        throw new InvalidDataException("Plugin package exceeds file limit or contains a reparse point");
                    var dest=Path.Combine(entry.Target,Path.GetFileName(source));
                    if((attrs&FileAttributes.Directory)!=0) { Directory.CreateDirectory(dest); pending.Push((source,dest)); }
                    else
                    {
                        using var input=new FileStream(source,FileMode.Open,FileAccess.Read,FileShare.Read);
                        long size=input.Length;
                        bytes=checked(bytes+size);
                        if(bytes>ShadowByteLimit) throw new InvalidDataException("Plugin package exceeds byte limit");
                        using var output=new FileStream(dest,FileMode.CreateNew,FileAccess.Write,FileShare.None);
                        long remaining=size;
                        while(remaining>0)
                        {
                            int read=input.Read(buffer,0,(int)Math.Min(buffer.Length,remaining));
                            if(read==0) throw new IOException("Plugin package shrank while staging");
                            output.Write(buffer,0,read); remaining-=read;
                        }
                        if(input.ReadByte()!=-1) throw new IOException("Plugin package grew while staging");
                    }
                }
            }
            return shadow;
        }
        catch { RetireShadow(shadow); throw; }
    }

    sealed record Prepared(AssemblyLoadContext Context,Type Type,Manifest Manifest,string Directory,string Shadow,EmbeddedGeneration? Embedded = null);

    Prepared Prepare(string directory,string shadow,string? replacing)
    {
        var manifest=ReadManifest(shadow);
        if(manifest.ApiVersion!=1 || (replacing is null?plugins.ContainsKey(manifest.Id):manifest.Id!=replacing))
            throw new InvalidOperationException("Unsupported API version or plugin identity");
        foreach(var id in manifest.Dependencies??[])
            if(id==manifest.Id || !plugins.ContainsKey(id)) throw new InvalidOperationException($"Missing or cyclic dependency: {id}");
        if(!IsDllName(manifest.EntryAssembly)) throw new InvalidDataException("Entry assembly must be a DLL file name");
        scopes.TryGetValue(Path.GetDirectoryName(directory)!,out var installation);
        var dependencyDirectories=installation?.Dependencies??[];
        var path=Path.Combine(shadow,manifest.EntryAssembly);
        if (MixedDiscoveryEnabled)
        {
            using var image = File.OpenRead(path);
            var embedded = EmbeddedManifestReader.Read(image,manifest.EntryAssembly);
            if (embedded is not null && !SameManifest(manifest,embedded))
                throw new InvalidDataException("Legacy and embedded manifest disagree.");
        }
        // Shared contracts are deliberately process-lifetime and cannot be hot replaced.
        var context=new PluginLoadContext(path,LoadShared(shadow,dependencyDirectories,manifest.SharedAssemblies??[]),dependencyDirectories);
        if(!shadowContexts.TryGetValue(shadow,out var contexts)) shadowContexts[shadow]=contexts=new();
        contexts.Add(new WeakReference(context));
        try
        {
            var assembly=context.LoadFromAssemblyPath(path);
            var type=assembly.GetType(manifest.EntryType,throwOnError:true)!;
            if(!typeof(Plugin).IsAssignableFrom(type) || type.IsAbstract || type.ContainsGenericParameters || type.GetConstructor(Type.EmptyTypes) is null)
                throw new InvalidDataException("Entry type must be a concrete SDK plugin with a public parameterless constructor");
            return new(context,type,manifest,directory,shadow);
        }
        catch { context.Unload(); throw; }
    }

    void Activate(Prepared prepared)
    {
        var manifest=prepared.Manifest;
        var dir=prepared.Directory;
        Plugin? plugin=null;
        Context? scope=null;
        var generationTag = serviceEventLifetime.NewTag();
        bool enabledEntered=false;
        try
        {
            NegotiatedService.BeginScope(generationTag);
            // Tag exists before construction so even ctor-time subscriptions are bound.
            Plugin? created=null;
            WithTag(generationTag,()=>created=Activator.CreateInstance(prepared.Type) as Plugin ?? throw new InvalidDataException("Entry type is not an SDK plugin"));
            plugin=created!;
            plugin.Id=manifest.Id;
            scope=new Context(this,manifest.Id,plugin);
            scope.GenerationTag=generationTag;
            plugin.Attach(scope);
            PluginObjectTracker.BeginPointLightScope(generationTag);
            SceneObject.BindPlugin(generationTag, plugin.Events);
            Action publishDamage = () => PublishDamageInterest(plugin);
            damageInterestHandlers[plugin] = publishDamage;
            plugin.DamageInterestChanged += publishDamage;
            if (prepared.Embedded is { } embedded)
            {
                var storage = Convert.ToHexString(SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(manifest.Id)));
                plugin.ConfigurationDirectory = Path.GetFullPath(Path.Combine(embedded.Scope.Configs,"embedded",storage));
                plugin.DataDirectory = Path.GetFullPath(Path.Combine(embedded.Scope.Data,"embedded",storage));
            }
            else if(scopes.TryGetValue(Path.GetDirectoryName(dir)!,out var installation))
            {
                var name=Path.GetFileName(dir);
                plugin.ConfigurationDirectory=Path.GetFullPath(Path.Combine(installation.Configs,name));
                plugin.DataDirectory=Path.GetFullPath(Path.Combine(installation.Data,name));
            }
            scope.Registering=true;
            enabledEntered=true;
            plugin.Patches.Damage.Register = patch => RegisterDamagePatch(scope, patch);
            plugin.Patches.Medkit.Register = policy => RegisterMedkitPolicy(scope, policy);
            plugin.Patches.Medkit.RegisterStartAdmission = policy => RegisterMedkitStartAdmission(scope, policy);
            try { WithTag(generationTag,plugin.OnEnabled); }
            finally
            {
                plugin.Patches.Damage.Register = null;
                plugin.Patches.Medkit.Register = null;
                plugin.Patches.Medkit.RegisterStartAdmission = null;
                scope.Registering = false;
            }
            // Fast path: remember whether the legacy virtuals are overridden so events
            // can skip plugins with neither an override nor typed subscribers.
            bool Overrides(string name)=>prepared.Type.GetMethod(name)?.DeclaringType!=typeof(Plugin);
            var roleChangedOverride=Overrides(nameof(Plugin.OnRoleChanged));
            plugins.Add(manifest.Id,new Loaded(prepared.Context,plugin,scope,manifest.Dependencies??[],dir,prepared.Shadow,manifest,roleChangedOverride,generationTag,
                Overrides(nameof(Plugin.OnPlayerAdded)),Overrides(nameof(Plugin.OnPlayerJoined)),Overrides(nameof(Plugin.OnPlayerLeaving)),
                ++loadSequence,Overrides(nameof(Plugin.OnBeforeDamage)),Overrides(nameof(Plugin.OnBeforeRoleChange)),
                Overrides(nameof(Plugin.OnPlayerDied)),Overrides(nameof(Plugin.OnPlayerHealed)),Overrides(nameof(Plugin.OnEffectStateChanged)),
                Overrides(nameof(Plugin.OnConnectionOpening)),Overrides(nameof(Plugin.OnConnectionOpened)),Overrides(nameof(Plugin.OnConnectionClosed)),
                Overrides(nameof(Plugin.OnItemPickedUp)),Overrides(nameof(Plugin.OnItemDropped)),Overrides(nameof(Plugin.OnItemSelected)),Overrides(nameof(Plugin.OnItemRemoved)),
                Overrides(nameof(Plugin.OnItemUseStarted)),Overrides(nameof(Plugin.OnItemUseActivated)),Overrides(nameof(Plugin.OnItemUseCompleted)),Overrides(nameof(Plugin.OnItemUseCancelled)),
                Overrides(nameof(Plugin.OnShotFired)),Overrides(nameof(Plugin.OnAttachmentChanged)),
                Overrides(nameof(Plugin.OnReloadStarted)),Overrides(nameof(Plugin.OnReloadCompleted)),Overrides(nameof(Plugin.OnReloadCancelled)),
                Overrides(nameof(Plugin.OnDoorInteracted)),Overrides(nameof(Plugin.OnElevatorUsed)),Overrides(nameof(Plugin.OnLockerToggled)),
                Overrides(nameof(Plugin.OnRoundStarted)),Overrides(nameof(Plugin.OnRoundEnded)),Overrides(nameof(Plugin.OnWaveSpawned)),Overrides(nameof(Plugin.OnWarheadStarted)),Overrides(nameof(Plugin.OnWarheadDetonated)),
                Overrides(nameof(Plugin.OnAbilityUsed)),
                Overrides(nameof(Plugin.OnGeneratorStarted)),Overrides(nameof(Plugin.OnGeneratorEngaged)),Overrides(nameof(Plugin.OnTeslaShocked)),Overrides(nameof(Plugin.OnDecontaminationPhaseChanged)),
                Overrides(nameof(Plugin.OnPlayerEscaped)),Overrides(nameof(Plugin.OnPlayerTeleported)),Overrides(nameof(Plugin.OnAdminToyInteracted)),Overrides(nameof(Plugin.OnLandlineUsed)),
                Overrides(nameof(Plugin.OnPocketDimensionCaptured)),Overrides(nameof(Plugin.OnPocketDimensionEscaped)),Overrides(nameof(Plugin.OnPocketDimensionFailed)),
                Overrides(nameof(Plugin.OnIntercomUsageStarted)),Overrides(nameof(Plugin.OnIntercomUsageEnded)),Overrides(nameof(Plugin.OnScp914Activated)),
                Overrides(nameof(Plugin.OnThrowableThrown)),Overrides(nameof(Plugin.OnWarheadCancelled)),
                Overrides(nameof(Plugin.OnPlayerHandcuffed)),Overrides(nameof(Plugin.OnPlayerHandcuffsRemoved)),Overrides(nameof(Plugin.OnCassieAnnouncementQueued)),
                Overrides(nameof(Plugin.OnSpectatingTargetChanged)),Overrides(nameof(Plugin.OnRadioToggled)),Overrides(nameof(Plugin.OnWarheadLeverToggled)),
                Overrides(nameof(Plugin.OnGeneratorUnlocked)),Overrides(nameof(Plugin.OnGeneratorDoorToggled)),Overrides(nameof(Plugin.OnGeneratorActivationStopped)),
                Overrides(nameof(Plugin.OnVoiceChannelChanged)),Overrides(nameof(Plugin.OnMuteFlagsChanged)),Overrides(nameof(Plugin.OnRoundRestartRequested)),
                Overrides(nameof(Plugin.OnRoundRestarted)),Overrides(nameof(Plugin.OnScp914KnobChanged)),Overrides(nameof(Plugin.OnGrenadeExploded)),
                Overrides(nameof(Plugin.OnJailbirdAttacked)),Overrides(nameof(Plugin.OnJailbirdExploded)),Overrides(nameof(Plugin.OnScp914CycleCompleted)),
                Overrides(nameof(Plugin.OnWarheadPanelUnlocked)),Overrides(nameof(Plugin.OnVoiceStartedTransmitting)),
                Overrides(nameof(Plugin.OnDryFired)),Overrides(nameof(Plugin.OnMicroHidExploded)),Overrides(nameof(Plugin.OnMicroHidWindDown)),
                Overrides(nameof(Plugin.OnBeforeCustomEffectApplied)),Overrides(nameof(Plugin.OnCustomEffectApplied)),Overrides(nameof(Plugin.OnCustomEffectRemoved)),Overrides(nameof(Plugin.OnCustomEffectTicked)),prepared.Embedded));
            RebuildIds();
        }
        catch
        {
            EndDamagePatchScope(generationTag);
            EndMedkitActivationScope(generationTag);
            EndMedkitStartAdmissionScope(generationTag);
            PluginObjectTracker.EndPointLightScope(generationTag);
            WithTag(generationTag, () => SceneObject.Retire(generationTag));
            NegotiatedService.EndScope(generationTag);
            if(plugin is not null)
            {
                if(damageInterestHandlers.Remove(plugin,out var publishDamage)) plugin.DamageInterestChanged -= publishDamage;
                plugin.OwnerWork.Stop();
                plugin.CancelLifetime();
                plugin.ClearEventSubscriptions();
                plugin.ClearCommandRegistrations();
                if(plugin.ClearCustomEffectRegistrations() > 0)
                {
                    try { SlForgeGame.CustomEffectUnregisterOwner(manifest.Id); }
                    catch(Exception cleanup) { Console.Error.WriteLine($"Plugin {manifest.Id} custom effect cleanup: {cleanup}"); }
                }
                if(plugin.ClearCustomItemRegistrations() > 0)
                {
                    try { SlForgeGame.CustomItemUnregisterOwner(manifest.Id); }
                    catch(Exception cleanup) { Console.Error.WriteLine($"Plugin {manifest.Id} custom item cleanup: {cleanup}"); }
                }
                if(enabledEntered)
                {
                    try { WithTag(generationTag,plugin.OnDisabled); }
                    catch(Exception cleanup) { Console.Error.WriteLine($"Plugin {manifest.Id} cleanup OnDisabled: {cleanup}"); }
                }
                // After OnDisabled, mirroring UnloadCore: anything it subscribed or spawned dies too.
            }
            // Even when construction itself threw, ctor-time subscriptions/spawns
            // under the tag die here (the tag was already stamped by then).
            SlForgeNative.RemoveHandlersTagged(generationTag);
            PluginObjectTracker.DestroyTagged(generationTag);
            RebuildIds();
            if(scope is not null) Remove(scope);
            prepared.Context.Unload();
            throw;
        }
    }

    internal void Load(string directory)
    {
        CheckLifecycle();
        var dir=Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory));
        if (MixedDiscoveryEnabled)
        {
            if (!scopes.ContainsKey(Path.GetDirectoryName(dir)!) ||
                new DirectoryInfo(dir).ResolveLinkTarget(false) is not null)
                throw new InvalidDataException("Mixed explicit legacy load must be a direct child in an authorized scope.");
            var discovered = ReadManifest(dir);
            var selected = RequireUniqueMixedIdentity(discovered.Id,dir);
            if (selected.Embedded is not null) throw new InvalidDataException("Explicit legacy load cannot load a flat DLL.");
            selected.Load();
            return;
        }
        var shadow=CopyShadow(dir);
        try { Activate(Prepare(dir,shadow,null)); }
        catch { RetireShadow(shadow); throw; }
    }

    void EnsureNoDependents(string id)
    {
        var dependent=plugins.FirstOrDefault(p=>p.Value.Dependencies.Contains(id,StringComparer.Ordinal)).Key;
        if(dependent is not null) throw new InvalidOperationException($"Plugin {dependent} depends on {id}");
    }

    void UnloadCore(string id,bool retainShadow)
    {
        EnsureNoDependents(id);
        if(!plugins.Remove(id,out var item)) throw new KeyNotFoundException("Plugin is not loaded");
        if(damageInterestHandlers.Remove(item.Instance,out var publishDamage)) item.Instance.DamageInterestChanged -= publishDamage;
        RebuildIds();
        EndDamagePatchScope(item.GenerationTag);
        EndMedkitActivationScope(item.GenerationTag);
        EndMedkitStartAdmissionScope(item.GenerationTag);
        PluginObjectTracker.EndPointLightScope(item.GenerationTag);
        WithTag(item.GenerationTag, () => SceneObject.Retire(item.GenerationTag));
        NegotiatedService.EndScope(item.GenerationTag);
        item.Instance.OwnerWork.Stop();
        item.Instance.CancelLifetime();
        try { WithTag(item.GenerationTag,item.Instance.OnDisabled); }
        finally
        {
            PluginObjectTracker.DestroyTagged(item.GenerationTag);
            SlForgeNative.RemoveHandlersTagged(item.GenerationTag);
            item.Instance.ClearEventSubscriptions();
            item.Instance.ClearCommandRegistrations();
            if (item.Instance.ClearCustomItemRegistrations() > 0)
            {
                try { SlForgeGame.CustomItemUnregisterOwner(id); }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} custom item cleanup: {error}"); }
            }
            if (item.Instance.ClearCustomEffectRegistrations() > 0)
            {
                try { SlForgeGame.CustomEffectUnregisterOwner(id); }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} custom effect cleanup: {error}"); }
            }
            Remove(item.Scope);
            item.Context.Unload();
            if(!retainShadow) RetireShadow(item.Shadow);
        }
    }

    internal void Unload(string id)
    {
        CheckLifecycle(); UnloadCore(id,false);
    }

    internal void Reload(string id)
    {
        CheckLifecycle();
        if(!plugins.TryGetValue(id,out var old)) throw new KeyNotFoundException("Plugin is not loaded");
        EnsureNoDependents(id);
        if (old.Embedded is { } embedded)
        {
            ReloadEmbedded(id,old,embedded);
            return;
        }
        var discovered = MixedDiscoveryEnabled ? RequireUniqueMixedIdentity(id,old.Directory).Candidate.Manifest : null;
        var shadow=CopyShadow(old.Directory);
        Prepared candidate;
        try
        {
            var manifest=ReadManifest(shadow);
            if (discovered is not null && !SameManifest(discovered,manifest))
                throw new InvalidDataException("Legacy manifest changed between discovery and the staged copy.");
            // Dependency graph and process-lifetime shared contracts are fixed during a reload.
            if(!(manifest.Dependencies??[]).SequenceEqual(old.Manifest.Dependencies??[],StringComparer.Ordinal)
                || !(manifest.SharedAssemblies??[]).SequenceEqual(old.Manifest.SharedAssemblies??[],StringComparer.Ordinal))
                throw new InvalidDataException("Changing dependency/shared contract lists requires explicit unload/load");
            candidate=Prepare(old.Directory,shadow,id);
        }
        catch { RetireShadow(shadow); throw; }
        // Candidate assembly/type validated; the original is still active until this point.
        // OnDisabled and OnEnabled can have irreversible side effects: rollback is a fresh
        // activation of old code, NOT a restoration of arbitrary world or plugin state.
        bool activateAttempted=false;
        try
        {
            UnloadCore(id,true);
            activateAttempted=true;
            Activate(candidate);
        }
        catch(Exception failure)
        {
            if(!activateAttempted) candidate.Context.Unload();
            RetireShadow(shadow);
            try
            {
                if(!plugins.ContainsKey(id)) Activate(Prepare(old.Directory,old.Shadow,null));
            }
            catch(Exception rollback)
            {
                RetireShadow(old.Shadow);
                throw new AggregateException("Reload and old-code reactivation both failed",failure,rollback);
            }
            throw new InvalidOperationException("Reload failed; previous code reactivated (state not restored)",failure);
        }
        RetireShadow(old.Shadow);
    }

    internal bool HasPendingWork()
    {
        CheckThread();
        FlushInterestDirty();
        return dispatchDepth == 0 && plugins.Values.Any(p => p.Instance.OwnerWork.HasPending);
    }

    // Round-robin, at most eight callbacks and a cooperative 0.5ms start budget per drain.
    // One callback may exceed the budget; it cannot safely be preempted in-process.
    int nextOwnerPlugin;
    internal void DrainOwnerWork()
    {
        CheckLifecycle();
        FlushInterestDirty();
        var ids=Ids;
        if(ids.Length==0) return;
        dispatchDepth++;
        try
        {
            var start=System.Diagnostics.Stopwatch.GetTimestamp();
            int executed=0, idle=0;
            while(executed<8 && idle<ids.Length && System.Diagnostics.Stopwatch.GetElapsedTime(start).TotalMilliseconds<0.5)
            {
                int index=nextOwnerPlugin % ids.Length;
                nextOwnerPlugin=(index+1)%ids.Length;
                var id=ids[index];
                var started=System.Diagnostics.Stopwatch.GetTimestamp();
                Exception? workError=null;
                bool ran=false;
                WithTag(plugins[id].GenerationTag,()=>ran=plugins[id].Instance.OwnerWork.DrainOne(out workError));
                if(ran)
                {
                    if(workError is not null)
                        Console.Error.WriteLine($"Plugin {id} owner work: {workError}");
                    executed++; idle=0; Measure(id,"owner_work",started);
                }
                else idle++;
            }
        }
        finally { dispatchDepth--; }
    }

    internal void Connection(int kind, int connectionId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var value = new ConnectionEvent(connectionId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                bool hasOverride = kind == 1 ? item.ConnectionOpenedOverride : item.ConnectionClosedOverride;
                bool hasSubscribers = kind == 1 ? item.Instance.HasConnectionOpenedSubscribers : item.Instance.HasConnectionClosedSubscribers;
                if (kind is not (1 or 2)) throw new ArgumentOutOfRangeException(nameof(kind));
                if (!hasOverride && !hasSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    var plugin = item.Instance;
                    using (new TagScope(item.GenerationTag))
                    {
                        if (kind == 1)
                        {
                            plugin.DispatchConnectionOpenedTyped(value);
                            if (item.ConnectionOpenedOverride) plugin.OnConnectionOpened(value);
                        }
                        else
                        {
                            plugin.DispatchConnectionClosedTyped(value);
                            if (item.ConnectionClosedOverride) plugin.OnConnectionClosed(value);
                        }
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} connection event: {error}"); }
                finally { Measure(id, kind == 1 ? "connection_opened" : "connection_closed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ConnectionOpening(ref NativeConnectionOpening value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var staged = value;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ConnectionOpeningOverride && !item.Instance.HasConnectionOpeningSubscribers) continue;
                var args = new ConnectionOpeningEvent(staged.ConnectionId, staged.Cancelled != 0);
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchConnectionOpeningTyped(args);
                        if (item.ConnectionOpeningOverride)
                        {
                            bool snapshot = args.IsCancelled;
                            try { item.Instance.OnConnectionOpening(args); }
                            catch (Exception error)
                            {
                                args.RestoreState(snapshot);
                                Console.Error.WriteLine($"Plugin {id} connection-opening virtual: {error}");
                            }
                        }
                    }
                    // Sticky across plugins (monotonic commit).
                    if (args.IsCancelled) staged.Cancelled = 1;
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} connection opening: {error}"); }
                finally { Measure(id, "connection_opening", started); }
            }
            value = staged;
        }
        finally { dispatchDepth--; }
    }

    internal void Player(int kind, int connection, uint netId, int playerId, ulong incarnation)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            if (kind == 3) PluginObjectTracker.ForgetRecipient(netId);
            var value = new PlayerEvent(connection, netId, playerId, incarnation);
            foreach (var id in Ids)
            {
                var item=plugins[id];
                var hasOverride = kind switch
                {
                    1 => item.PlayerAddedOverride,
                    2 => item.PlayerJoinedOverride,
                    3 => item.PlayerLeavingOverride,
                    _ => throw new ArgumentOutOfRangeException(nameof(kind)),
                };
                if(!hasOverride && !item.Instance.HasPlayerSubscribers(kind)) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    var plugin = item.Instance;
                    using (new TagScope(item.GenerationTag))
                    {
                        plugin.DispatchPlayerTyped(kind,value);
                        if (kind == 1 && item.PlayerAddedOverride) plugin.OnPlayerAdded(value);
                        else if (kind == 2 && item.PlayerJoinedOverride) plugin.OnPlayerJoined(value);
                        else if (kind == 3 && item.PlayerLeavingOverride) plugin.OnPlayerLeaving(value);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player event: {error}"); }
                finally { Measure(id, kind switch { 1 => "player_added", 2 => "player_joined", 3 => "player_leaving", _ => "player_event" }, started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RoleChanged(RoleChangedEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            foreach (var id in Ids)
            {
                var item=plugins[id];
                if(!item.RoleChangedOverride && !item.Instance.HasRoleChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    // Typed subscribers (priority order) run before the legacy virtual override.
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRoleChangedTyped(value);
                        if(item.RoleChangedOverride) item.Instance.OnRoleChanged(value);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} role changed: {error}"); }
                finally { Measure(id, "role_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal bool PluginCommand(string name, string[] args, int senderKind, int connectionId, ulong incarnation, ulong permissions, int mode, out string? response)
    {
        CheckThread();
        response = null;
        if (senderKind is < 0 or > 3) throw new ArgumentOutOfRangeException(nameof(senderKind));
        if (mode is < 0 or > 2) throw new ArgumentOutOfRangeException(nameof(mode));
        if (mode == 2)
        {
            // List query: primary names of every live registration, sorted unique.
            var names = plugins.Values
                .SelectMany(p => p.Instance.CommandNames)
                .Distinct(StringComparer.Ordinal)
                .OrderBy(n => n, StringComparer.Ordinal)
                .ToArray();
            response = string.Join("\n", names);
            return names.Length != 0;
        }
        var context = new PluginCommandContext(name, args, (CommandSenderKind)senderKind,
            connectionId >= 0 ? connectionId : null, incarnation, permissions);
        dispatchDepth++;
        try
        {
            // First loaded plugin claiming the name wins (load sequence, not ID order).
            foreach (var item in plugins.Values.OrderBy(p => p.Sequence))
            {
                var id = item.Scope.Id;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                bool handled = false;
                string? capturedResponse = null;
                try
                {
                    if (mode == 1)
                    {
                        // Permission query: claim lookup only, handler never runs.
                        handled = item.Instance.TryGetCommandPermission(context.Name, out var permission);
                        capturedResponse = permission;
                    }
                    else
                    {
                        WithTag(item.GenerationTag,()=>handled = item.Instance.TryDispatchCommand(context, out capturedResponse));
                    }
                    response = capturedResponse;
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} command: {error}"); }
                finally { Measure(id, "plugin_command", started); }
                if (handled) return true;
            }
            return false;
        }
        finally { dispatchDepth--; }
    }

    /// <summary>Staged before-role-change dispatch: typed handlers then virtual per
    /// plugin, mutations validated per step, cancellation sticky.</summary>
    internal void BeforeRoleChange(ref NativeBeforeRoleChange value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var stagedRole = value.NewRole;
            var stagedFlags = value.Flags;
            bool cancelled = value.Cancelled != 0;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.BeforeRoleOverride && !item.Instance.HasBeforeRoleSubscribers) continue;
                var args = new BeforeRoleChangeEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                    (RoleTypeId)value.PreviousRole, (RoleTypeId)stagedRole,
                    RoleSpawnFlagsWire.FromWireByte((byte)stagedFlags), value.Reason, cancelled);
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchBeforeRoleChangeTyped(args);
                        if (item.BeforeRoleOverride)
                        {
                            var snapshot = (args.NewRole, args.SpawnFlags, args.IsCancelled);
                            try { item.Instance.OnBeforeRoleChange(args); }
                            catch (Exception error)
                            {
                                args.RestoreState(snapshot.NewRole, snapshot.SpawnFlags, snapshot.IsCancelled);
                                Console.Error.WriteLine($"Plugin {id} before-role-change virtual: {error}");
                            }
                        }
                    }
                    // Cancel is sticky and commits even when role/flags are invalid.
                    if (args.IsCancelled) cancelled = true;
                    int newRole = (int)args.NewRole;
                    byte flags = RoleSpawnFlagsWire.ToWireByte(args.SpawnFlags);
                    if (newRole is < -128 or > 127)
                        throw new ArgumentOutOfRangeException(nameof(args.NewRole), "Role does not fit the wire format");
                    stagedRole = newRole;
                    stagedFlags = flags;
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} before role change: {error}"); }
                finally { Measure(id, "before_role_change", started); }
            }
            value.NewRole = stagedRole;
            value.Flags = stagedFlags;
            value.Cancelled = cancelled ? 1 : 0;
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerDied(NativePlayerDied value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerDiedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.HasAttacker != 0 ? value.Attacker : null, (DamageKind)value.KindTag,
                (DamageTranslation)value.Translation, value.Damage,
                value.AttackerNetId, value.AttackerPlayerId, value.AttackerIncarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.DiedOverride && !item.Instance.HasDiedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchDiedTyped(args);
                        if (item.DiedOverride) item.Instance.OnPlayerDied(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player died: {error}"); }
                finally { Measure(id, "player_died", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerHealed(NativePlayerHealed value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerHealedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Amount, value.HealthAfter);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.HealedOverride && !item.Instance.HasHealedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchHealedTyped(args);
                        if (item.HealedOverride) item.Instance.OnPlayerHealed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player healed: {error}"); }
                finally { Measure(id, "player_healed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void EffectStateChanged(NativeEffectStateChanged value, string effectName)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new EffectStateChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                effectName, (byte)value.Intensity, value.Enabled != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.EffectOverride && !item.Instance.HasEffectSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchEffectTyped(args);
                        if (item.EffectOverride) item.Instance.OnEffectStateChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} effect changed: {error}"); }
                finally { Measure(id, "effect_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemPickedUp(NativeItemEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemPickedUpEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.PickupNetId, value.FromLocker != 0, (ItemPickupSource)value.Source);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemPickedUpOverride && !item.Instance.HasItemPickedUpSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemPickedUpTyped(args);
                        if (item.ItemPickedUpOverride) item.Instance.OnItemPickedUp(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item picked up: {error}"); }
                finally { Measure(id, "item_picked_up", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemDropped(NativeItemEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemDroppedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.PickupNetId, (ItemDropReason)value.Reason);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemDroppedOverride && !item.Instance.HasItemDroppedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemDroppedTyped(args);
                        if (item.ItemDroppedOverride) item.Instance.OnItemDropped(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item dropped: {error}"); }
                finally { Measure(id, "item_dropped", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemSelected(NativeItemEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemSelectedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.PreviousSerial, (ItemTypeId)value.PreviousType, value.Serial, (ItemTypeId)value.ItemType);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemSelectedOverride && !item.Instance.HasItemSelectedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemSelectedTyped(args);
                        if (item.ItemSelectedOverride) item.Instance.OnItemSelected(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item selected: {error}"); }
                finally { Measure(id, "item_selected", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemRemoved(NativeItemEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemRemovedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, (ItemRemovalCause)value.Cause);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemRemovedOverride && !item.Instance.HasItemRemovedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemRemovedTyped(args);
                        if (item.ItemRemovedOverride) item.Instance.OnItemRemoved(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item removed: {error}"); }
                finally { Measure(id, "item_removed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemUseStarted(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemUseStartedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemUseStartedOverride && !item.Instance.HasItemUseStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemUseStartedTyped(args);
                        if (item.ItemUseStartedOverride) item.Instance.OnItemUseStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item use started: {error}"); }
                finally { Measure(id, "item_use_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemUseActivated(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemUseActivatedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemUseActivatedOverride && !item.Instance.HasItemUseActivatedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemUseActivatedTyped(args);
                        if (item.ItemUseActivatedOverride) item.Instance.OnItemUseActivated(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item use activated: {error}"); }
                finally { Measure(id, "item_use_activated", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemUseCompleted(NativeItemUse value, string? typeId = null, string? state = null,
        ulong generation = 0, ulong typeGeneration = 0)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemUseCompletedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, typeId, state, generation, typeGeneration);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemUseCompletedOverride && !item.Instance.HasItemUseCompletedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemUseCompletedTyped(args);
                        if (item.ItemUseCompletedOverride) item.Instance.OnItemUseCompleted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item use completed: {error}"); }
                finally { Measure(id, "item_use_completed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ItemUseCancelled(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ItemUseCancelledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ItemUseCancelledOverride && !item.Instance.HasItemUseCancelledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchItemUseCancelledTyped(args);
                        if (item.ItemUseCancelledOverride) item.Instance.OnItemUseCancelled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} item use cancelled: {error}"); }
                finally { Measure(id, "item_use_cancelled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ShotFired(NativeShotFired value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ShotFiredEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, (ItemTypeId)value.AmmoType, value.Bullets);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ShotFiredOverride && !item.Instance.HasShotFiredSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchShotFiredTyped(args);
                        if (item.ShotFiredOverride) item.Instance.OnShotFired(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} shot fired: {error}"); }
                finally { Measure(id, "shot_fired", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void AttachmentChanged(NativeAttachmentChanged value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new AttachmentChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.OldCode, value.NewCode);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.AttachmentChangedOverride && !item.Instance.HasAttachmentChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchAttachmentChangedTyped(args);
                        if (item.AttachmentChangedOverride) item.Instance.OnAttachmentChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} attachment changed: {error}"); }
                finally { Measure(id, "attachment_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ReloadStarted(NativeReloadEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ReloadStartedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.Unloading != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ReloadStartedOverride && !item.Instance.HasReloadStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchReloadStartedTyped(args);
                        if (item.ReloadStartedOverride) item.Instance.OnReloadStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} reload started: {error}"); }
                finally { Measure(id, "reload_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ReloadCompleted(NativeReloadEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ReloadCompletedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.Unloading != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ReloadCompletedOverride && !item.Instance.HasReloadCompletedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchReloadCompletedTyped(args);
                        if (item.ReloadCompletedOverride) item.Instance.OnReloadCompleted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} reload completed: {error}"); }
                finally { Measure(id, "reload_completed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ReloadCancelled(NativeReloadEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ReloadCancelledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.Unloading != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ReloadCancelledOverride && !item.Instance.HasReloadCancelledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchReloadCancelledTyped(args);
                        if (item.ReloadCancelledOverride) item.Instance.OnReloadCancelled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} reload cancelled: {error}"); }
                finally { Measure(id, "reload_cancelled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void DoorInteracted(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new DoorInteractedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.ColliderId, value.Opened != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.DoorInteractedOverride && !item.Instance.HasDoorInteractedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchDoorInteractedTyped(args);
                        if (item.DoorInteractedOverride) item.Instance.OnDoorInteracted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} door interacted: {error}"); }
                finally { Measure(id, "door_interacted", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ElevatorUsed(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ElevatorUsedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.ColliderId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ElevatorUsedOverride && !item.Instance.HasElevatorUsedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchElevatorUsedTyped(args);
                        if (item.ElevatorUsedOverride) item.Instance.OnElevatorUsed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} elevator used: {error}"); }
                finally { Measure(id, "elevator_used", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void LockerToggled(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new LockerToggledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.Chamber, value.ColliderId, value.Opened != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.LockerToggledOverride && !item.Instance.HasLockerToggledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchLockerToggledTyped(args);
                        if (item.LockerToggledOverride) item.Instance.OnLockerToggled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} locker toggled: {error}"); }
                finally { Measure(id, "locker_toggled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RoundStarted(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new RoundStartedEvent(value.PlayersSpawned);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.RoundStartedOverride && !item.Instance.HasRoundStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRoundStartedTyped(args);
                        if (item.RoundStartedOverride) item.Instance.OnRoundStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} round started: {error}"); }
                finally { Measure(id, "round_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RoundEnded(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new RoundEndedEvent((RoundWinner)value.Winner);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.RoundEndedOverride && !item.Instance.HasRoundEndedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRoundEndedTyped(args);
                        if (item.RoundEndedOverride) item.Instance.OnRoundEnded(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} round ended: {error}"); }
                finally { Measure(id, "round_ended", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WaveSpawned(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new WaveSpawnedEvent((WaveKind)value.Wave, value.Spawned);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WaveSpawnedOverride && !item.Instance.HasWaveSpawnedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWaveSpawnedTyped(args);
                        if (item.WaveSpawnedOverride) item.Instance.OnWaveSpawned(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} wave spawned: {error}"); }
                finally { Measure(id, "wave_spawned", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WarheadStarted(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new WarheadStartedEvent(value.Automatic != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WarheadStartedOverride && !item.Instance.HasWarheadStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWarheadStartedTyped(args);
                        if (item.WarheadStartedOverride) item.Instance.OnWarheadStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} warhead started: {error}"); }
                finally { Measure(id, "warhead_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WarheadDetonated(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new WarheadDetonatedEvent();
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WarheadDetonatedOverride && !item.Instance.HasWarheadDetonatedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWarheadDetonatedTyped(args);
                        if (item.WarheadDetonatedOverride) item.Instance.OnWarheadDetonated(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} warhead detonated: {error}"); }
                finally { Measure(id, "warhead_detonated", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void AbilityUsed(NativeAbilityUsed value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new AbilityUsedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (RoleTypeId)value.Role, value.AbilityIndex);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.AbilityUsedOverride && !item.Instance.HasAbilityUsedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchAbilityUsedTyped(args);
                        if (item.AbilityUsedOverride) item.Instance.OnAbilityUsed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} ability used: {error}"); }
                finally { Measure(id, "ability_used", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GeneratorStarted(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new GeneratorStartedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.ColliderId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GeneratorStartedOverride && !item.Instance.HasGeneratorStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGeneratorStartedTyped(args);
                        if (item.GeneratorStartedOverride) item.Instance.OnGeneratorStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} generator started: {error}"); }
                finally { Measure(id, "generator_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GeneratorEngaged(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? actor = value.ConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation)
                : null;
            var args = new GeneratorEngagedEvent(value.TargetNetId, actor);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GeneratorEngagedOverride && !item.Instance.HasGeneratorEngagedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGeneratorEngagedTyped(args);
                        if (item.GeneratorEngagedOverride) item.Instance.OnGeneratorEngaged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} generator engaged: {error}"); }
                finally { Measure(id, "generator_engaged", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void TeslaShocked(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new TeslaShockedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.TeslaShockedOverride && !item.Instance.HasTeslaShockedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchTeslaShockedTyped(args);
                        if (item.TeslaShockedOverride) item.Instance.OnTeslaShocked(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} tesla shocked: {error}"); }
                finally { Measure(id, "tesla_shocked", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void DecontaminationPhaseChanged(NativeDecontaminationPhase value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new DecontaminationPhaseChangedEvent(value.PhaseIndex, value.Elapsed);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.DecontaminationPhaseChangedOverride && !item.Instance.HasDecontaminationPhaseChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchDecontaminationPhaseChangedTyped(args);
                        if (item.DecontaminationPhaseChangedOverride) item.Instance.OnDecontaminationPhaseChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} decontamination phase changed: {error}"); }
                finally { Measure(id, "decontamination_phase_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerEscaped(NativePlayerEscaped value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerEscapedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (EscapeScenario)value.Scenario, (RoleTypeId)value.NewRole);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PlayerEscapedOverride && !item.Instance.HasPlayerEscapedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPlayerEscapedTyped(args);
                        if (item.PlayerEscapedOverride) item.Instance.OnPlayerEscaped(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player escaped: {error}"); }
                finally { Measure(id, "player_escaped", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerTeleported(NativePlayerTeleported value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerTeleportedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                new System.Numerics.Vector3(value.FromX, value.FromY, value.FromZ),
                new System.Numerics.Vector3(value.ToX, value.ToY, value.ToZ));
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PlayerTeleportedOverride && !item.Instance.HasPlayerTeleportedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPlayerTeleportedTyped(args);
                        if (item.PlayerTeleportedOverride) item.Instance.OnPlayerTeleported(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player teleported: {error}"); }
                finally { Measure(id, "player_teleported", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void AdminToyInteracted(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new AdminToyInteractedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.ColliderId, value.Opened != 0, value.Chamber != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.AdminToyInteractedOverride && !item.Instance.HasAdminToyInteractedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchAdminToyInteractedTyped(args);
                        if (item.AdminToyInteractedOverride) item.Instance.OnAdminToyInteracted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} admin toy interacted: {error}"); }
                finally { Measure(id, "admin_toy_interacted", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void LandlineUsed(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new LandlineUsedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, (LandlinePhoneState)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.LandlineUsedOverride && !item.Instance.HasLandlineUsedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchLandlineUsedTyped(args);
                        if (item.LandlineUsedOverride) item.Instance.OnLandlineUsed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} landline used: {error}"); }
                finally { Measure(id, "landline_used", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PocketDimensionCaptured(NativePocketDimension value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? attacker = value.AttackerConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.AttackerConnectionId, value.AttackerNetId, value.AttackerPlayerId, value.AttackerIncarnation)
                : null;
            var args = new PocketDimensionCapturedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                attacker?.ConnectionId, value.AttackerNetId, value.AttackerPlayerId, value.AttackerIncarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PocketDimensionCapturedOverride && !item.Instance.HasPocketDimensionCapturedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPocketDimensionCapturedTyped(args);
                        if (item.PocketDimensionCapturedOverride) item.Instance.OnPocketDimensionCaptured(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} pocket dimension captured: {error}"); }
                finally { Measure(id, "pocket_dimension_captured", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PocketDimensionEscaped(NativePocketDimension value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PocketDimensionEscapedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PocketDimensionEscapedOverride && !item.Instance.HasPocketDimensionEscapedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPocketDimensionEscapedTyped(args);
                        if (item.PocketDimensionEscapedOverride) item.Instance.OnPocketDimensionEscaped(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} pocket dimension escaped: {error}"); }
                finally { Measure(id, "pocket_dimension_escaped", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PocketDimensionFailed(NativePocketDimension value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PocketDimensionFailedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PocketDimensionFailedOverride && !item.Instance.HasPocketDimensionFailedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPocketDimensionFailedTyped(args);
                        if (item.PocketDimensionFailedOverride) item.Instance.OnPocketDimensionFailed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} pocket dimension failed: {error}"); }
                finally { Measure(id, "pocket_dimension_failed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void IntercomUsageStarted(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new IntercomUsageStartedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.IntercomUsageStartedOverride && !item.Instance.HasIntercomUsageStartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchIntercomUsageStartedTyped(args);
                        if (item.IntercomUsageStartedOverride) item.Instance.OnIntercomUsageStarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} intercom usage started: {error}"); }
                finally { Measure(id, "intercom_usage_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void IntercomUsageEnded(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new IntercomUsageEndedEvent();
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.IntercomUsageEndedOverride && !item.Instance.HasIntercomUsageEndedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchIntercomUsageEndedTyped(args);
                        if (item.IntercomUsageEndedOverride) item.Instance.OnIntercomUsageEnded(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} intercom usage ended: {error}"); }
                finally { Measure(id, "intercom_usage_ended", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void Scp914Activated(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new Scp914ActivatedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (Scp914Setting)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Scp914ActivatedOverride && !item.Instance.HasScp914ActivatedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchScp914ActivatedTyped(args);
                        if (item.Scp914ActivatedOverride) item.Instance.OnScp914Activated(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} scp914 activated: {error}"); }
                finally { Measure(id, "scp914_activated", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void ThrowableThrown(NativeThrowableThrown value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new ThrowableThrownEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType, value.ProjectileNetId,
                value.Full != 0, value.Cooked != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.ThrowableThrownOverride && !item.Instance.HasThrowableThrownSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchThrowableThrownTyped(args);
                        if (item.ThrowableThrownOverride) item.Instance.OnThrowableThrown(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} throwable thrown: {error}"); }
                finally { Measure(id, "throwable_thrown", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WarheadCancelled(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? actor = value.ConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation)
                : null;
            var args = new WarheadCancelledEvent(actor);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WarheadCancelledOverride && !item.Instance.HasWarheadCancelledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWarheadCancelledTyped(args);
                        if (item.WarheadCancelledOverride) item.Instance.OnWarheadCancelled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} warhead cancelled: {error}"); }
                finally { Measure(id, "warhead_cancelled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerHandcuffed(NativePocketDimension value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerHandcuffedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.AttackerConnectionId >= 0 ? value.AttackerConnectionId : null,
                value.AttackerNetId, value.AttackerPlayerId, value.AttackerIncarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PlayerHandcuffedOverride && !item.Instance.HasPlayerHandcuffedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPlayerHandcuffedTyped(args);
                        if (item.PlayerHandcuffedOverride) item.Instance.OnPlayerHandcuffed(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player handcuffed: {error}"); }
                finally { Measure(id, "player_handcuffed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void PlayerHandcuffsRemoved(NativePocketDimension value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new PlayerHandcuffsRemovedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (HandcuffsRemovedCause)value.AttackerPlayerId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.PlayerHandcuffsRemovedOverride && !item.Instance.HasPlayerHandcuffsRemovedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchPlayerHandcuffsRemovedTyped(args);
                        if (item.PlayerHandcuffsRemovedOverride) item.Instance.OnPlayerHandcuffsRemoved(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} player handcuffs removed: {error}"); }
                finally { Measure(id, "player_handcuffs_removed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void CassieAnnouncementQueued(NativeCassieQueued value, string content)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new CassieAnnouncementQueuedEvent(content, value.Background != 0,
                (CassieSubtitleMode)value.SubtitlesMode, value.Priority);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.CassieAnnouncementQueuedOverride && !item.Instance.HasCassieAnnouncementQueuedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchCassieAnnouncementQueuedTyped(args);
                        if (item.CassieAnnouncementQueuedOverride) item.Instance.OnCassieAnnouncementQueued(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} cassie announcement queued: {error}"); }
                finally { Measure(id, "cassie_announcement_queued", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void SpectatingTargetChanged(NativeSpectatingTargetChanged value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? target = value.NewTargetConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.NewTargetConnectionId, value.NewTargetNetId, value.NewTargetPlayerId, value.NewTargetIncarnation)
                : null;
            PlayerIncarnationIdentity? previous = value.PreviousTargetConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.PreviousTargetConnectionId, value.PreviousTargetNetId, value.PreviousTargetPlayerId, value.PreviousTargetIncarnation)
                : null;
            var args = new SpectatingTargetChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.PreviousTargetNetId, value.NewTargetNetId, target, previous);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.SpectatingTargetChangedOverride && !item.Instance.HasSpectatingTargetChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchSpectatingTargetChangedTyped(args);
                        if (item.SpectatingTargetChangedOverride) item.Instance.OnSpectatingTargetChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} spectating target changed: {error}"); }
                finally { Measure(id, "spectating_target_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RadioToggled(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new RadioToggledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.Opened != 0, (RadioRange)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.RadioToggledOverride && !item.Instance.HasRadioToggledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRadioToggledTyped(args);
                        if (item.RadioToggledOverride) item.Instance.OnRadioToggled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} radio toggled: {error}"); }
                finally { Measure(id, "radio_toggled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WarheadLeverToggled(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new WarheadLeverToggledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.Opened != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WarheadLeverToggledOverride && !item.Instance.HasWarheadLeverToggledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWarheadLeverToggledTyped(args);
                        if (item.WarheadLeverToggledOverride) item.Instance.OnWarheadLeverToggled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} warhead lever toggled: {error}"); }
                finally { Measure(id, "warhead_lever_toggled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GeneratorUnlocked(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new GeneratorUnlockedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GeneratorUnlockedOverride && !item.Instance.HasGeneratorUnlockedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGeneratorUnlockedTyped(args);
                        if (item.GeneratorUnlockedOverride) item.Instance.OnGeneratorUnlocked(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} generator unlocked: {error}"); }
                finally { Measure(id, "generator_unlocked", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GeneratorDoorToggled(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new GeneratorDoorToggledEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.Opened != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GeneratorDoorToggledOverride && !item.Instance.HasGeneratorDoorToggledSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGeneratorDoorToggledTyped(args);
                        if (item.GeneratorDoorToggledOverride) item.Instance.OnGeneratorDoorToggled(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} generator door toggled: {error}"); }
                finally { Measure(id, "generator_door_toggled", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GeneratorActivationStopped(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new GeneratorActivationStoppedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId, value.Opened != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GeneratorActivationStoppedOverride && !item.Instance.HasGeneratorActivationStoppedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGeneratorActivationStoppedTyped(args);
                        if (item.GeneratorActivationStoppedOverride) item.Instance.OnGeneratorActivationStopped(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} generator activation stopped: {error}"); }
                finally { Measure(id, "generator_activation_stopped", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void VoiceChannelChanged(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new VoiceChannelChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (VoiceChannel)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.VoiceChannelChangedOverride && !item.Instance.HasVoiceChannelChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchVoiceChannelChangedTyped(args);
                        if (item.VoiceChannelChangedOverride) item.Instance.OnVoiceChannelChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} voice channel changed: {error}"); }
                finally { Measure(id, "voice_channel_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void MuteFlagsChanged(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new MuteFlagsChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (VoiceMuteFlags)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.MuteFlagsChangedOverride && !item.Instance.HasMuteFlagsChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchMuteFlagsChangedTyped(args);
                        if (item.MuteFlagsChangedOverride) item.Instance.OnMuteFlagsChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} mute flags changed: {error}"); }
                finally { Measure(id, "mute_flags_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RoundRestartRequested(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new RoundRestartRequestedEvent(value.Automatic != 0);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.RoundRestartRequestedOverride && !item.Instance.HasRoundRestartRequestedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRoundRestartRequestedTyped(args);
                        if (item.RoundRestartRequestedOverride) item.Instance.OnRoundRestartRequested(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} round restart requested: {error}"); }
                finally { Measure(id, "round_restart_requested", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void RoundRestarted(NativeRoundEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new RoundRestartedEvent();
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.RoundRestartedOverride && !item.Instance.HasRoundRestartedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchRoundRestartedTyped(args);
                        if (item.RoundRestartedOverride) item.Instance.OnRoundRestarted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} round restarted: {error}"); }
                finally { Measure(id, "round_restarted", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void Scp914KnobChanged(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new Scp914KnobChangedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                (Scp914Setting)value.ColliderId, (Scp914Setting)value.Chamber);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Scp914KnobChangedOverride && !item.Instance.HasScp914KnobChangedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchScp914KnobChangedTyped(args);
                        if (item.Scp914KnobChangedOverride) item.Instance.OnScp914KnobChanged(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} scp914 knob changed: {error}"); }
                finally { Measure(id, "scp914_knob_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void GrenadeExploded(NativeGrenadeExploded value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? attacker = value.AttackerConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.AttackerConnectionId, value.AttackerNetId, value.AttackerPlayerId, value.AttackerIncarnation)
                : null;
            var args = new GrenadeExplodedEvent(attacker,
                new System.Numerics.Vector3(value.PositionX, value.PositionY, value.PositionZ));
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.GrenadeExplodedOverride && !item.Instance.HasGrenadeExplodedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchGrenadeExplodedTyped(args);
                        if (item.GrenadeExplodedOverride) item.Instance.OnGrenadeExploded(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} grenade exploded: {error}"); }
                finally { Measure(id, "grenade_exploded", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void JailbirdAttacked(NativeJailbirdAttacked value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new JailbirdAttackedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, value.Charged != 0, value.HitPlayer != 0, value.Damage);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.JailbirdAttackedOverride && !item.Instance.HasJailbirdAttackedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchJailbirdAttackedTyped(args);
                        if (item.JailbirdAttackedOverride) item.Instance.OnJailbirdAttacked(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} jailbird attacked: {error}"); }
                finally { Measure(id, "jailbird_attacked", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void JailbirdExploded(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new JailbirdExplodedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.JailbirdExplodedOverride && !item.Instance.HasJailbirdExplodedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchJailbirdExplodedTyped(args);
                        if (item.JailbirdExplodedOverride) item.Instance.OnJailbirdExploded(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} jailbird exploded: {error}"); }
                finally { Measure(id, "jailbird_exploded", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void Scp914CycleCompleted(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            PlayerIncarnationIdentity? actor = value.ConnectionId >= 0
                ? new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation)
                : null;
            var args = new Scp914CycleCompletedEvent(actor, (Scp914Setting)value.Chamber, value.ColliderId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Scp914CycleCompletedOverride && !item.Instance.HasScp914CycleCompletedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchScp914CycleCompletedTyped(args);
                        if (item.Scp914CycleCompletedOverride) item.Instance.OnScp914CycleCompleted(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} scp914 cycle completed: {error}"); }
                finally { Measure(id, "scp914_cycle_completed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void WarheadPanelUnlocked(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new WarheadPanelUnlockedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.TargetNetId);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.WarheadPanelUnlockedOverride && !item.Instance.HasWarheadPanelUnlockedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchWarheadPanelUnlockedTyped(args);
                        if (item.WarheadPanelUnlockedOverride) item.Instance.OnWarheadPanelUnlocked(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} warhead panel unlocked: {error}"); }
                finally { Measure(id, "warhead_panel_unlocked", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void VoiceStartedTransmitting(NativeWorldEvent value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new VoiceStartedTransmittingEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.VoiceStartedTransmittingOverride && !item.Instance.HasVoiceStartedTransmittingSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchVoiceStartedTransmittingTyped(args);
                        if (item.VoiceStartedTransmittingOverride) item.Instance.OnVoiceStartedTransmitting(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} voice started transmitting: {error}"); }
                finally { Measure(id, "voice_started_transmitting", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void DryFired(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new DryFiredEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, (ItemTypeId)value.ItemType);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.DryFiredOverride && !item.Instance.HasDryFiredSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchDryFiredTyped(args);
                        if (item.DryFiredOverride) item.Instance.OnDryFired(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} dry fired: {error}"); }
                finally { Measure(id, "dry_fired", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void MicroHidExploded(NativeItemUse value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new MicroHidExplodedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.MicroHidExplodedOverride && !item.Instance.HasMicroHidExplodedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchMicroHidExplodedTyped(args);
                        if (item.MicroHidExplodedOverride) item.Instance.OnMicroHidExploded(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} microhid exploded: {error}"); }
                finally { Measure(id, "microhid_exploded", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void MicroHidWindDown(NativeJailbirdAttacked value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new MicroHidWindDownEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Serial, value.Damage);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.MicroHidWindDownOverride && !item.Instance.HasMicroHidWindDownSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchMicroHidWindDownTyped(args);
                        if (item.MicroHidWindDownOverride) item.Instance.OnMicroHidWindDown(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} microhid wind down: {error}"); }
                finally { Measure(id, "microhid_wind_down", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void BeforeCustomEffectApplied(ref NativeCustomEffectBefore value, string typeId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var staged = value;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.BeforeCustomEffectAppliedOverride && !item.Instance.HasBeforeCustomEffectAppliedSubscribers) continue;
                var args = new BeforeCustomEffectAppliedEvent(staged.ConnectionId, staged.NetId, staged.PlayerId, staged.Incarnation,
                    typeId, staged.Intensity, staged.Duration, staged.HealPerSec, staged.Cancelled != 0);
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    var incoming = (args.Intensity, args.DurationSeconds, args.HealPerSecond);
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchBeforeCustomEffectAppliedTyped(args);
                        if (item.BeforeCustomEffectAppliedOverride)
                        {
                            var snapshot = (args.Intensity, args.DurationSeconds, args.HealPerSecond, args.IsCancelled);
                            try { item.Instance.OnBeforeCustomEffectApplied(args); }
                            catch (Exception error)
                            {
                                args.RestoreState(snapshot.Intensity, snapshot.DurationSeconds, snapshot.HealPerSecond, snapshot.IsCancelled);
                                Console.Error.WriteLine($"Plugin {id} custom effect virtual: {error}");
                            }
                        }
                    }
                    // Cancel is sticky and commits even when other values are invalid.
                    if (args.IsCancelled) staged.Cancelled = 1;
                    bool unchanged = args.Intensity.Equals(incoming.Intensity)
                        && args.DurationSeconds.Equals(incoming.DurationSeconds)
                        && args.HealPerSecond.Equals(incoming.HealPerSecond);
                    if (!unchanged && (!float.IsFinite(args.Intensity) || args.Intensity < 0
                            || args.Intensity > BeforeCustomEffectAppliedEvent.MaxIntensity
                            || !float.IsFinite(args.DurationSeconds) || args.DurationSeconds <= 0
                            || args.DurationSeconds > BeforeCustomEffectAppliedEvent.MaxDurationSeconds
                            || !float.IsFinite(args.HealPerSecond) || args.HealPerSecond < 0
                            || args.HealPerSecond > BeforeCustomEffectAppliedEvent.MaxHealPerSecond))
                        throw new ArgumentOutOfRangeException(nameof(args.Intensity), "Invalid custom effect parameters");
                    staged.Intensity = args.Intensity;
                    staged.Duration = args.DurationSeconds;
                    staged.HealPerSec = args.HealPerSecond;
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} before custom effect applied: {error}"); }
                finally { Measure(id, "before_custom_effect_applied", started); }
            }
            value = staged;
        }
        finally { dispatchDepth--; }
    }

    internal void CustomEffectApplied(NativeCustomEffect value, string typeId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new CustomEffectAppliedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                typeId, value.Generation, value.Intensity, value.Remaining);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.CustomEffectAppliedOverride && !item.Instance.HasCustomEffectAppliedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchCustomEffectAppliedTyped(args);
                        if (item.CustomEffectAppliedOverride) item.Instance.OnCustomEffectApplied(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} custom effect applied: {error}"); }
                finally { Measure(id, "custom_effect_applied", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void CustomEffectRemoved(NativeCustomEffect value, string typeId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new CustomEffectRemovedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                typeId, value.Generation, (CustomEffectRemovedCause)value.Cause);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.CustomEffectRemovedOverride && !item.Instance.HasCustomEffectRemovedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchCustomEffectRemovedTyped(args);
                        if (item.CustomEffectRemovedOverride) item.Instance.OnCustomEffectRemoved(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} custom effect removed: {error}"); }
                finally { Measure(id, "custom_effect_removed", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void CustomEffectTicked(NativeCustomEffect value, string typeId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var args = new CustomEffectTickedEvent(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                typeId, value.Generation, value.Intensity, value.Remaining);
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.CustomEffectTickedOverride && !item.Instance.HasCustomEffectTickedSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchCustomEffectTickedTyped(args);
                        if (item.CustomEffectTickedOverride) item.Instance.OnCustomEffectTicked(args);
                    }
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} custom effect ticked: {error}"); }
                finally { Measure(id, "custom_effect_ticked", started); }
            }
        }
        finally { dispatchDepth--; }
    }

    internal void Damage(ref NativeDamage value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            var staged = value;
            foreach (var id in Ids)
            {
                // Plugins with neither override nor typed handlers cannot mutate staged damage.
                var item = plugins[id];
                if (!item.DamageOverride && !item.Instance.HasDamageSubscribers) continue;
                var incoming = staged.Damage;
                var args = BeforeDamageEvent.FromHost(staged.Victim, staged.VictimNetId, staged.VictimPlayerId, staged.VictimIncarnation,
                    staged.HasAttacker != 0 ? staged.Attacker : null,
                    staged.AttackerNetId, staged.AttackerPlayerId, staged.AttackerIncarnation,
                    staged.Damage, staged.Cancelled != 0,
                    (DamageKind)staged.KindTag, (DamageTranslation)staged.Translation,
                    staged.VictimRole, staged.VictimIsScp != 0, staged.VictimGodMode != 0);
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                    {
                        item.Instance.DispatchDamageTyped(args);
                        if(item.DamageOverride)
                        {
                            var snapshot = (args.Damage, args.IsCancelled);
                            try { item.Instance.OnBeforeDamage(args); }
                            catch (Exception error)
                            {
                                args.RestoreState(snapshot.Damage, snapshot.IsCancelled);
                                Console.Error.WriteLine($"Plugin {id} damage virtual: {error}");
                            }
                        }
                    }
                    // Cancel is sticky and commits even when the amount is invalid.
                    if (args.IsCancelled) staged.Cancelled = 1;
                    bool unchanged = args.Damage.Equals(incoming);
                    if (!unchanged && (!double.IsFinite(args.Damage) || args.Damage < 0 || args.Damage > BeforeDamageEvent.MaxDamage))
                        throw new ArgumentOutOfRangeException(nameof(args.Damage), "Invalid damage value");
                    staged.Damage = args.Damage;
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} damage event: {error}"); }
                finally { Measure(id, "before_damage", started); }
            }
            value = staged;
        }
        finally { dispatchDepth--; }
    }

    void Remove(Context scope)
    {
        scope.Active = false;
        foreach (var type in services.Where(p => p.Value.Owner == scope).Select(p => p.Key).ToArray()) services.Remove(type);
        foreach (var key in abiServices.Where(p => p.Value.Owner == scope).Select(p => p.Key).ToArray()) abiServices.Remove(key);
    }

    internal byte[] CallAbiService(string serviceId, uint version, string method, ReadOnlySpan<byte> args)
    {
        CheckThread();
        if (!abiServices.TryGetValue((serviceId, version), out var entry) || !entry.Owner.Active)
            throw new KeyNotFoundException("service not found");
        var started = System.Diagnostics.Stopwatch.GetTimestamp();
        byte[] result = null!;
        var argsCopy = args.ToArray();
        dispatchDepth++;
        try { WithTag(entry.Owner.GenerationTag,()=>result = entry.Service.Call(method, argsCopy)); }
        finally { dispatchDepth--; Measure(entry.Owner.Id, "abi_service", started); }
        return result;
    }

    internal static bool IsDllName(string file) =>
        file.IndexOfAny(['/', '\\', ':']) < 0 && file.EndsWith(".dll", StringComparison.OrdinalIgnoreCase);

    Dictionary<string, Assembly> LoadShared(string dir, string[] dependencies, string[] files)
    {
        // Validate everything before registering anything: a half-registered
        // shared assembly is process-lifetime and cannot be rolled back.
        // Dependencies win over the per-generation shadow so a contract that
        // exists in the shared dependency folder never pins a shadow directory.
        var validated = new List<(string Name, AssemblyName AssemblyName, string Path, string Hash)>();
        var seenNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var file in files)
        {
            if (!IsDllName(file)) throw new InvalidDataException("Invalid shared assembly file");
            var path = dependencies.Concat([dir]).Select(root => Path.GetFullPath(Path.Combine(root, file)))
                .FirstOrDefault(File.Exists) ?? throw new FileNotFoundException("Shared assembly is missing", file);
            var name = AssemblyName.GetAssemblyName(path);
            if (name.Name is null || name.Name == typeof(Plugin).Assembly.GetName().Name) throw new InvalidDataException("Invalid shared assembly identity");
            if (!seenNames.Add(name.Name)) throw new InvalidDataException($"Duplicate shared assembly '{name.Name}'");
            var hash = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)));
            if (shared.TryGetValue(name.Name, out var current) &&
                (current.Hash != hash || !StringComparer.OrdinalIgnoreCase.Equals(current.Assembly.GetName().FullName, name.FullName)))
                throw new InvalidDataException("Conflicting shared assembly");
            validated.Add((name.Name, name, path, hash));
        }
        var result = new Dictionary<string, Assembly>(StringComparer.OrdinalIgnoreCase);
        foreach (var (name, _, path, hash) in validated)
        {
            if (!shared.TryGetValue(name, out var current))
            {
                var alc = AssemblyLoadContext.GetLoadContext(typeof(Plugin).Assembly)
                    ?? AssemblyLoadContext.Default;
                current = (alc.LoadFromAssemblyPath(path), hash);
                shared.Add(name, current);
            }
            result.Add(name, current.Assembly);
        }
        return result;
    }

    public void Dispose()
    {
        CheckLifecycle();
        while (plugins.Count != 0)
        {
            var id = Ids.FirstOrDefault(candidate => !plugins.Any(p => p.Value.Dependencies.Contains(candidate, StringComparer.Ordinal)));
            if (id is null) throw new InvalidOperationException("Cyclic dependencies");
            try { Unload(id); } catch (Exception error) { Console.Error.WriteLine(error); }
        }
    }

    sealed class Context(PluginManager host, string id, Plugin plugin) : IModuleContext, IServiceAccess
    {
        internal string Id => id;
        internal bool Active = true;
        internal bool Registering;
        internal object? GenerationTag;
        public IServiceAccess Services => this;
        public IPluginEvents Events => plugin.Events;
        public IPluginCommands Commands => plugin.Commands;
        public void Register<T>(T service) where T : class
        {
            host.CheckThread();
            ArgumentNullException.ThrowIfNull(service);
            if (!Active || !Registering) throw new InvalidOperationException("Services can only be registered during plugin startup (OnEnabled)");
            if (service is ISlForgeAbiService abi)
            {
                if (string.IsNullOrWhiteSpace(abi.ServiceId) || abi.Version == 0)
                    throw new InvalidDataException("Invalid ABI service identity");
                if (host.abiServices.ContainsKey((abi.ServiceId, abi.Version)))
                    throw new InvalidOperationException("Service already registered");
            }
            if (!host.services.TryAdd(typeof(T), (this, service))) throw new InvalidOperationException("Service already registered");
            if (service is ISlForgeAbiService abi2)
                host.abiServices[(abi2.ServiceId, abi2.Version)] = (this, abi2);
        }
        public T Get<T>() where T : class
        {
            host.CheckThread();
            if (!Active) throw new ObjectDisposedException(id);
            if (host.services.TryGetValue(typeof(T), out var service) && service.Owner.Active) return (T)service.Value;
            if (Attribute.IsDefined(typeof(T), typeof(SlForgeServiceAttribute)))
            {
                try
                {
                    return Activator.CreateInstance(typeof(T)) as T
                        ?? throw new InvalidOperationException("Invalid generated service proxy");
                }
                catch (TargetInvocationException error) when (
                    error.InnerException is ServiceCallException &&
                    Attribute.IsDefined(typeof(T), typeof(NegotiatedSlForgeServiceAttribute)))
                {
                    // A strict proxy binds in its constructor; keep SDK errors typed at lookup.
                    System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(error.InnerException).Throw();
                    throw;
                }
            }
            throw new KeyNotFoundException($"Service {typeof(T).FullName} is not registered");
        }
    }

    sealed record Loaded(AssemblyLoadContext Context, Plugin Instance, Context Scope, string[] Dependencies, string Directory, string Shadow, Manifest Manifest, bool RoleChangedOverride, object GenerationTag, bool PlayerAddedOverride, bool PlayerJoinedOverride, bool PlayerLeavingOverride, long Sequence, bool DamageOverride, bool BeforeRoleOverride, bool DiedOverride, bool HealedOverride, bool EffectOverride, bool ConnectionOpeningOverride, bool ConnectionOpenedOverride, bool ConnectionClosedOverride, bool ItemPickedUpOverride, bool ItemDroppedOverride, bool ItemSelectedOverride, bool ItemRemovedOverride, bool ItemUseStartedOverride, bool ItemUseActivatedOverride, bool ItemUseCompletedOverride, bool ItemUseCancelledOverride, bool ShotFiredOverride, bool AttachmentChangedOverride, bool ReloadStartedOverride, bool ReloadCompletedOverride, bool ReloadCancelledOverride, bool DoorInteractedOverride, bool ElevatorUsedOverride, bool LockerToggledOverride, bool RoundStartedOverride, bool RoundEndedOverride, bool WaveSpawnedOverride, bool WarheadStartedOverride, bool WarheadDetonatedOverride, bool AbilityUsedOverride, bool GeneratorStartedOverride, bool GeneratorEngagedOverride, bool TeslaShockedOverride, bool DecontaminationPhaseChangedOverride, bool PlayerEscapedOverride, bool PlayerTeleportedOverride, bool AdminToyInteractedOverride, bool LandlineUsedOverride, bool PocketDimensionCapturedOverride, bool PocketDimensionEscapedOverride, bool PocketDimensionFailedOverride, bool IntercomUsageStartedOverride, bool IntercomUsageEndedOverride, bool Scp914ActivatedOverride, bool ThrowableThrownOverride, bool WarheadCancelledOverride, bool PlayerHandcuffedOverride, bool PlayerHandcuffsRemovedOverride, bool CassieAnnouncementQueuedOverride, bool SpectatingTargetChangedOverride, bool RadioToggledOverride, bool WarheadLeverToggledOverride, bool GeneratorUnlockedOverride, bool GeneratorDoorToggledOverride, bool GeneratorActivationStoppedOverride, bool VoiceChannelChangedOverride, bool MuteFlagsChangedOverride, bool RoundRestartRequestedOverride, bool RoundRestartedOverride, bool Scp914KnobChangedOverride, bool GrenadeExplodedOverride, bool JailbirdAttackedOverride, bool JailbirdExplodedOverride, bool Scp914CycleCompletedOverride, bool WarheadPanelUnlockedOverride, bool VoiceStartedTransmittingOverride, bool DryFiredOverride, bool MicroHidExplodedOverride, bool MicroHidWindDownOverride, bool BeforeCustomEffectAppliedOverride, bool CustomEffectAppliedOverride, bool CustomEffectRemovedOverride, bool CustomEffectTickedOverride, EmbeddedGeneration? Embedded = null);

    /// <summary>Stamps the plugin generation for SlForgeNative subscriptions made inside a callback.</summary>
    static void WithTag(object? tag, Action body)
    {
        var previous = SlForgeNative.SubscriptionTag;
        SlForgeNative.SubscriptionTag = tag;
        try { body(); }
        finally { SlForgeNative.SubscriptionTag = previous; }
    }

    /// <summary>Allocation-free generation stamp for hot dispatch loops (no closure).</summary>
    readonly ref struct TagScope
    {
        readonly object? previous;

        public TagScope(object? tag)
        {
            previous = SlForgeNative.SubscriptionTag;
            SlForgeNative.SubscriptionTag = tag;
        }

        public void Dispose() => SlForgeNative.SubscriptionTag = previous;
    }
}

sealed class PluginLoadContext(string assembly, Dictionary<string, Assembly> shared, string[] dependencies) : AssemblyLoadContext(isCollectible: true)
{
    readonly AssemblyDependencyResolver resolver = new(assembly);
    readonly string directory = Path.GetDirectoryName(assembly)!;
    protected override Assembly? Load(AssemblyName name)
    {
        if (name.Name == typeof(Plugin).Assembly.GetName().Name) return typeof(Plugin).Assembly;
        if (name.Name is not null && shared.TryGetValue(name.Name, out var contract))
        {
            if (!StringComparer.OrdinalIgnoreCase.Equals(name.FullName, contract.GetName().FullName)) throw new FileLoadException("Shared contract identity mismatch");
            return contract;
        }
        var path = resolver.ResolveAssemblyToPath(name);
        if (path is null && name.Name is not null && PluginManager.IsDllName(name.Name + ".dll"))
        {
            foreach (var root in new[] { directory }.Concat(dependencies))
            {
                var candidate = Path.GetFullPath(Path.Combine(root, name.Name + ".dll"));
                if (!File.Exists(candidate)) continue;
                var actual = AssemblyName.GetAssemblyName(candidate);
                if (name.Version is null
                    ? AssemblyName.ReferenceMatchesDefinition(name, actual)
                    : StringComparer.OrdinalIgnoreCase.Equals(name.FullName, actual.FullName))
                {
                    path = candidate;
                    break;
                }
            }
        }
        return path is null ? null : LoadFromAssemblyPath(path);
    }
    protected override IntPtr LoadUnmanagedDll(string name)
    {
        var path = resolver.ResolveUnmanagedDllToPath(name);
        return path is null ? IntPtr.Zero : LoadUnmanagedDllFromPath(path);
    }
}
