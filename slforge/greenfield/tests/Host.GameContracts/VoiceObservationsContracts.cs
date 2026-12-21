using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyVoiceObservationsOffer()
    {
        const string gate = "SLFORGE_PRIVATE_VOICE_OBSERVATIONS";
        const string prior = "SLFORGE_PRIVATE_ROUND_OBSERVATIONS";
        string? savedGate = Environment.GetEnvironmentVariable(gate);
        string? savedPrior = Environment.GetEnvironmentVariable(prior);
        const nint token = 8971;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(gate, "1");
            Environment.SetEnvironmentVariable(prior, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(token + 1, services, 8, static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            foreach (uint capacity in new uint[] { 504, 512, 520, 527 })
            {
                Events shortOffer = default;
                Check(get(token, &shortOffer, capacity) == 0 && shortOffer.Bytes == 504 &&
                    shortOffer.WaveSpawned != null && shortOffer.RoundRestartRequested != null &&
                    shortOffer.WaitingForPlayersEntered != null &&
                    shortOffer.VoiceChannelChanged == null && shortOffer.MuteFlagsChanged == null &&
                    shortOffer.VoiceStartedTransmitting == null, "Partial voice offer leaked or changed the 504 profile");
            }

            Events offer = default;
            Check(get(token, &offer, 528) == 0 && offer.Bytes == 528 &&
                offer.VoiceChannelChanged != null && offer.MuteFlagsChanged != null &&
                offer.VoiceStartedTransmitting != null, "Complete voice-observations offer missed a slot");
            Check(offer.VoiceChannelChanged(token, null) == (int)NotificationStatus.InvalidInput &&
                offer.MuteFlagsChanged(token, null) == (int)NotificationStatus.InvalidInput &&
                offer.VoiceStartedTransmitting(token, null) == (int)NotificationStatus.InvalidInput, "Null voice payload accepted");

            var actor = new PlayerIdentityV1 { ConnectionId = 0, NetId = 29, PlayerId = 7, Incarnation = 11 };
            var channel = new VoiceChannelChangedPostV1 { Actor = actor };
            foreach (int bad in new[] { int.MinValue, -1, 0, 11, 257 })
            {
                channel.Channel = bad;
                Check(offer.VoiceChannelChanged(token, &channel) == (int)NotificationStatus.InvalidInput,
                    "Unknown or truncated channel accepted");
            }
            channel.Channel = 1;
            channel.ReservedTail = 1;
            Check(offer.VoiceChannelChanged(token, &channel) == (int)NotificationStatus.InvalidInput, "Dirty channel tail accepted");
            channel.ReservedTail = 0;
            channel.Actor.Reserved = 1;
            Check(offer.VoiceChannelChanged(token, &channel) == (int)NotificationStatus.InvalidInput, "Dirty channel actor accepted");
            channel.Actor = actor;
            for (int good = 1; good <= 10; good++)
            {
                channel.Channel = good;
                Check(offer.VoiceChannelChanged(token, &channel) == (int)NotificationStatus.Ok, "Known channel refused");
            }

            var mute = new MuteFlagsChangedPostV1 { Actor = actor };
            foreach (int bad in new[] { -1, 16, 129, 256 })
            {
                mute.Flags = bad;
                Check(offer.MuteFlagsChanged(token, &mute) == (int)NotificationStatus.InvalidInput,
                    "Invalid flags accepted or masked again");
            }
            mute.Flags = 0;
            mute.ReservedTail = 1;
            Check(offer.MuteFlagsChanged(token, &mute) == (int)NotificationStatus.InvalidInput, "Dirty mute tail accepted");
            mute.ReservedTail = 0;
            mute.Actor.Reserved = 1;
            Check(offer.MuteFlagsChanged(token, &mute) == (int)NotificationStatus.InvalidInput, "Dirty mute actor accepted");
            mute.Actor = actor;
            for (int flags = 0; flags <= 15; flags++)
            {
                mute.Flags = flags;
                Check(offer.MuteFlagsChanged(token, &mute) == (int)NotificationStatus.Ok, "Known mute flags refused");
            }

            var invalid = actor;
            invalid.ConnectionId = -1;
            Check(offer.VoiceStartedTransmitting(token, &invalid) == (int)NotificationStatus.InvalidInput,
                "Negative start actor accepted");
            invalid = actor;
            invalid.Reserved = 1;
            Check(offer.VoiceStartedTransmitting(token, &invalid) == (int)NotificationStatus.InvalidInput,
                "Dirty start identity accepted");
            Check(offer.VoiceStartedTransmitting(token, &actor) == (int)NotificationStatus.Ok, "Valid start actor refused");
            var namedPermitted = new PlayerIdentityV1();
            Check(offer.VoiceStartedTransmitting(token, &namedPermitted) == (int)NotificationStatus.Ok,
                "Named-permitted raw values refused");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Voice owner did not retire");
            attached = false;
            Check(offer.VoiceChannelChanged(token, &channel) == (int)NotificationStatus.HostError &&
                offer.MuteFlagsChanged(token, &mute) == (int)NotificationStatus.HostError &&
                offer.VoiceStartedTransmitting(token, &actor) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied valid voice rows");
            Console.WriteLine("PASS: voice observations 504/527/528, malformed and valid retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(gate, savedGate);
            Environment.SetEnvironmentVariable(prior, savedPrior);
        }
    }
}
