using System.Diagnostics;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

/// <summary>Copied pre-touch values. This snapshot cannot resolve, borrow, or mutate the native Session.</summary>
internal readonly record struct RoleChangeSnapshot(PlayerIdentityV1 Actor, RoleTypeId PreviousRole, string Reason);

public sealed partial class GameNotifications
{
    internal BeforeRoleChangeProposal DecideBeforeRoleChange(in RoleChangeSnapshot snapshot, BeforeRoleChangeProposal staged)
    {
        const string operation = "before_role_change";
        using var active = plugins.EnterCallbacks();
        var actor = snapshot.Actor;
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.EventChannels.HasBeforeRoleSubscribers) continue;
            var args = new BeforeRoleChangeEvent(actor.ConnectionId, actor.NetId, actor.PlayerId,
                actor.Incarnation, snapshot.PreviousRole, (RoleTypeId)staged.NewRole,
                RoleSpawnFlagsWire.FromWireByte((byte)staged.SpawnFlags), snapshot.Reason, staged.Cancelled != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchBeforeRoleChangeTyped(args);
                // SDK staged handlers already roll back an invalid/throwing handler. A prior
                // valid veto stays sticky across all plugins; validate only wire shape here.
                if (args.IsCancelled) staged.Cancelled = 1;
                int newRole = (int)args.NewRole;
                byte flags = RoleSpawnFlagsWire.ToWireByte(args.SpawnFlags);
                if (newRole is < sbyte.MinValue or > sbyte.MaxValue)
                    throw new ArgumentOutOfRangeException(nameof(args.NewRole), "Role does not fit the wire format");
                staged.NewRole = newRole;
                staged.SpawnFlags = flags;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { }
            }
        }
        return staged;
    }
}
