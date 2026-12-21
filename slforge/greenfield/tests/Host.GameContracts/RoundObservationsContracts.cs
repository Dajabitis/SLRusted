using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyRoundObservationsOffer()
    {
        const string gate = "SLFORGE_PRIVATE_ROUND_OBSERVATIONS";
        const string prior = "SLFORGE_PRIVATE_PLAYER_TRANSITIONS";
        string? oldGate = Environment.GetEnvironmentVariable(gate);
        string? oldPrior = Environment.GetEnvironmentVariable(prior);
        const nint token = 8951;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(gate, "1");
            Environment.SetEnvironmentVariable(prior, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8952, services, 8, static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            foreach (uint capacity in new uint[] { 480, 488, 496, 503 })
            {
                Events shortOffer = default;
                Check(get(token, &shortOffer, capacity) == 0 && shortOffer.Bytes == 480 &&
                    shortOffer.PlayerEscaped != null && shortOffer.PlayerTeleported != null &&
                    shortOffer.WaveSpawned == null && shortOffer.RoundRestartRequested == null &&
                    shortOffer.WaitingForPlayersEntered == null,
                    "Partial round-observations offer leaked or changed the 480 profile");
            }

            Events offer = default;
            Check(get(token, &offer, 504) == 0 && offer.Bytes == 504 &&
                offer.WaveSpawned != null && offer.RoundRestartRequested != null &&
                offer.WaitingForPlayersEntered != null, "Complete round-observations offer missed a slot");

            var wave = new WaveSpawnedPostV1 { Wave = -1 };
            Check(offer.WaveSpawned(token, &wave) == (int)NotificationStatus.InvalidInput, "Negative wave accepted");
            wave.Wave = 4;
            Check(offer.WaveSpawned(token, &wave) == (int)NotificationStatus.InvalidInput, "Unknown wave accepted");
            wave.Wave = 0;
            wave.Spawned = -1;
            Check(offer.WaveSpawned(token, &wave) == (int)NotificationStatus.InvalidInput, "Negative committed count accepted");
            wave.Spawned = 0;
            for (int kind = 0; kind <= 3; kind++)
            {
                wave.Wave = kind;
                Check(offer.WaveSpawned(token, &wave) == (int)NotificationStatus.Ok, "Known zero-count wave refused");
            }

            var request = new RoundRestartRequestedPostV1 { Automatic = 2 };
            Check(offer.RoundRestartRequested(token, &request) == (int)NotificationStatus.InvalidInput, "Unknown automatic value accepted");
            request.Automatic = 0;
            request.Reserved = 1;
            Check(offer.RoundRestartRequested(token, &request) == (int)NotificationStatus.InvalidInput, "Dirty request padding accepted");
            request.Reserved = 0;
            Check(offer.RoundRestartRequested(token, &request) == (int)NotificationStatus.Ok, "Manual request refused");
            request.Automatic = 1;
            Check(offer.RoundRestartRequested(token, &request) == (int)NotificationStatus.Ok, "Automatic request refused");

            var lobby = new WaitingForPlayersEnteredV1();
            Check(offer.WaitingForPlayersEntered(token, &lobby) == (int)NotificationStatus.InvalidInput, "Zero scene ID accepted");
            lobby.SceneId = 1;
            Check(offer.WaitingForPlayersEntered(token, &lobby) == (int)NotificationStatus.Ok, "Valid scene ID refused");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Owner did not retire");
            attached = false;
            Check(offer.WaveSpawned(token, &wave) == (int)NotificationStatus.HostError &&
                offer.RoundRestartRequested(token, &request) == (int)NotificationStatus.HostError &&
                offer.WaitingForPlayersEntered(token, &lobby) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied valid round rows");
            Console.WriteLine("PASS: round observations 480/503/504, malformed and valid retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(gate, oldGate);
            Environment.SetEnvironmentVariable(prior, oldPrior);
        }
    }
}
