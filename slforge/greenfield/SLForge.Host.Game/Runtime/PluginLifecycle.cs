using System.Text;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

internal enum PluginLifecycleResult
{
    Ok = 0,
    UnknownOwner = 1,
    InvalidPluginId = 2,
    Busy = 3,
    FailedOrIncomplete = 4,
    NotActive = 5,
    Unchanged = 6,
    Restored = 7,
}

internal static class PluginLifecycle
{
    internal static PluginLifecycleResult ChangeActivePlugin(nint token, ReadOnlySpan<byte> idUtf8, bool reload)
    {
        if (idUtf8.Length is 0 or > 128) return PluginLifecycleResult.InvalidPluginId;
        try
        {
            string id;
            try { id = WireText.StrictUtf8.GetString(idUtf8); }
            catch (DecoderFallbackException) { return PluginLifecycleResult.InvalidPluginId; }
            // Same identity shape as native module_id and the checked manifest; never a pathname.
            if (id is "." or ".." || id.Any(ch => char.IsWhiteSpace(ch) || char.IsControl(ch) || ch is '/' or '\\'))
                return PluginLifecycleResult.InvalidPluginId;

            var admission = ManagedEventOwner.EnterPluginLifecycle(token, out var owner, out var host);
            if (admission != GameOwnerStatus.Ok)
                return admission switch
                {
                    GameOwnerStatus.UnknownOwner => PluginLifecycleResult.UnknownOwner,
                    GameOwnerStatus.BusyRetiring => PluginLifecycleResult.Busy,
                    _ => PluginLifecycleResult.FailedOrIncomplete,
                };
            try
            {
                long? previous = FindGeneration(host!, id);
                if (previous is null)
                {
                    bool retirementPending = host!.Plugins.RetryPluginRetirement(id);
                    if (!reload) return retirementPending ? PluginLifecycleResult.Ok : PluginLifecycleResult.NotActive;
                    // Reload of a fully retired plugin re-admits the configured package.
                    // A failed OnDisabled can complete retirement and throw after the active
                    // generation is gone; there is no pending obligation left to retry.
                    host.Plugins.Load(id, owner!.RecaptureConfiguredPackage(id));
                    return PluginLifecycleResult.Ok;
                }
                if (!reload)
                {
                    host!.Plugins.Unload(id);
                    return PluginLifecycleResult.Ok;
                }
                return ReloadPlugin(host!, owner!, id, previous.Value);
            }
            finally { owner!.Exit(); }
        }
        catch (Exception failure)
        {
            // A thrown hook or unacknowledged retirement can occur after unpublication.
            GameIngress.LogError("local plugin lifecycle change failed or retirement is incomplete", failure);
            return PluginLifecycleResult.FailedOrIncomplete;
        }
    }

    private static PluginLifecycleResult ReloadPlugin(GameHost host, ManagedEventOwner owner, string id, long previous)
    {
        try
        {
            host.Plugins.Reload(id, owner.RecaptureConfiguredPackage(id));
            return PluginLifecycleResult.Ok;
        }
        catch (Exception failure)
        {
            GameIngress.LogError("local plugin reload", failure);
            long? current = FindGeneration(host, id);
            // Loader throws after restoring the old image into a fresh generation.
            // A missing active row may still own pending resources.
            if (current == previous) return PluginLifecycleResult.Unchanged;
            return current.HasValue ? PluginLifecycleResult.Restored : PluginLifecycleResult.FailedOrIncomplete;
        }
    }

    private static long? FindGeneration(GameHost host, string id)
    {
        using var roster = host.Plugins.EnterCallbacks();
        for (int i = 0; i < roster.Count; i++)
            if (StringComparer.Ordinal.Equals(roster[i].Owner.Id, id)) return roster[i].Owner.Number;
        return null;
    }
}
