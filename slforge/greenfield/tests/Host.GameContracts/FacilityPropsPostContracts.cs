using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyFacilityPropsPostOffer()
    {
        VerifyFacilityPropRouteCodecs();
        const string gate = "SLFORGE_PRIVATE_FACILITY_PROPS_POST";
        const string preceding = "SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME";
        string? saved = Environment.GetEnvironmentVariable(gate);
        string? savedPreceding = Environment.GetEnvironmentVariable(preceding);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[88];
        var redzone = new Span<byte>(storage, 704);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, AdminToyInteractedPostV1*, int> toy = &GameIngress.AdminToyInteracted;
        delegate* unmanaged[Cdecl]<nint, AudioLogPlaybackStartedPostV1*, int> audio = &GameIngress.AudioLogPlaybackStarted;
        nint attached = 0;
        try
        {
            foreach (var (enabled, priorEnabled, token) in new (bool, bool, nint)[]
                { (true, true, 9511), (true, false, 9512), (false, true, 9513), (false, false, 9514) })
            {
                Environment.SetEnvironmentVariable(gate, enabled ? "1" : null);
                Environment.SetEnvironmentVariable(preceding, priorEnabled ? "1" : null);
                var host = GameHost.WithNativeReads(token + 20, services, 8,
                    static (_, _, _) => { }, static (_, _, _) => { });
                var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
                attached = token;
                owner.CompleteStart();
                BindCosts(token);

                Events previous = default;
                Check(get(token, &previous, 648) == 0 && previous.Major == Events.ContractMajor &&
                    (priorEnabled ? previous.Bytes == 648 && previous.Scp914ItemOutcome != null
                                  : previous.Bytes <= 640 && previous.Scp914ItemOutcome == null), "Lower 648 offer");
                foreach (uint capacity in new uint[] { 648, 655, 656, 663, 664, 672 })
                {
                    bool full = enabled && capacity >= 664;
                    uint used = full ? 664U : previous.Bytes;
                    redzone.Fill(0xB9);
                    Check(get(token, storage + 1, capacity) == 0 && *(uint*)(storage + 1) == used &&
                        ((uint*)(storage + 1))[1] == Events.ContractMajor, "Facility props complete 664 group");
                    Check(new ReadOnlySpan<byte>((byte*)&previous + 4, (int)previous.Bytes - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)previous.Bytes - 4)),
                        "Facility props changed the prior profile's admitted bytes");
                    var offer = (Events*)(storage + 1);
                    if (full)
                        Check(offer->AdminToyInteracted != null && offer->AudioLogPlaybackStarted != null &&
                            (offer->Scp914ItemOutcome != null) == priorEnabled, "Both props independent of SCP-914");
                    for (int i = 0; i < 8; i++) Check(redzone[i] == 0xB9, "Write before output");
                    for (int i = 8 + (int)used; i < redzone.Length; i++)
                        Check(redzone[i] == 0xB9, "Write beyond the advertised facility props prefix");
                }

                var t = new AdminToyInteractedPostV1 {
                    Actor = new PlayerIdentityV1 { PlayerId = -7 }, ToyNetId = 41, ColliderId = 5,
                };
                var a = new AudioLogPlaybackStartedPostV1 { AudioLogNetId = 42 };
                var expected = (int)(enabled ? NotificationStatus.Ok : NotificationStatus.HostError);
                Check(toy(token, &t) == expected && audio(token, &a) == expected, "Valid rows and actual gate");
                if (enabled)
                {
                    var offer = (Events*)(storage + 1);
                    Check(offer->AdminToyInteracted(token, &t) == 0 &&
                        offer->AudioLogPlaybackStarted(token, &a) == 0, "Invoke negotiated delegates");
                    const int invalid = (int)NotificationStatus.InvalidInput;
                    Check(toy(token, null) == invalid && audio(token, null) == invalid, "Absent row");
                    var badToy = t;
                    badToy.Actor.Reserved = 1;
                    Check(toy(token, &badToy) == invalid, "Dirty actor reserved");
                    badToy = t;
                    badToy.Permitted = 2;
                    Check(toy(token, &badToy) == invalid, "Noncanonical permitted");
                    badToy = t;
                    badToy.Destroyed = -1;
                    Check(toy(token, &badToy) == invalid, "Noncanonical destroyed");
                    AudioLogPlaybackStartedPostV1 badAudio = default;
                    Check(audio(token, &badAudio) == invalid, "AudioLog net id zero");
                }

                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Retire facility props owner");
                attached = 0;
                const int retired = (int)NotificationStatus.HostError;
                Check(toy(token, &t) == retired && audio(token, &a) == retired, "Valid rows with a retired owner");
                redzone.Fill(0x37);
                Check(get(token, storage + 1, 664) == (int)GameOwnerStatus.UnknownOwner, "Retired owner still offers routes");
                for (int i = 0; i < redzone.Length; i++) Check(redzone[i] == 0x37, "Retired Get wrote output");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(gate, saved);
            Environment.SetEnvironmentVariable(preceding, savedPreceding);
        }
        Console.WriteLine("PASS: facility props 648/655/656/663/664 prefix, passive rows and retired callbacks");
    }
}
