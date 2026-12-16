using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    static void Scp049EventTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("This event fixture does not schedule player work."));
        IPluginEvents events = scope;
        var doctor = new PlayerIncarnationIdentity(1, 15, 3, 5);
        var revived = new PlayerIncarnationIdentity(2, 16, 8, 24);
        var observed = new List<Scp049ResurrectionCompletedEvent>();
        var report = new Scp049ResurrectionCompletedEvent(doctor, revived);
        using var subscription = events.Scp049ResurrectionCompleted(observed.Add);
        Check(scope.HasScp049ResurrectionSubscribers, "SCP-049 channel has typed subscriber");
        scope.DispatchScp049Resurrection(report, error => throw error);
        Check(observed.Count == 1 && observed[0].Doctor == doctor && observed[0].Revived == revived,
            "SCP-049 outcome preserves the two distinct life identities");
        scope.Clear();
        scope.DispatchScp049Resurrection(report, error => throw error);
        Check(observed.Count == 1 && !scope.HasScp049ResurrectionSubscribers,
            "retired plugin scope does not see another outcome");
    }
}
