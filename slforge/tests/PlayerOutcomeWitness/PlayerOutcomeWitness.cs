using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class IdlePlayerOutcomeWitness : Plugin
{
    private string? file;
    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_PLAYER_OUTCOME_LOG") ?? throw new InvalidOperationException();
        Mark("enable");
    }
    public override void OnDisabled() => Mark("disable");
    protected void Mark(string row) => File.AppendAllText(file!, row + "\n");
}

public sealed class PlayerOutcomeWitness : IdlePlayerOutcomeWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.RoleChanged(v => Mark("typed;" + Role(v)));
        Events.PlayerDied(v => Mark("typed;" + Death(v)));
    }
    public override void OnRoleChanged(RoleChangedEvent v) => Mark("virtual;" + Role(v));
    public override void OnPlayerDied(PlayerDiedEvent v) => Mark("virtual;" + Death(v));

    private static string Role(RoleChangedEvent v) => FormattableString.Invariant(
        $"role;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.PreviousRole};{(int)v.NewRole};{unchecked((byte)(int)v.SpawnFlags)};{Convert.ToHexString(Encoding.UTF8.GetBytes(v.ChangeReason))}");
    private static string Death(PlayerDiedEvent v)
    {
        string attacker = v.AttackerIdentity is { } a
            ? FormattableString.Invariant($"{a.ConnectionId};{a.NetId};{a.PlayerId};{a.Incarnation}") : "-";
        return FormattableString.Invariant($"death;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{attacker};{(int)v.Kind};{(int)v.Translation};{unchecked((ulong)BitConverter.DoubleToInt64Bits(v.Damage)):X16}");
    }
}
