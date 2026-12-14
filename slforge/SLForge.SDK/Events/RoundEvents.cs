namespace SLForge.SDK.Events;

/// <summary>Round winners (`RoundSummary.LeadingTeam` wire values).</summary>
public enum RoundWinner
{
    FacilityForces = 0,
    ChaosInsurgency = 1,
    Anomalies = 2,
    Flamingos = 3,
    Draw = 4,
}

/// <summary>A round started and its initial roles were assigned (after-only).</summary>
public sealed class RoundStartedEvent
{
    internal RoundStartedEvent(int playersSpawned) => PlayersSpawned = playersSpawned;

    /// <summary>Ready players alive after initial assignment.</summary>
    public int PlayersSpawned { get; }
}

/// <summary>A round finished with a winner (after-only).</summary>
public sealed class RoundEndedEvent
{
    internal RoundEndedEvent(RoundWinner winner) => Winner = winner;

    public RoundWinner Winner { get; }
}

/// <summary>Respawn wave kinds (wire values).</summary>
public enum WaveKind
{
    Ntf = 0,
    Chaos = 1,
    NtfMini = 2,
    ChaosMini = 3,
}

/// <summary>A respawn wave executed (after-only).</summary>
public sealed class WaveSpawnedEvent
{
    internal WaveSpawnedEvent(WaveKind wave, int spawned)
    {
        Wave = wave;
        Spawned = spawned;
    }

    /// <summary>The executed wave (mini waves keep their own values).</summary>
    public WaveKind Wave { get; }
    /// <summary>Players actually committed by this wave.</summary>
    public int Spawned { get; }
}

/// <summary>The warhead detonation countdown started (after-only).</summary>
public sealed class WarheadStartedEvent
{
    internal WarheadStartedEvent(bool automatic) => Automatic = automatic;

    /// <summary>True when started automatically (deadman/timer), false for manual panel/admin starts.</summary>
    public bool Automatic { get; }
}

/// <summary>The warhead detonated (after-only).</summary>
public sealed class WarheadDetonatedEvent
{
    internal WarheadDetonatedEvent()
    {
    }
}

/// <summary>
/// The decontamination controller crossed a phase boundary (after-only).
/// </summary>
public sealed class DecontaminationPhaseChangedEvent
{
    internal DecontaminationPhaseChangedEvent(int phaseIndex, float elapsed)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(phaseIndex);
        if (!float.IsFinite(elapsed) || elapsed < 0)
            throw new ArgumentOutOfRangeException(nameof(elapsed), "Decontamination elapsed must be finite and non-negative");
        PhaseIndex = phaseIndex;
        Elapsed = elapsed;
    }

    /// <summary>The configured phase index that was reached.</summary>
    public int PhaseIndex { get; }
    /// <summary>Controller elapsed time in seconds at the boundary.</summary>
    public float Elapsed { get; }
}

/// <summary>
/// The warhead countdown was cancelled (after-only). <see cref="ActorIdentity"/>
/// is the cancelling player for panel cancels; administrative cancels have a
/// null actor.
/// </summary>
public sealed class WarheadCancelledEvent
{
    /// <summary>Actor connection ID, when the cancel came from a panel. Not durable: prefer <see cref="ActorIdentity"/>.</summary>
    public int? ActorConnectionId { get; }
    /// <summary>Actor incarnation resolved at dispatch, when known.</summary>
    public PlayerIncarnationIdentity? ActorIdentity { get; }

    internal WarheadCancelledEvent(PlayerIncarnationIdentity? actorIdentity)
    {
        ActorIdentity = actorIdentity;
        ActorConnectionId = actorIdentity?.ConnectionId;
    }

    /// <summary>Resolves the cancelling player; false when none or gone/reused.</summary>
    public bool TryGetActor(out Player actor)
    {
        if (ActorIdentity is { } identity) return identity.TryResolve(out actor);
        actor = default;
        return false;
    }
}
