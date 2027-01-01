extern alias sdk;
using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using PlayerRoles;
using PlayerRoles.PlayableScps.Scp096;
using Interactables.Interobjects;
using Interactables.Interobjects.DoorUtils;
using Respawning;
using UnityEngine;

namespace SLForge.LabApi;

/// <summary>
/// Events that the server does not raise itself: the bridge looks for what has changed, and only for what a plugin
/// listens to. They come up to a few frames late.
/// </summary>
internal sealed class Watched
{
    private const int OftenFrames = 3, SometimesFrames = 15;

    private readonly Dictionary<uint, ScpState> _scps = [];
    private readonly Changes<Player, string?> _names = new();
    private readonly Changes<Player, float> _shields = new();
    private HashSet<(Hazard Hazard, Player Player)> _inHazards = [];
    private readonly Changes<uint, DoorLockReason> _locks = new();
    private readonly Changes<ElevatorGroup, ElevatorChamber.ElevatorSequence> _elevators = new();
    private readonly Changes<Faction, float> _influence = new();
    private Dictionary<uint, Pickup>? _pickups;
    private object? _wave;
    private int _frames;

    /// <summary>Forgets a map that is gone.</summary>
    public void Forget()
    {
        _scps.Clear();
        _inHazards = [];
        _locks.Clear();
        _elevators.Clear();
        _influence.Clear();
        _pickups = null;
        _wave = null;
    }

    public void Update()
    {
        _frames++;
        if (_frames % OftenFrames == 0)
        {
            Scps();
            Elevators();
            Pickups();
            Hazards();
        }
        if (_frames % SometimesFrames == 0)
        {
            Names();
            Shields();
            Locks();
            Waves();
        }
    }

    private void Scps()
    {
        if (!(Scp079Events.AuxChanged.IsUsed || Scp079Events.LeveledUp.IsUsed || Scp079Events.MapToggled.IsUsed || Scp096Events.ChangedState.IsUsed
            || Scp106Events.ChangedVigor.IsUsed || Scp106Events.ChangedSubmersionStatus.IsUsed || Scp049Events.SenseLostTarget.IsUsed
            || Scp049Events.SenseKilledTarget.IsUsed || Scp0492Events.StartedConsumingCorpse.IsUsed || Scp0492Events.ConsumedCorpse.IsUsed))
        {
            _scps.Clear();
            return;
        }
        List<ScpState> now = ScpState.All.Now;
        foreach (ScpState state in now)
        {
            bool isKnown = _scps.TryGetValue(state.Id, out ScpState? before) && before.Scp == state.Scp;
            _scps[state.Id] = state;
            if (isKnown && before != state && Player.Find(state.Id) is { } player)
                Compare(player, before!, state);
        }
        foreach (uint gone in _scps.Keys.Except(now.Select(state => state.Id)).ToArray())
            _scps.Remove(gone);
    }

    private static void Compare(Player player, ScpState before, ScpState now)
    {
        switch (now.Scp)
        {
            case 79:
                if (before.Aux != now.Aux)
                    Scp079Events.AuxChanged.Invoke(new(player, before.Aux, now.Aux));
                if (before.Tier < now.Tier)
                    Scp079Events.LeveledUp.Invoke(new(player, now.Tier + 1));
                if (before.MapOpen != now.MapOpen)
                    Scp079Events.MapToggled.Invoke(new(player, now.MapOpen));
                break;
            case 96:
                if (before.Rage != now.Rage)
                    Scp096Events.ChangedState.Invoke(new(player, (Scp096RageState)now.Rage));
                break;
            case 106:
                if (before.Vigor != now.Vigor)
                    Scp106Events.ChangedVigor.Invoke(new(player, before.Vigor, now.Vigor));
                if (before.Submerged != now.Submerged)
                    Scp106Events.ChangedSubmersionStatus.Invoke(new(player, now.Submerged));
                break;
            case 49 when before.Target is { } lost && lost != now.Target:
                Player? target = Player.Find(lost);
                if (target is { IsAlive: false })
                    Scp049Events.SenseKilledTarget.Invoke(new(player, target));
                else
                    Scp049Events.SenseLostTarget.Invoke(new(player, target));
                break;
            case 492 when before.Ragdoll != now.Ragdoll:
                if (before.Ragdoll is { } eaten && Ragdoll.Find(eaten) is { IsConsumed: true } meal)
                    Scp0492Events.ConsumedCorpse.Invoke(new(player, meal));
                if (now.Ragdoll is { } next && Ragdoll.Find(next) is { } body)
                    Scp0492Events.StartedConsumingCorpse.Invoke(new(player, body));
                break;
        }
    }

