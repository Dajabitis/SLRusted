using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyPlayerTransitionsOffer()
    {
        const string gate = "SLFORGE_PRIVATE_PLAYER_TRANSITIONS";
        const string prior = "SLFORGE_PRIVATE_SESSION_OBSERVATIONS";
        string? oldGate = Environment.GetEnvironmentVariable(gate);
        string? oldPrior = Environment.GetEnvironmentVariable(prior);
        const nint token = 8945;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(gate, "1");
            Environment.SetEnvironmentVariable(prior, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8946, services, 8, static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            foreach (uint capacity in new uint[] { 464, 472, 479 })
            {
                Events shortOffer = default;
                Check(get(token, &shortOffer, capacity) == 0 && shortOffer.Bytes == 464 &&
                    shortOffer.AbilityUsed != null && shortOffer.TeslaShocked != null &&
                    shortOffer.DecontaminationPhaseChanged != null && shortOffer.PlayerEscaped == null &&
                    shortOffer.PlayerTeleported == null,
                    "Partial player-transitions offer leaked or changed the 464 profile");
            }
            Events offer = default;
            Check(get(token, &offer, 480) == 0 && offer.Bytes == 480 &&
                offer.PlayerEscaped != null && offer.PlayerTeleported != null,
                "Complete player-transitions offer missed a slot");

            var escape = new PlayerEscapedPostV1 { Scenario = 0 };
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.InvalidInput, "Invalid scenario 0 accepted");
            escape.Scenario = 5;
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.InvalidInput, "Invalid scenario 5 accepted");
            escape.Scenario = 1;
            escape.NewRole = 128;
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.InvalidInput, "Invalid role 128 accepted");
            escape.NewRole = -129;
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.InvalidInput, "Invalid role -129 accepted");
            escape.NewRole = -128;
            escape.Actor.Reserved = 1;
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.InvalidInput, "Dirty identity accepted");
            escape.Actor.Reserved = 0;
            foreach (int scenario in new int[] { 1, 2, 3, 4 })
            {
                escape.Scenario = scenario;
                Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.Ok, "Named-permitted raw values refused");
            }

            var teleport = new PlayerTeleportedPostV1 { FromY = float.NaN };
            Check(offer.PlayerTeleported(token, &teleport) == (int)NotificationStatus.InvalidInput, "Nonfinite origin accepted");
            teleport.FromY = 0;
            teleport.ToZ = float.PositiveInfinity;
            Check(offer.PlayerTeleported(token, &teleport) == (int)NotificationStatus.InvalidInput, "Nonfinite destination accepted");
            teleport.ToZ = 0;
            teleport.Actor.ConnectionId = -1;
            Check(offer.PlayerTeleported(token, &teleport) == (int)NotificationStatus.InvalidInput, "Invalid actor accepted");
            teleport.Actor.ConnectionId = 0;
            Check(offer.PlayerTeleported(token, &teleport) == (int)NotificationStatus.Ok, "Finite same-point row was refused");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Owner did not retire");
            attached = false;
            Check(offer.PlayerEscaped(token, &escape) == (int)NotificationStatus.HostError &&
                offer.PlayerTeleported(token, &teleport) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied valid transition rows");
            Console.WriteLine("PASS: player transitions 464/479/480, malformed and valid retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(gate, oldGate);
            Environment.SetEnvironmentVariable(prior, oldPrior);
        }
    }

    private static void VerifyPlayerTransitionsGateIndependence()
    {
        const string transitions = "SLFORGE_PRIVATE_PLAYER_TRANSITIONS";
        const string observations = "SLFORGE_PRIVATE_SESSION_OBSERVATIONS";
        string? savedTransitions = Environment.GetEnvironmentVariable(transitions);
        string? savedObservations = Environment.GetEnvironmentVariable(observations);
        try
        {
            VerifySingleOffer(8947, enableTransitions: false, transitions, observations);
            VerifySingleOffer(8949, enableTransitions: true, transitions, observations);
        }
        finally
        {
            Environment.SetEnvironmentVariable(transitions, savedTransitions);
            Environment.SetEnvironmentVariable(observations, savedObservations);
        }
        Console.WriteLine("PASS: independent observation-only 464 and transition-only 480 offers");

        static void VerifySingleOffer(nint token, bool enableTransitions, string transitions, string observations)
        {
            Environment.SetEnvironmentVariable(transitions, enableTransitions ? "1" : null);
            Environment.SetEnvironmentVariable(observations, enableTransitions ? null : "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(token + 1, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            bool attached = true;
            try
            {
                owner.CompleteStart();
                BindCosts(token);
                delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
                Events offer = default;
                Check(get(token, &offer, 480) == 0, "Single-cohort owner did not offer events");
                if (enableTransitions)
                {
                    Check(offer.Bytes == 480 && offer.PlayerEscaped != null && offer.PlayerTeleported != null &&
                        offer.AbilityUsed == null && offer.TeslaShocked == null && offer.DecontaminationPhaseChanged == null,
                        "Transition-only owner implicitly offered a lower observations slot");
                }
                else
                {
                    Check(offer.Bytes == 464 && offer.AbilityUsed != null && offer.TeslaShocked != null &&
                        offer.DecontaminationPhaseChanged != null && offer.PlayerEscaped == null && offer.PlayerTeleported == null,
                        "Observation-only owner implicitly offered an upper transition slot");
                }
                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                    "Single-cohort owner did not retire before changing enable flags");
                attached = false;
            }
            finally
            {
                if (attached) ManagedEventOwner.StopHost(token);
            }
        }
    }
}
