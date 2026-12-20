using SLForge.Greenfield.Wire;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

/// <summary>Publishes the interest of one real roster, only when it changes on its owner thread.</summary>
internal sealed unsafe class GameEventInterest(PluginManager<Plugin> plugins, NativeGameServices services,
    Action<string, string, Exception> reportFailure)
{
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private delegate* unmanaged[Cdecl]<nint, uint, ulong, int> publisher;
    private nint token;
    private Plugin? enabling;
    private bool includeOverrides;
    private bool? lastPublished;
    private int dirty;

    internal bool IsSynchronized => token == 0 || Volatile.Read(ref dirty) == 0;

    internal void Attach(nint eventToken)
    {
        if (token != 0) throw new InvalidOperationException("Event interest is already attached.");
        publisher = services.CaptureEventInterestPublisher();
        token = eventToken;
        try { Changed(); }
        catch { Detach(); throw; }
    }

    internal void Detach()
    {
        // The retiring native event owner revokes its own word. Never write through a retired token.
        token = 0;
        publisher = null;
        lastPublished = null;
    }

    internal void BeginEnable(Plugin plugin)
    {
        if (enabling is not null) throw new InvalidOperationException("Plugin enable is already in progress.");
        enabling = plugin;
        plugin.DamageInterestChanged += OnSubscriptionsChanged;
    }

    internal void FinishEnable(Plugin plugin)
    {
        if (!ReferenceEquals(plugin, enabling)) throw new InvalidOperationException("Unexpected enabling generation.");
        includeOverrides = true;
        try { Changed(); }
        finally { enabling = null; includeOverrides = false; }
    }

    internal void Forget(Plugin plugin)
    {
        plugin.DamageInterestChanged -= OnSubscriptionsChanged;
        if (ReferenceEquals(plugin, enabling)) enabling = null;
        Changed();
    }

    private void OnSubscriptionsChanged()
    {
        try { Changed(); }
        catch (Exception failure)
        {
            // Subscribe has already committed the handler; do not make its disposal token unreachable.
            // The native word is still dirty. Flush retries at the next owner poll.
            try { reportFailure("<host>", "publish_event_interest", failure); }
            catch (Exception) { }
        }
    }

    private void Changed()
    {
        // SDK subscriptions may change off-thread. The normal owner poll flushes before the next game tick.
        Interlocked.Exchange(ref dirty, 1);
        if (Environment.CurrentManagedThreadId == ownerThread) Flush();
    }

    internal void Flush()
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Event interest must be published by its owner thread.");
        if (token == 0 || Interlocked.Exchange(ref dirty, 0) == 0) return;
        try
        {
            bool interested = enabling is not null && (enabling.HasHealedSubscribers ||
                (includeOverrides && enabling.LegacyPlayerHealed is not null));
            using (var active = plugins.EnterCallbacks())
            {
                for (int i = 0, count = active.Count; !interested && i < count; i++)
                {
                    Plugin plugin = active[i].Instance;
                    interested = plugin.HasHealedSubscribers || plugin.LegacyPlayerHealed is not null;
                }
            }
            if (lastPublished == interested) return;
            uint slot = (uint)EventSlot.PlayerHealed;
            ulong mask = interested ? 1UL << (int)(slot % 64) : 0;
            int status = publisher(token, slot / 64, mask);
            if (status != (int)InterestStatus.Ok)
            {
                lastPublished = null;
                throw new InvalidOperationException($"Native event interest was not acknowledged: {status}.");
            }
            lastPublished = interested;
        }
        catch { Volatile.Write(ref dirty, 1); throw; }
    }
}
