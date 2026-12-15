namespace SLForge.SDK.Plugin;

// The manager owns this lifetime, not a particular load or reload of a plugin.
// A terminal stop revokes all its tags even if plugin cleanup was incomplete.
internal sealed class ServiceEventLifetime
{
    int retired;

    bool IsRetired => System.Threading.Volatile.Read(ref retired) != 0;

    // One store. No allocations or callbacks after the stop preflight.
    internal void Retire() => System.Threading.Volatile.Write(ref retired, 1);

    internal Tag NewTag() => new(this);

    // Untagged legacy subscriptions don't represent a plugin-owned generation.
    internal static bool IsTerminalTag(object? tag) => tag is Tag value && value.IsRetired;

    internal sealed class Tag(ServiceEventLifetime owner)
    {
        internal bool IsRetired => owner.IsRetired;
    }
}
