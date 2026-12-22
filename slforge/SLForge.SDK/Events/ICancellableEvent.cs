namespace SLForge.SDK.Events;

/// <summary>A synchronous staged decision. Once a handler commits a veto, later handlers cannot reverse it.</summary>
public interface ICancellableEvent
{
    bool IsCancelled { get; }
    bool IsAllowed { get; set; }
    void Cancel();
}
