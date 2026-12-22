using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

public class IdleBeforeRoleChangeWitness : Plugin
{
    private string? file;
    private string? identity;
    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_BEFORE_ROLE_CHANGE_LOG")
            ?? throw new InvalidOperationException("missing witness log");
        var actualEntry = GetType();
        identity = $"{actualEntry.FullName};{actualEntry.Assembly.ManifestModule.ModuleVersionId:D};{typeof(Plugin).Assembly.GetName().Version}";
        Mark($"enable;{identity}");
    }

    public override void OnDisabled() => Mark($"disable;{identity}");
    protected void Mark(string row) => File.AppendAllText(file!, row + "\n");
}

public sealed class BeforeRoleChangeWitness : IdleBeforeRoleChangeWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Player.ChangingRole(e =>
        {
            Mark(FormattableString.Invariant($"before;{e.ConnectionId};{e.NetId};{e.PlayerId};{e.PlayerIncarnation};{(int)e.PreviousRole};{(int)e.NewRole};{WireFlags(e.SpawnFlags)};{e.ChangeReason};{Bit(e.IsCancelled)}"));
            switch (e.NewRole)
            {
                case RoleTypeId.NtfPrivate:
                    e.Cancel();
                    break;
                case RoleTypeId.ChaosConscript:
                    e.NewRole = (RoleTypeId)127; // Transport-valid, rejected only by the actual Session.
                    break;
                case RoleTypeId.Scientist:
                    try { Mark($"resolve;try;{e.TryGetPlayer(out _)}"); }
                    catch (GameApiUnavailableException error) { Mark($"resolve;try;{error.Reason}"); }
                    try { _ = e.GetPlayer(); Mark("resolve;get;resolved"); }
                    catch (GameApiUnavailableException error) { Mark($"resolve;get;{error.Reason}"); }
                    e.NewRole = RoleTypeId.FacilityGuard;
                    e.SpawnFlags = RoleSpawnFlags.None;
                    break;
            }
        }, priority: 10);
        Events.Player.ChangingRole(e =>
        {
            if (e.NewRole != RoleTypeId.FacilityGuard) return;
            e.NewRole = (RoleTypeId)128;
            e.SpawnFlags = RoleSpawnFlags.ShowIntroScreen;
            e.Cancel();
            // The SDK must roll back this handler's entire mutation, including its new veto.
        }, priority: 0);
        Events.Player.ChangingRole(e =>
            Mark(FormattableString.Invariant($"after;{(int)e.NewRole};{WireFlags(e.SpawnFlags)};{Bit(e.IsCancelled)}")),
            priority: -10);
    }

    private static int WireFlags(RoleSpawnFlags flags) => flags == RoleSpawnFlags.All ? 255 : (int)flags;
    private static string Bit(bool value) => value ? "true" : "false";
}
