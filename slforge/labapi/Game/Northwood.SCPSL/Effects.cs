extern alias sdk;
using CustomPlayerEffects;
using InventorySystem.Items.MarshmallowMan;
using Mirror;
using PlayerRoles;
using PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter;
using SdkEffects = sdk::SLForge.SDK.Features.Effects.Effects;

/// <summary>A player's effects, and what happens to them when the role changes.</summary>
public class PlayerEffectsController : NetworkBehaviour
{
    // Plugins read it by its name.
    private readonly ReferenceHub _hub;

    internal PlayerEffectsController(ReferenceHub hub)
    {
        _hub = hub;
        AllEffects = StatusEffectBase.AllOf(hub);
    }

    public StatusEffectBase[] AllEffects { get; }
    public int EffectsLength => AllEffects.Length;
    public IEnumerable<StatusEffectBase> EnabledEffects => AllEffects.Where(effect => effect.IsEnabled);

    public bool TryGetEffect(string effectName, out StatusEffectBase? playerEffect) =>
        (playerEffect = AllEffects.FirstOrDefault(effect => effect.name.StartsWith(effectName, StringComparison.InvariantCultureIgnoreCase))) is not null;

    public bool TryGetEffect<T>(out T? playerEffect) where T : StatusEffectBase =>
        (playerEffect = AllEffects.OfType<T>().FirstOrDefault()) is not null;

    public T? GetEffect<T>() where T : StatusEffectBase => TryGetEffect(out T? effect) ? effect : null;

    public void DisableAllEffects()
    {
        foreach (StatusEffectBase effect in AllEffects)
            effect.ServerDisable();
    }

    /// <summary>The server calls it when something has patched it, and otherwise ends the effects itself.</summary>
    [ServerCalls]
    private void OnRoleChanged(ReferenceHub targetHub, PlayerRoleBase oldRole, PlayerRoleBase newRole)
    {
        if (targetHub != _hub)
            return;
        bool hasDied = oldRole.Team != Team.Dead && newRole.Team == Team.Dead;
        foreach (StatusEffectBase effect in AllEffects)
        {
            if (hasDied)
                effect.OnDeath(oldRole);
            else
                effect.OnRoleChanged(oldRole, newRole);
        }
    }

    internal void ChangeRole(RoleTypeId oldRole, RoleTypeId newRole) =>
        OnRoleChanged(_hub, new PlayerRoleBase(oldRole), new PlayerRoleBase(newRole));
}

/// <summary>Marks a method that the server really calls, so that a patch of it does something.</summary>
[AttributeUsage(AttributeTargets.Method)]
internal sealed class ServerCallsAttribute : Attribute;

public class Scp559Effect : StatusEffectBase { internal Scp559Effect() { } public override EffectClassification Classification => EffectClassification.Technical; }
public class Scp956Target : StatusEffectBase { internal Scp956Target() { } public override EffectClassification Classification => EffectClassification.Technical; }
public class Snowed : StatusEffectBase { internal Snowed() { } }

namespace CustomPlayerEffects
{
    /// <summary>One effect of one player. The server keeps its state; <c>Duration</c> and <c>TimeLeft</c> are not here.</summary>
    public abstract class StatusEffectBase : UnityEngine.MonoBehaviour, IEquatable<StatusEffectBase>
    {
        public enum EffectClassification { Technical, Negative, Mixed, Positive }

        internal StatusEffectBase() => name = GetType().Name;

        public ReferenceHub Hub { get; private set; } = null!;
        public virtual EffectClassification Classification => EffectClassification.Negative;
        public virtual byte MaxIntensity => byte.MaxValue;
        private SdkEffects Effects => Hub.Player.Effects;

        /// <summary>Asks plugins about a change made while the server cannot: effect, intensity, duration.</summary>
        internal static Func<StatusEffectBase, byte, float, (bool IsAllowed, byte Intensity, float Duration)>? Changing;

        /// <summary>The intensity last heard of.</summary>
        internal byte Known { get; set; }

        public byte Intensity
        {
            get
            {
                if (ServerTurn.IsOpen)
                    Known = Effects.TryGetIntensity(name, out byte intensity) ? intensity : (byte)0;
                return Known;
            }
            set => Change(value, 0, (intensity, _) => Effects.TrySetIntensity(name, intensity));
        }

        public void ServerSetState(byte intensity, float duration = 0f, bool addDuration = false)
        {
            if (addDuration && IsEnabled)
                throw new NotSupportedException("The time an effect has left cannot be extended yet");
            Change(intensity, duration, (value, seconds) => Effects.TrySet(name, value, seconds));
        }

