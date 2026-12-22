using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyFirearmFirePostOffer()
    {
        const string gate = "SLFORGE_PRIVATE_FIREARM_FIRE_POST";
        const string voice = "SLFORGE_PRIVATE_VOICE_OBSERVATIONS";
        const string round = "SLFORGE_PRIVATE_ROUND_OBSERVATIONS";
        string? savedGate = Environment.GetEnvironmentVariable(gate);
        string? savedVoice = Environment.GetEnvironmentVariable(voice);
        string? savedRound = Environment.GetEnvironmentVariable(round);
        const nint token = 8973;
        const nint layeredToken = 8974;
        const nint offToken = 8975;
        nint attachedToken = 0;
        try
        {
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;

            // Gate ON, voice OFF, round OFF: capacities below 544 never expose a partial
            // tail; the full 544 offer keeps +504/+512/+520 (voice) explicitly null.
            Environment.SetEnvironmentVariable(gate, "1");
            Environment.SetEnvironmentVariable(voice, null);
            Environment.SetEnvironmentVariable(round, null);
            var host = GameHost.WithNativeReads(token + 1, services, 8, static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attachedToken = token;
            owner.CompleteStart();
            BindCosts(token);
            foreach (uint capacity in new uint[] { 528, 536, 543 })
            {
                Events shortOffer = default;
                Check(get(token, &shortOffer, capacity) == 0 && shortOffer.Bytes == 56 &&
                    shortOffer.ShotFired == null && shortOffer.DryFired == null &&
                    shortOffer.VoiceChannelChanged == null && shortOffer.MuteFlagsChanged == null &&
                    shortOffer.VoiceStartedTransmitting == null,
                    "Partial tail or disabled voice offer leaked at capacity " + capacity);
            }

            Events offer = default;
            Check(get(token, &offer, 544) == 0 && offer.Bytes == 544 &&
                offer.ItemPickedUp != null && offer.FirearmAdsChanged != null &&
                offer.ShotFired != null && offer.DryFired != null &&
                offer.WaveSpawned == null && offer.RoundRestartRequested == null &&
                offer.WaitingForPlayersEntered == null &&
                offer.VoiceChannelChanged == null && offer.MuteFlagsChanged == null &&
                offer.VoiceStartedTransmitting == null,
                "544 firearm-fire offer missed its slots or leaked disabled voice/round slots");
            Check(offer.ShotFired(token, null) == (int)NotificationStatus.InvalidInput &&
                offer.DryFired(token, null) == (int)NotificationStatus.InvalidInput,
                "Null firearm-fire payload accepted");

            var actor = new PlayerIdentityV1 { ConnectionId = 0, NetId = 29, PlayerId = 7, Incarnation = 11 };
            var shot = new ShotFiredPostV1
            {
                Actor = actor, Serial = 65535, ItemType = 23, AmmoType = 29, Bullets = 64,
            };
            var dry = new DryFiredPostV1 { Actor = actor, Serial = 65535, ItemType = 23 };
            Check(offer.ShotFired(0, &shot) == (int)NotificationStatus.HostError &&
                offer.DryFired(0, &dry) == (int)NotificationStatus.HostError,
                "Unknown owner accepted a copied firearm-fire row");

            var bad = shot;
            bad.Actor.ConnectionId = -1;
            Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.InvalidInput,
                "Negative shot actor accepted");
            bad = shot;
            bad.Actor.Reserved = 1;
            Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.InvalidInput,
                "Dirty shot actor padding accepted");
            bad = shot;
            bad.Serial = 65536;
            Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.InvalidInput,
                "Out-of-range shot serial accepted");
            foreach (int bullets in new[] { int.MinValue, -1, 65, 256 })
            {
                bad = shot;
                bad.Bullets = bullets;
                Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.InvalidInput,
                    "Invalid shot bullet count accepted");
            }
            foreach (int bullets in new[] { 0, 1, 64 })
            {
                bad = shot;
                bad.Bullets = bullets;
                Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.Ok,
                    "Valid shot bullet count refused");
            }
            foreach (uint serial in new uint[] { 0, 65535 })
            {
                bad = shot;
                bad.Serial = serial;
                Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.Ok,
                    "Valid shot serial refused");
            }
            bad = shot;
            bad.ItemType = -1;
            bad.AmmoType = int.MaxValue;
            Check(offer.ShotFired(token, &bad) == (int)NotificationStatus.Ok,
                "Raw item/ammo codes were filtered beyond Named");
            var rawShot = new ShotFiredPostV1();
            Check(offer.ShotFired(token, &rawShot) == (int)NotificationStatus.Ok,
                "Named-permitted raw zero shot row refused");

            var badDry = dry;
            badDry.Actor.ConnectionId = -1;
            Check(offer.DryFired(token, &badDry) == (int)NotificationStatus.InvalidInput,
                "Negative dry actor accepted");
            badDry = dry;
            badDry.Actor.Reserved = 1;
            Check(offer.DryFired(token, &badDry) == (int)NotificationStatus.InvalidInput,
                "Dirty dry actor padding accepted");
            badDry = dry;
            badDry.Serial = 65536;
            Check(offer.DryFired(token, &badDry) == (int)NotificationStatus.InvalidInput,
                "Out-of-range dry serial accepted");
            badDry = dry;
            badDry.ReservedTail = 1;
            Check(offer.DryFired(token, &badDry) == (int)NotificationStatus.InvalidInput,
                "Dirty dry tail accepted");
            var rawDry = new DryFiredPostV1();
            Check(offer.DryFired(token, &rawDry) == (int)NotificationStatus.Ok,
                "Named-permitted raw zero dry row refused");
            Check(offer.DryFired(token, &dry) == (int)NotificationStatus.Ok,
                "Boundary dry serial refused");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Firearm-fire owner did not retire");
            attachedToken = 0;
            Check(offer.ShotFired(token, &shot) == (int)NotificationStatus.HostError &&
                offer.DryFired(token, &dry) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied valid firearm-fire rows");

            // Gate ON with voice and round ON: 528/536/543 keep the complete voice 528
            // profile without exposing either new slot; 544 exposes all three offers.
            Environment.SetEnvironmentVariable(voice, "1");
            Environment.SetEnvironmentVariable(round, "1");
            var layeredHost = GameHost.WithNativeReads(layeredToken + 1, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var layeredOwner = ManagedEventOwner.BeginStart(layeredToken, layeredHost, new NativePluginCost());
            attachedToken = layeredToken;
            layeredOwner.CompleteStart();
            BindCosts(layeredToken);
            foreach (uint capacity in new uint[] { 528, 536, 543 })
            {
                Events layeredShort = default;
                Check(get(layeredToken, &layeredShort, capacity) == 0 && layeredShort.Bytes == 528 &&
                    layeredShort.WaveSpawned != null && layeredShort.RoundRestartRequested != null &&
                    layeredShort.WaitingForPlayersEntered != null &&
                    layeredShort.VoiceChannelChanged != null && layeredShort.MuteFlagsChanged != null &&
                    layeredShort.VoiceStartedTransmitting != null &&
                    layeredShort.ShotFired == null && layeredShort.DryFired == null,
                    "Partial firearm-fire offer leaked or changed the 528 profile at capacity " + capacity);
            }
            Events layered = default;
            Check(get(layeredToken, &layered, 544) == 0 && layered.Bytes == 544 &&
                layered.WaveSpawned != null && layered.RoundRestartRequested != null &&
                layered.WaitingForPlayersEntered != null &&
                layered.VoiceChannelChanged != null && layered.MuteFlagsChanged != null &&
                layered.VoiceStartedTransmitting != null &&
                layered.ShotFired != null && layered.DryFired != null,
                "544 layered offer missed one of the earlier or new slots");
            Check(ManagedEventOwner.StopHost(layeredToken) == GameOwnerStatus.Ok,
                "Layered firearm-fire owner did not retire");
            attachedToken = 0;

            // Gate OFF with voice and round ON: capacity 528 and 544 both return the same
            // complete 528 profile and keep both new slots null.
            Environment.SetEnvironmentVariable(gate, null);
            var offHost = GameHost.WithNativeReads(offToken + 1, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var offOwner = ManagedEventOwner.BeginStart(offToken, offHost, new NativePluginCost());
            attachedToken = offToken;
            offOwner.CompleteStart();
            BindCosts(offToken);
            Events quiet = default;
            Events longer = default;
            Check(get(offToken, &quiet, 528) == 0 && get(offToken, &longer, 544) == 0 &&
                quiet.Bytes == 528 && longer.Bytes == 528 &&
                longer.WaveSpawned != null && longer.VoiceChannelChanged != null &&
                longer.MuteFlagsChanged != null && longer.VoiceStartedTransmitting != null &&
                longer.ShotFired == null && longer.DryFired == null,
                "Gate-off longer capacity changed the 528 profile or exposed new slots");
            for (int i = 0; i < 528; i++)
                Check(((byte*)&quiet)[i] == ((byte*)&longer)[i], "Gate-off 528 profile bytes changed");
            delegate* unmanaged[Cdecl]<nint, ShotFiredPostV1*, int> directShot = &GameIngress.ShotFired;
            delegate* unmanaged[Cdecl]<nint, DryFiredPostV1*, int> directDry = &GameIngress.DryFired;
            Check(directShot(offToken, &shot) == (int)NotificationStatus.HostError &&
                directDry(offToken, &dry) == (int)NotificationStatus.HostError,
                "Flag-off owner accepted a direct firearm-fire callback");
            Check(ManagedEventOwner.StopHost(offToken) == GameOwnerStatus.Ok,
                "Gate-off firearm-fire owner did not retire");
            attachedToken = 0;
            Console.WriteLine("PASS: firearm fire post 528/543/544, voice-off tail, gate-off 528 profile, malformed and valid retired callbacks");
        }
        finally
        {
            if (attachedToken != 0) ManagedEventOwner.StopHost(attachedToken);
            Environment.SetEnvironmentVariable(gate, savedGate);
            Environment.SetEnvironmentVariable(voice, savedVoice);
            Environment.SetEnvironmentVariable(round, savedRound);
        }
    }
}
