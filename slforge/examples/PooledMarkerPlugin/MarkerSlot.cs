using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.World;

namespace SlForge.Examples.PooledMarker;

// This is one logical slot, not a Unity pool or a network object cache.
// Game operations here run in an owner phase. Arming a deadline only queues work.
internal sealed class MarkerSlot(Func<TimeSpan, Action, IDisposable> schedule)
{
    sealed class Lease(ulong serial, PlayerIncarnationIdentity recipient, ClientVisual visual)
    {
        internal readonly ulong Serial = serial;
        internal readonly PlayerIncarnationIdentity Recipient = recipient;
        internal readonly ClientVisual Visual = visual;
        internal IDisposable? Deadline;
    }

    ulong lastSerial;
    Lease? current;

    internal bool TryRent(Player recipient, ObjectPose pose, out ulong serial)
    {
        serial = 0;
        if (current is not null || lastSerial == ulong.MaxValue || !recipient.IsAlive ||
            !PlayerIncarnationIdentity.TryCapture(recipient, out var identity) || !identity.IsComplete)
            return false;
        if (!recipient.ClientWorld.TrySpawnPrimitive(PrimitiveShape.Cube, pose,
                new Vector4(0.15f, 0.7f, 0.9f, 1f), out var visual))
            return false;

        serial = ++lastSerial;
        current = new Lease(serial, identity, visual);
        return true;
    }

    internal bool TryArm(ulong serial, TimeSpan delay)
    {
        if (current is not { } lease || lease.Serial != serial || lease.Deadline is not null)
            return false;
        // The callback captures a lease serial, not a mutable "current visual".
        lease.Deadline = schedule(delay, () => Return(serial));
        return true;
    }

    internal bool ReturnFor(Player caller)
    {
        return current is { } lease &&
            PlayerIncarnationIdentity.TryCapture(caller, out var who) &&
            who == lease.Recipient &&
            Return(lease.Serial);
    }

    bool Return(ulong serial)
    {
        if (current is not { } lease || lease.Serial != serial) return false;
        current = null;
        lease.Deadline?.Dispose();
        // False may mean an already retired visual (e.g. scene change or disconnect).
        // The logical lease has still ended and is never retargeted to a new handle.
        lease.Visual.TryDestroy();
        return true;
    }

    internal void Retire()
    {
        var old = current;
        current = null;
        old?.Deadline?.Dispose();
        // The host retires this plugin's tracked visuals after OnDisabled.
    }
}