        private void Change(byte intensity, float duration, Action<byte, float> apply)
        {
            if (ServerTurn.IsOpen)
            {
                // The server asks plugins itself.
                apply(intensity, duration);
                return;
            }
            // Plugins expect to hear of it before the next line of the one that does it.
            var change = Changing?.Invoke(this, intensity, duration) ?? (true, intensity, duration);
            if (!change.IsAllowed)
                return;
            Known = change.Intensity;
            ServerTurn.DoSettled(() => apply(change.Intensity, change.Duration));
        }

        public bool IsEnabled
        {
            get => Intensity > 0;
            set
            {
                if (value != IsEnabled)
                    Intensity = (byte)(value ? 1 : 0);
            }
        }

        public void ServerDisable() => DisableEffect();
        protected virtual void DisableEffect()
        {
            if (Known > 0 || ServerTurn.IsOpen)
                Change(0, 0, (_, _) => Effects.TryEnd(name));
        }
        internal virtual void OnRoleChanged(PlayerRoleBase previousRole, PlayerRoleBase newRole) => DisableEffect();
        internal virtual void OnDeath(PlayerRoleBase previousRole) => DisableEffect();

        public bool Equals(StatusEffectBase? other) => ReferenceEquals(this, other);
        public override bool Equals(object? obj) => ReferenceEquals(this, obj);
        public override int GetHashCode() => base.GetHashCode();

        internal static StatusEffectBase[] AllOf(ReferenceHub hub)
        {
            StatusEffectBase[] all =
            [
                new Scp1853(), new AmnesiaVision(), new AmnesiaItems(), new Asphyxiated(), new Scp1344(),
                new Scp1344Detected(), new Bleeding(), new Blurred(), new Burned(), new Concussed(), new Corroding(),
                new PocketCorroding(), new Deafened(), new Decontaminating(), new Disabled(), new Ensnared(),
                new Exhausted(), new Flashed(), new Hemorrhage(), new Invigorated(), new Poisoned(), new Scp207(),
                new AntiScp207(), new Invisible(), new Sinkhole(), new Stained(), new SeveredHands(), new RainbowTaste(),
                new BodyshotReduction(), new DamageReduction(), new MovementBoost(), new Vitality(), new Traumatized(),
                new CardiacArrest(), new SoundtrackMute(), new SpawnProtected(), new InsufficientLighting(), new Scanned(),
                new Strangled(), new Ghostly(), new SilentWalk(), new FogControl(), new Slowness(), new BecomingFlamingo(),
                new Blindness(), new SeveredEyes(), new PitDeath(), new Scp1576(), new Fade(), new Lightweight(),
                new HeavyFooted(), new SugarRush(), new Spicy(), new Prismatic(), new Metal(), new SugarHigh(),
                new SugarCrave(), new OrangeCandy(), new OrangeWitness(), new TraumatizedByEvil(), new WhiteCandy(),
                new SlowMetabolism(), new TemporaryBypass(), new Scp1509Resurrected(), new NightVision(),
                new FocusedVision(), new AnomalousRegeneration(), new AnomalousTarget(), new MouseLock(), new Hexed(),
                new Grappled(), new BarbedWire(), new Rappelling(), new MarshmallowEffect(), new Scp559Effect(),
                new Scp956Target(), new Snowed(),
            ];
            foreach (StatusEffectBase effect in all)
                effect.Hub = hub;
            return all;
        }
    }

    public abstract class CokeBase : StatusEffectBase
    {
        internal CokeBase() { }
        public override EffectClassification Classification => EffectClassification.Mixed;
    }

