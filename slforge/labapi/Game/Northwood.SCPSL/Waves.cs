extern alias sdk;
using PlayerRoles;
using Respawning.Waves;
using sdk::SLForge.SDK.World;
using Time = UnityEngine.Time;

namespace Respawning
{
    public static class WaveManager
    {
        public static readonly List<SpawnableWaveBase> Waves =
            [new NtfSpawnWave(), new ChaosSpawnWave(), new NtfMiniWave(), new ChaosMiniWave()];

        /// <summary>The wave that is on its way. A field in the game too, so the bridge keeps it up to date.</summary>
        internal static SpawnableWaveBase? _nextWave;

        /// <summary>As in the game, the first one that is ready, until it has spawned.</summary>
        internal static void Refresh()
        {
            if (_nextWave is not TimeBasedWave { Timer.IsOnItsWay: true })
                _nextWave = Waves.Cast<TimeBasedWave>().FirstOrDefault(wave => wave.Timer.IsOnItsWay);
        }
    }
}

namespace Respawning.Waves
{
    public interface IAnimatedWave
    {
        float AnimationDuration { get; }
    }

    public abstract class TimeBasedWave : SpawnableWaveBase, IAnimatedWave
    {
        private protected TimeBasedWave(Faction faction, WaveType type) : base(faction) => Timer = new WaveTimer(type);

        /// <summary>Seconds from the call of the vehicle until the players are there.</summary>
        public float AnimationDuration => WaveState.All.Now.ElementAtOrDefault(WaveManager.Waves.IndexOf(this))?.Animation ?? 0;
        public WaveTimer Timer { get; }
    }

    public class NtfSpawnWave : TimeBasedWave { internal NtfSpawnWave() : base(Faction.FoundationStaff, WaveType.Ntf) { } }
    public class ChaosSpawnWave : TimeBasedWave { internal ChaosSpawnWave() : base(Faction.FoundationEnemy, WaveType.Chaos) { } }
    public class NtfMiniWave : TimeBasedWave { internal NtfMiniWave() : base(Faction.FoundationStaff, WaveType.NtfMini) { } }
    public class ChaosMiniWave : TimeBasedWave { internal ChaosMiniWave() : base(Faction.FoundationEnemy, WaveType.ChaosMini) { } }

    /// <summary>The clock of a wave, which plugins can only read.</summary>
    public class WaveTimer
    {
        private readonly WaveType _type;
        private WaveSnapshot _known;
        private float? _readySince;

        internal WaveTimer(WaveType type) => _type = type;

        /// <summary>Below 0 while the wave is on its way. The server stops at 0, so the rest is counted here.</summary>
        public float TimeLeft => Read().SecondsRemaining > 0 || _readySince is not { } since ? _known.SecondsRemaining : since - Time.time;

        public bool IsReadyToSpawn => TimeLeft <= 0;
        public bool IsForcefullyPaused => Read().IsForcePaused;

        /// <summary>The server does not tell of the short pauses after another wave.</summary>
        public bool IsPaused => Read().Tokens <= 0;

        internal WaveSnapshot State => Read();
        internal bool IsOnItsWay => Read().Type == _type && _readySince is not null && _known is { Tokens: > 0, IsForcePaused: false };

        private WaveSnapshot Read()
        {
            if (!ServerTurn.IsOpen)
                return _known;
            _known = Respawn.Waves.FirstOrDefault(wave => wave.Type == _type);
            _readySince = _known.SecondsRemaining > 0 || !Round.State.IsStarted ? null : _readySince ?? Time.time;
            return _known;
        }
    }
}
