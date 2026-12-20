using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // The trusted native consumer supplies writable storage of exactly 'capacity' bytes.
    // The immutable table is copied; no provider buffer or managed object pointer escapes.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int GetGameEvents(nint token, void* output, nuint capacity)
    {
        try
        {
            GameOwnerStatus admission = ManagedEventOwner.Lookup(token, out var owner);
            if (admission != GameOwnerStatus.Ok) return (int)admission;
            if (!owner!.ReadyForEvents) return (int)GameOwnerStatus.BusyRetiring;
            if (RuntimeInformation.ProcessArchitecture != Architecture.X64 || !BitConverter.IsLittleEndian)
                return (int)GameOwnerStatus.InternalError;
            if (output == null || capacity < 8) return (int)GameOwnerStatus.InvalidOutput;

            bool cohort = owner.GeneratorCohortEnabled && capacity >= 96;
            bool facility = owner.FacilityCohortEnabled && capacity >= 120;
            bool round = owner.RoundCohortEnabled && capacity >= 144;
            // Never advertise a fragment of the private cohort or change the default 56-byte table.
            bool arrival = owner.ArrivalEnabled && capacity >= 160;
            bool scp914 = owner.Scp914PostEnabled && capacity >= 184;
            nuint bound = scp914 ? (nuint)184 : arrival ? (nuint)160 : round ? (nuint)144 : facility ? (nuint)120 : cohort ? (nuint)96 : (nuint)56;
            int used = (int)(capacity < bound ? capacity : bound);
            used -= used % sizeof(nint);
            Events advertised = EventProvider.Create();
            if (owner.BeforeDamageEnabled && used >= 56) advertised.BeforeDamage = &BeforeDamage;
            if (!cohort)
            {
                advertised.GeneratorStarted = null;
                advertised.GeneratorEngaged = null;
                advertised.GeneratorUnlocked = null;
                advertised.GeneratorDoorToggled = null;
                advertised.GeneratorActivationStopped = null;
            }
            if (!facility)
            {
                advertised.DoorInteracted = null;
                advertised.ElevatorUsed = null;
                advertised.LockerToggled = null;
            }
            if (!round)
            {
                advertised.RoundStarted = null;
                advertised.RoundEnded = null;
                advertised.RoundRestarted = null;
            }
            if (!arrival)
            {
                advertised.PlayerAdded = null;
                advertised.PlayerJoined = null;
            }
            if (!scp914)
            {
                advertised.Scp914Activated = null;
                advertised.Scp914KnobChanged = null;
                advertised.Scp914CycleCompleted = null;
            }
            if (owner.EventInterest is null) advertised.PlayerHealed = null;
            Events prefix = default;
            Buffer.MemoryCopy(&advertised, &prefix, (long)sizeof(Events), (long)used);
            if (!prefix.HasRequired) return (int)GameOwnerStatus.InvalidOutput;
            prefix.Bytes = (uint)used;
            Buffer.MemoryCopy(&prefix, output, (long)used, (long)used);
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception) { return (int)GameOwnerStatus.InternalError; }
    }
}
