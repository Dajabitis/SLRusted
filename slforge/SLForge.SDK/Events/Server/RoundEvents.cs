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

/// <summary>The first lobby entry of a committed live scene (after-only, not a player join).</summary>
public sealed class WaitingForPlayersEnteredEvent
{
    internal WaitingForPlayersEnteredEvent(ulong sceneId)
    {
        if (sceneId == 0) throw new ArgumentOutOfRangeException(nameof(sceneId));
        SceneId = sceneId;
    }

    /// <summary>Process-local scene identity, not a live game object or player handle.</summary>
    public ulong SceneId { get; }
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

/// <summary>CASSIE subtitle modes (`CassieTtsPayload.SubtitleMode` wire values).</summary>
public enum CassieSubtitleMode
{
    None = 0,
    Automatic = 1,
    Custom = 2,
    Translation = 3,
}

/// <summary>
/// A CASSIE announcement was queued (after-only). For SCP-termination
/// announcements <see cref="Content"/> is empty at queue time — the spoken
/// line is built at playback.
/// </summary>
public sealed class CassieAnnouncementQueuedEvent
{
    internal CassieAnnouncementQueuedEvent(string content, bool background, CassieSubtitleMode subtitlesMode, float priority)
    {
        ArgumentNullException.ThrowIfNull(content);
        if (!float.IsFinite(priority))
            throw new ArgumentOutOfRangeException(nameof(priority), "Cassie priority must be finite");
        Content = content;
        Background = background;
        SubtitleMode = subtitlesMode;
        Priority = priority;
    }

    /// <summary>Announcement text (empty for queued SCP-termination lines; built at playback).</summary>
    public string Content { get; }
    /// <summary>True when the background hum plays with the announcement.</summary>
    public bool Background { get; }
    /// <summary>Subtitle mode carried by the payload.</summary>
    public CassieSubtitleMode SubtitleMode { get; }
    /// <summary>Queue priority: higher plays first; -1 for SCP terminations, 0 for ordinary announcements.</summary>
    public float Priority { get; }
}

/// <summary>The warhead room lever was toggled (after-only).</summary>
public sealed class WarheadLeverToggledEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint PanelNetId { get; }
    /// <summary>Lever state after the toggle.</summary>
    public bool Enabled { get; }

    internal WarheadLeverToggledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint panelNetId, bool enabled)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PanelNetId = panelNetId;
        Enabled = enabled;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A round restart was requested (after-only; dispatched directly at the
/// request site because the session is replaced before any pending drain).
/// </summary>
public sealed class RoundRestartRequestedEvent
{
    internal RoundRestartRequestedEvent(bool automatic) => Automatic = automatic;

    /// <summary>True for end-of-round auto-restarts, false for administrative requests.</summary>
    public bool Automatic { get; }
}

/// <summary>The replacement round world was built (after-only; delivered by the new session's first drain, after the scene is installed).</summary>
public sealed class RoundRestartedEvent
{
    internal RoundRestartedEvent()
    {
    }
}

/// <summary>A warhead activation panel was unlocked by a keycard swipe (after-only).</summary>
public sealed class WarheadPanelUnlockedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint PanelNetId { get; }

    internal WarheadPanelUnlockedEvent(int connectionId, uint netId, int playerId, ulong incarnation, uint panelNetId)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PanelNetId = panelNetId;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
