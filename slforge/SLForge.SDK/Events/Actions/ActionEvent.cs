using System.Numerics;

namespace SLForge.SDK.Events;

/// <summary>What is known about a player while the game cannot be asked.</summary>
public readonly record struct KnownPlayer(uint NetId, int PlayerId, string Nickname, RoleTypeId Role);

/// <summary>
/// Something that is about to happen, for <see cref="ActionHooks{T}.Before"/>, or has been let happen, for
/// <see cref="ActionHooks{T}.After"/>. Before it happens the game may be in the middle of its work: decide with what
/// the event holds, and use the game in <c>After</c>.
/// </summary>
public abstract class ActionEvent : ICancellableEvent
{
    private Question? question;
    private bool hasHappened;

    private protected Question About => question ?? throw new InvalidOperationException("Only the server raises this event");

    /// <summary>For a change, which only counts before it happens.</summary>
    private protected Question Changing => hasHappened
        ? throw new InvalidOperationException("This has happened already, so it cannot be changed any more") : About;

    internal void Bind(Question about, bool happened) => (question, hasHappened) = (about, happened);

    /// <summary>Who does it, or whom it happens to. 0 for the server itself.</summary>
    public uint PlayerNetId => About.PlayerNetId;
    /// <summary>Cancellation is sticky. Setting true cannot undo a prior handler's decision.</summary>
    public bool IsAllowed { get => About.IsAllowed; set { if (!value) Cancel(); } }
    public bool IsCancelled => !About.IsAllowed;
    public void Cancel() => Changing.IsAllowed = false;

    /// <summary>What is known about <see cref="PlayerNetId"/>. Works before and after.</summary>
    public bool TryGetPlayer(out KnownPlayer player) => TryGetKnown(PlayerNetId, out player);

    /// <summary>What is known about another player of the event. Works before and after.</summary>
    public static bool TryGetKnown(uint netId, out KnownPlayer player) => ActionHub.TryGetKnown(netId, out player);
}

/// <summary>An action without anything else to tell.</summary>
public sealed class PlayerActionEvent : ActionEvent;

/// <summary>An action towards another player.</summary>
public sealed class PlayerTargetEvent : ActionEvent
{
    public uint TargetNetId => About.Subject.NetId;
    public bool TryGetTarget(out KnownPlayer target) => TryGetKnown(TargetNetId, out target);
}

/// <summary>Something that goes on or off.</summary>
public sealed class PlayerToggleEvent : ActionEvent
{
    public bool NewState => About.Subject.IsSet;
}

/// <summary>An action at a place.</summary>
public sealed class PlayerPlaceEvent : ActionEvent
{
    public Vector3 Position => About.Position;
}

/// <summary>An action on a door.</summary>
public sealed class PlayerDoorEvent : ActionEvent
{
    public uint DoorNetId => About.Subject.NetId;
}
