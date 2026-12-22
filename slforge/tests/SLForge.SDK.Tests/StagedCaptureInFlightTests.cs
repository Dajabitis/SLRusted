using System.Reflection;
using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void StagedCaptureInFlightTests()
    {
        var channel = new EventChannel<int>();
        var sentinel = new InvalidOperationException("staged capture sentinel");
        var handlerCalls = 0;
        var errorCalls = 0;
        var restoreCalls = 0;
        var registration = channel.Subscribe(_ => handlerCalls++, priority: 0);
        Exception? observed = null;
        try
        {
            channel.DispatchStaged<int>(
                7,
                _ => throw sentinel,
                (_, _) => restoreCalls++,
                _ => errorCalls++);
        }
        catch (InvalidOperationException error)
        {
            observed = error;
        }

        Check(ReferenceEquals(observed, sentinel), "capture exception propagates unchanged");
        Check(handlerCalls == 0 && restoreCalls == 0 && errorCalls == 0,
            "a failed capture does not enter the handler, restore, or handler error callback");

        // A leaked in-flight entry makes Dispose spin indefinitely. Inspect the
        // counter from this test assembly before attempting Dispose on this thread.
        var entryField = registration.GetType().GetField("entry", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException("Expected SDK subscription entry");
        var entry = entryField.GetValue(registration)
            ?? throw new InvalidOperationException("Expected undisposed SDK subscription entry");
        var inFlightField = entry.GetType().GetField("InFlight", BindingFlags.Instance | BindingFlags.Public)
            ?? throw new InvalidOperationException("Expected SDK in-flight counter");
        Check(inFlightField.GetValue(entry) is int and 0,
            "failed capture must release the in-flight reservation before disposal");

        registration.Dispose();
        Check(!channel.HasSubscribers, "registration can be disposed after failed capture");
    }
}