    public class Scp1853 : StatusEffectBase { internal Scp1853() { } public override EffectClassification Classification => EffectClassification.Positive; public override byte MaxIntensity => 20; }
    public class AmnesiaVision : StatusEffectBase { internal AmnesiaVision() { } }
    public class AmnesiaItems : StatusEffectBase { internal AmnesiaItems() { } }
    public class Asphyxiated : StatusEffectBase { internal Asphyxiated() { } }
    public class Scp1344 : StatusEffectBase { internal Scp1344() { } public override EffectClassification Classification => EffectClassification.Mixed; }
    public class Scp1344Detected : StatusEffectBase { internal Scp1344Detected() { } }
    public class Bleeding : StatusEffectBase { internal Bleeding() { } }
    public class Blurred : StatusEffectBase { internal Blurred() { } }
    public class Burned : StatusEffectBase { internal Burned() { } }
    public class Concussed : StatusEffectBase { internal Concussed() { } }
    public class Corroding : StatusEffectBase { internal Corroding() { } }
    public class PocketCorroding : StatusEffectBase { internal PocketCorroding() { } }
    public class Deafened : StatusEffectBase { internal Deafened() { } }
    public class Decontaminating : StatusEffectBase { internal Decontaminating() { } }
    public class Disabled : StatusEffectBase { internal Disabled() { } }
    public class Ensnared : StatusEffectBase { internal Ensnared() { } }
    public class Exhausted : StatusEffectBase { internal Exhausted() { } }
    public class Flashed : StatusEffectBase { internal Flashed() { } }
    public class Hemorrhage : StatusEffectBase { internal Hemorrhage() { } }
    public class Invigorated : StatusEffectBase { internal Invigorated() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Poisoned : StatusEffectBase { internal Poisoned() { } }
    public class Scp207 : CokeBase { internal Scp207() { } }
    public class AntiScp207 : CokeBase { internal AntiScp207() { } }
    public class Invisible : StatusEffectBase { internal Invisible() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Sinkhole : StatusEffectBase { internal Sinkhole() { } }
    public class Stained : StatusEffectBase { internal Stained() { } }
    public class SeveredHands : StatusEffectBase { internal SeveredHands() { } }
    public class RainbowTaste : StatusEffectBase { internal RainbowTaste() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class BodyshotReduction : StatusEffectBase { internal BodyshotReduction() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class DamageReduction : StatusEffectBase { internal DamageReduction() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class MovementBoost : StatusEffectBase { internal MovementBoost() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Vitality : StatusEffectBase { internal Vitality() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Traumatized : StatusEffectBase { internal Traumatized() { } }
    public class CardiacArrest : StatusEffectBase { internal CardiacArrest() { } }
    public class SoundtrackMute : StatusEffectBase { internal SoundtrackMute() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class SpawnProtected : StatusEffectBase { internal SpawnProtected() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class InsufficientLighting : StatusEffectBase { internal InsufficientLighting() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class Scanned : StatusEffectBase { internal Scanned() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class Strangled : StatusEffectBase { internal Strangled() { } }
    public class Ghostly : StatusEffectBase { internal Ghostly() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class SilentWalk : StatusEffectBase { internal SilentWalk() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class FogControl : StatusEffectBase { internal FogControl() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class Slowness : StatusEffectBase { internal Slowness() { } }
    public class BecomingFlamingo : StatusEffectBase { internal BecomingFlamingo() { } }
    public class Blindness : StatusEffectBase { internal Blindness() { } }
    public class SeveredEyes : StatusEffectBase { internal SeveredEyes() { } }
    public class PitDeath : StatusEffectBase { internal PitDeath() { } }
    public class Scp1576 : StatusEffectBase { internal Scp1576() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class Fade : StatusEffectBase { internal Fade() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Lightweight : StatusEffectBase { internal Lightweight() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class HeavyFooted : StatusEffectBase { internal HeavyFooted() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class SugarRush : StatusEffectBase { internal SugarRush() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Spicy : StatusEffectBase { internal Spicy() { } }
    public class Prismatic : StatusEffectBase { internal Prismatic() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class Metal : StatusEffectBase { internal Metal() { } public override EffectClassification Classification => EffectClassification.Mixed; }
    public class SugarHigh : StatusEffectBase { internal SugarHigh() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class SugarCrave : StatusEffectBase { internal SugarCrave() { } }
    public class OrangeCandy : StatusEffectBase { internal OrangeCandy() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class OrangeWitness : StatusEffectBase { internal OrangeWitness() { } }
    public class TraumatizedByEvil : StatusEffectBase { internal TraumatizedByEvil() { } }
    public class WhiteCandy : StatusEffectBase { internal WhiteCandy() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class SlowMetabolism : StatusEffectBase { internal SlowMetabolism() { } }
    public class TemporaryBypass : StatusEffectBase { internal TemporaryBypass() { } }
    public class Scp1509Resurrected : StatusEffectBase { internal Scp1509Resurrected() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class NightVision : StatusEffectBase { internal NightVision() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class FocusedVision : StatusEffectBase { internal FocusedVision() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class AnomalousRegeneration : StatusEffectBase { internal AnomalousRegeneration() { } public override EffectClassification Classification => EffectClassification.Positive; }
    public class AnomalousTarget : StatusEffectBase { internal AnomalousTarget() { } }
    public class MouseLock : StatusEffectBase { internal MouseLock() { } public override EffectClassification Classification => EffectClassification.Technical; }
    public class Hexed : StatusEffectBase { internal Hexed() { } }
    public class Grappled : StatusEffectBase { internal Grappled() { } }
    public class BarbedWire : StatusEffectBase { internal BarbedWire() { } }
}

namespace PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter
{
    public class Rappelling : StatusEffectBase { internal Rappelling() { } public override EffectClassification Classification => EffectClassification.Technical; }
}

namespace InventorySystem.Items.MarshmallowMan
{
    public class MarshmallowEffect : StatusEffectBase { internal MarshmallowEffect() { } }
}
