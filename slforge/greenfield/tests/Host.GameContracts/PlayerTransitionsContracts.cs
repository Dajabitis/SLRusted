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
}