    private void Elevators()
    {
        if (_elevators.IsWatched(ServerEvents.ElevatorSequenceChanged.IsUsed))
            foreach (Elevator elevator in Elevator.List)
                if (_elevators.Is(elevator.Group, elevator.CurrentSequence, out var before))
                    ServerEvents.ElevatorSequenceChanged.Invoke(new(elevator, before, elevator.CurrentSequence));
    }

    private void Pickups()
    {
        if (!ServerEvents.PickupCreated.IsUsed && !ServerEvents.PickupDestroyed.IsUsed)
        {
            _pickups = null;
            return;
        }
        Dictionary<uint, Pickup> now = Pickup.List.ToDictionary(pickup => pickup.Base.netId);
        Dictionary<uint, Pickup>? before = _pickups;
        _pickups = now;
        if (before is null)
            return;
        foreach ((uint id, Pickup pickup) in now)
            if (!before.ContainsKey(id))
                ServerEvents.PickupCreated.Invoke(new(pickup));
        foreach ((uint id, Pickup pickup) in before)
            if (!now.ContainsKey(id))
                ServerEvents.PickupDestroyed.Invoke(new(pickup));
    }

    private void Hazards()
    {
        if (!PlayerEvents.EnteredHazard.IsUsed && !PlayerEvents.LeftHazard.IsUsed)
        {
            _inHazards = [];
            return;
        }
        HashSet<(Hazard Hazard, Player Player)> before = _inHazards;
        _inHazards = [.. Hazard.List.SelectMany(hazard => hazard.AffectedPlayers.Select(player => (hazard, player)))];
        foreach ((Hazard hazard, Player player) in _inHazards.Except(before))
            PlayerEvents.EnteredHazard.Invoke(new(player, hazard));
        foreach ((Hazard hazard, Player player) in before.Except(_inHazards))
            if (!player.IsDestroyed)
                PlayerEvents.LeftHazard.Invoke(new(player, hazard));
    }

    private void Names()
    {
        if (_names.IsWatched(PlayerEvents.ChangedNickname.IsUsed))
            foreach (Player player in Player.List)
            {
                string? name = player.DisplayName == player.Nickname ? null : player.DisplayName;
                if (_names.Is(player, name, out string? before))
                    PlayerEvents.ChangedNickname.Invoke(new(player, before, name));
            }
    }

    private void Shields()
    {
        if (_shields.IsWatched(ScpEvents.HumeShieldBroken.IsUsed))
            foreach (Player player in Player.List.Where(player => player.IsSCP))
                if (_shields.Is(player, player.HumeShield, out float before) && before > 0 && player.HumeShield <= 0 && player.IsAlive)
                    ScpEvents.HumeShieldBroken.Invoke(new(player));
    }

    private void Locks()
    {
        if (_locks.IsWatched(ServerEvents.DoorLockChanged.IsUsed))
            foreach (Door door in Door.List)
                if (_locks.Is(door.Base.netId, door.ListedLocks, out DoorLockReason before))
                    ServerEvents.DoorLockChanged.Invoke(new(door, before, door.ListedLocks));
    }

    private void Waves()
    {
        if (_influence.IsWatched(ServerEvents.ModifiedFactionInfluence.IsUsed))
            foreach (RespawnWave wave in new RespawnWave[] { RespawnWaves.PrimaryMtfWave, RespawnWaves.PrimaryChaosWave })
                if (_influence.Is(wave.Faction, wave.Influence, out _))
                    ServerEvents.ModifiedFactionInfluence.Invoke(new(wave.Faction, wave.Influence));
        var next = WaveManager._nextWave;
        if (ReferenceEquals(_wave, next))
            return;
        _wave = next;
        if (RespawnWaves.Get(next) is { } chosen)
            ServerEvents.WaveTeamSelected.Invoke(new(chosen));
    }

    /// <summary>What was seen last of each thing.</summary>
    private sealed class Changes<TKey, TValue> where TKey : notnull
    {
        private readonly Dictionary<TKey, TValue> _seen = [];

        public void Clear() => _seen.Clear();

        /// <summary>What nobody wants to know is forgotten, so that it is not news when somebody does.</summary>
        public bool IsWatched(bool isUsed)
        {
            if (!isUsed)
                _seen.Clear();
            return isUsed;
        }

        /// <summary>Whether it differs from the last time. Something seen for the first time has not changed.</summary>
        public bool Is(TKey key, TValue now, out TValue before)
        {
            bool isKnown = _seen.TryGetValue(key, out TValue? last);
            before = isKnown ? last! : now;
            _seen[key] = now;
            return isKnown && !EqualityComparer<TValue>.Default.Equals(before, now);
        }
    }
}
