namespace SLForge.SDK.Plugin;

/// <summary>Copied details of a valid request to start using an ordinary Medkit.</summary>
public readonly record struct MedkitStartAdmission(
    int ConnectionId, ulong PlayerIncarnation, uint Serial, byte BleedingIntensity)
{
    public const string Target = "Medicine.MedkitStartAdmission";
    public const uint Schema = 1;
}

public enum MedkitStartDecision
{
    /// <summary>Keep native admission; this cannot force a start.</summary>
    UseVanilla = 0,
    /// <summary>Decline before any native use, inventory lock or positive status.</summary>
    DenyStart = 1,
}

public sealed partial class MedkitActivationHooks
{
    internal Action<Func<MedkitStartAdmission, MedkitStartDecision>>? RegisterStartAdmission;

    /// <summary>
    /// Register the exclusive stock Medkit start policy in OnEnabled. It is
    /// separate from activation and only receives copied inputs. Game-state
    /// and native service calls, owner queue submissions and timers are
    /// unavailable during this decision. A matching host without the optional bridge throws NotSupportedException.
    /// Unload retires the policy before OnDisabled.
    /// </summary>
    public void OnStartAdmission(Func<MedkitStartAdmission, MedkitStartDecision> policy)
    {
        ArgumentNullException.ThrowIfNull(policy);
        var register = RegisterStartAdmission
            ?? throw new InvalidOperationException("Register Medkit start admission inside OnEnabled");
        register(policy);
    }
}

/// <summary>Marks SDK work originating in this synchronous decision, including
/// the normal execution-context flow into an async continuation.</summary>
internal static class MedkitStartPolicyPhase
{
    static readonly System.Threading.AsyncLocal<bool> active = new();

    internal static bool IsActive => active.Value;

    internal static InvalidOperationException OwnerWorkRejected() =>
        new("Medkit start admission cannot queue owner work");

    internal static Scope Enter()
    {
        bool previous = active.Value;
        active.Value = true;
        return new Scope(previous);
    }

    internal readonly struct Scope(bool previous) : IDisposable
    {
        public void Dispose() => active.Value = previous;
    }
}
