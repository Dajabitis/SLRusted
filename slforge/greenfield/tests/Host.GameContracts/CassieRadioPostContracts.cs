using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyCassieRadioPostOffer()
    {
        VerifyCassieRadioPayloads();
        const string gate = "SLFORGE_PRIVATE_CASSIE_RADIO_POST";
        const string preceding = "SLFORGE_PRIVATE_STOCK_ITEM_POST";
        string? saved = Environment.GetEnvironmentVariable(gate);
        string? savedPreceding = Environment.GetEnvironmentVariable(preceding);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[84];
        byte* text = stackalloc byte[3] { 0xC3, 0xA9, 0 }; // Valid UTF-8 é+NUL
        byte* nonUtf8 = stackalloc byte[3] { 0xED, 0xA0, 0x80 };
        var sentinel = new Span<byte>(storage, 672);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, CassieAnnouncementQueuedPostV1*, byte*, int> cassie =
            &GameIngress.CassieAnnouncementQueued;
        delegate* unmanaged[Cdecl]<nint, RadioToggledPostV1*, int> radio = &GameIngress.RadioToggled;
        nint attached = 0;
        try
        {
            foreach (var (enabled, priorEnabled, token) in new (bool, bool, nint)[]
                { (true, true, 9411), (true, false, 9412), (false, true, 9413), (false, false, 9414) })
            {
                Environment.SetEnvironmentVariable(gate, enabled ? "1" : null);
                Environment.SetEnvironmentVariable(preceding, priorEnabled ? "1" : null);
                var host = GameHost.WithNativeReads(token + 20, services, 8,
                    static (_, _, _) => { }, static (_, _, _) => { });
                var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
                attached = token;
                owner.CompleteStart();
                BindCosts(token);

                Events baseline = default;
                Check(get(token, &baseline, 616) == 0 && baseline.Major == Events.ContractMajor &&
                    (priorEnabled ? baseline.Bytes == 616 && baseline.JailbirdAttacked != null
                                  : baseline.Bytes <= 584 && baseline.JailbirdAttacked == null),
                    "Exact lower stock prefix depends only on its own flag");
                foreach (uint capacity in new uint[] { 616, 623, 624, 631, 632, 640 })
                {
                    bool full = enabled && capacity >= 632;
                    uint used = full ? 632U : baseline.Bytes;
                    sentinel.Fill(0xB9);
                    Check(get(token, storage + 1, capacity) == 0 && *(uint*)(storage + 1) == used &&
                        ((uint*)(storage + 1))[1] == Events.ContractMajor, "CASSIE/radio prefix width");
                    Check(new ReadOnlySpan<byte>((byte*)&baseline + 4, (int)baseline.Bytes - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)baseline.Bytes - 4)),
                        "CASSIE/radio changed earlier admitted pointer bytes");
                    var offer = (Events*)(storage + 1);
                    if (full)
                    {
                        Check(offer->CassieAnnouncementQueued != null && offer->RadioToggled != null &&
                            (offer->JailbirdAttacked != null) == priorEnabled, "Offer both routes without opening stock items");
                    }
                    for (int i = 0; i < 8; i++) Check(sentinel[i] == 0xB9, "Write before output");
                    for (int i = 8 + (int)used; i < sentinel.Length; i++)
                        Check(sentinel[i] == 0xB9, "Write beyond CASSIE/radio prefix");
                }

                var c = new CassieAnnouncementQueuedPostV1 { ContentBytes = 3, Background = 1, SubtitlesMode = 2,
                    Priority = -0.0f };
                var r = new RadioToggledPostV1 { Actor = new PlayerIdentityV1 { PlayerId = -7 },
                    Serial = ushort.MaxValue, Enabled = 1, Range = byte.MaxValue };
                var expected = (int)(enabled ? NotificationStatus.Ok : NotificationStatus.HostError);
                Check(cassie(token, &c, text) == expected && radio(token, &r) == expected, "Valid rows and actual gate");
                if (enabled)
                {
                    var offer = (Events*)(storage + 1);
                    Check(offer->CassieAnnouncementQueued(token, &c, text) == 0 && offer->RadioToggled(token, &r) == 0,
                        "Invoke the actual two negotiated delegates");
                    const int invalid = (int)NotificationStatus.InvalidInput;
                    Check(cassie(token, null, text) == invalid && radio(token, null) == invalid, "Absent row");
                    Check(cassie(token, &c, null) == invalid, "Null nonempty CASSIE content");
                    var bad = c;
                    bad.ContentBytes = (uint)CassieRadioPayloads.CassieMaxUtf8Bytes + 1;
                    Check(cassie(token, &bad, text) == invalid, "Cap rejected before touching caller memory");
                    bad = c;
                    bad.SubtitlesMode = 4;
                    Check(cassie(token, &bad, text) == invalid, "Invalid subtitle mode");
                    bad = c;
                    bad.Priority = float.NaN;
                    Check(cassie(token, &bad, text) == invalid, "Nonfinite priority");
                    Check(cassie(token, &c, nonUtf8) == invalid, "Strict UTF-8");
                    var empty = new CassieAnnouncementQueuedPostV1 { SubtitlesMode = 3, Priority = -1.0f };
                    Check(cassie(token, &empty, null) == 0, "Empty CASSIE translation admits null content");
                    var badRadio = r;
                    badRadio.Enabled = 2;
                    Check(radio(token, &badRadio) == invalid, "Noncanonical enabled");
                    badRadio = r;
                    badRadio.Actor.Reserved = 1;
                    Check(radio(token, &badRadio) == invalid, "Dirty actor reserved");
                    badRadio = r;
                    badRadio.ReservedTail = 1;
                    Check(radio(token, &badRadio) == invalid, "Dirty tail reserved");
                }
                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Retire CASSIE/radio owner");
                attached = 0;
                const int retired = (int)NotificationStatus.HostError;
                Check(cassie(token, &c, text) == retired && radio(token, &r) == retired,
                    "Valid rows rejected only because owner was retired");
                sentinel.Fill(0x37);
                Check(get(token, storage + 1, 632) == (int)GameOwnerStatus.UnknownOwner, "No retired offer");
                for (int i = 0; i < sentinel.Length; i++) Check(sentinel[i] == 0x37, "Retired Get wrote output");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(gate, saved);
            Environment.SetEnvironmentVariable(preceding, savedPreceding);
        }
        Console.WriteLine("PASS: CASSIE/radio 616/623/624/631/632 prefix, borrowed UTF-8, passive identity and retirement");
    }
}
