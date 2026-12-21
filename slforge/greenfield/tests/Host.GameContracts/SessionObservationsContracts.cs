using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifySessionObservationsOffer()
    {
        const string gate = "SLFORGE_PRIVATE_SESSION_OBSERVATIONS";
        const string leaving = "SLFORGE_PRIVATE_PLAYER_LEAVING";
        string? oldGate = Environment.GetEnvironmentVariable(gate);
        string? oldLeaving = Environment.GetEnvironmentVariable(leaving);
        const nint token = 8941;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(gate, "1");
            Environment.SetEnvironmentVariable(leaving, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8942, services, 8, static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            foreach (uint capacity in new uint[] { 440, 448, 456, 463 })
            {
                Events shortOffer = default;
                Check(get(token, &shortOffer, capacity) == 0 && shortOffer.Bytes == 440 &&
                    shortOffer.PlayerLeaving != null && shortOffer.AbilityUsed == null &&
                    shortOffer.TeslaShocked == null && shortOffer.DecontaminationPhaseChanged == null,
                    "An incomplete session-observations offer leaked or changed the 440 profile");
            }
            Events offer = default;
            Check(get(token, &offer, 464) == 0 && offer.Bytes == 464 &&
                offer.AbilityUsed != null && offer.TeslaShocked != null &&
                offer.DecontaminationPhaseChanged != null && offer.PlayerLeaving != null,
                "Complete observation offer missed a slot");

            var ability = new SessionAbilityUsedV1 { Role = -129 };
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.InvalidInput, "Small role accepted");
            ability.Role = 128;
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.InvalidInput, "Large role accepted");
            ability.Role = -128;
            ability.AbilityIndex = -1;
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.InvalidInput, "Invalid index accepted");
            ability.AbilityIndex = 0;
            ability.Actor.ConnectionId = -1;
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.InvalidInput, "Invalid actor accepted");
            ability.Actor.ConnectionId = 0;
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.Ok, "Named-permitted raw values refused");

            var tesla = new SessionTeslaShockedV1 { Reserved = 1 };
            Check(offer.TeslaShocked(token, &tesla) == (int)NotificationStatus.InvalidInput, "Dirty tail accepted");
            tesla.Reserved = 0;
            tesla.Actor.Reserved = 1;
            Check(offer.TeslaShocked(token, &tesla) == (int)NotificationStatus.InvalidInput, "Dirty identity accepted");
            tesla.Actor.Reserved = 0;
            Check(offer.TeslaShocked(token, &tesla) == (int)NotificationStatus.Ok, "Valid gate observation refused");

            var phase = new SessionDecontaminationPhaseV1 { PhaseIndex = -1 };
            Check(offer.DecontaminationPhaseChanged(token, &phase) == (int)NotificationStatus.InvalidInput, "Negative phase accepted");
            phase.PhaseIndex = 0;
            foreach (float bad in new float[] { -1, float.NaN, float.PositiveInfinity })
            {
                phase.Elapsed = bad;
                Check(offer.DecontaminationPhaseChanged(token, &phase) == (int)NotificationStatus.InvalidInput, "Invalid elapsed accepted");
            }
            phase.Elapsed = BitConverter.Int32BitsToSingle(int.MinValue);
            Check(offer.DecontaminationPhaseChanged(token, &phase) == (int)NotificationStatus.Ok, "Valid negative zero refused");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Owner did not retire");
            attached = false;
            Check(offer.AbilityUsed(token, &ability) == (int)NotificationStatus.HostError &&
                offer.TeslaShocked(token, &tesla) == (int)NotificationStatus.HostError &&
                offer.DecontaminationPhaseChanged(token, &phase) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied valid observation rows");
            Console.WriteLine("PASS: session observations 440/463/464, malformed and valid retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(gate, oldGate);
            Environment.SetEnvironmentVariable(leaving, oldLeaving);
        }
    }
}
