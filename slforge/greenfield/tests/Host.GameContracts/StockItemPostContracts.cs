using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Coordinator registers this single cold entry point; no stock/runtime evidence.
    private static void VerifyStockItemPostOffer()
    {
        VerifyItemPostPayloads();
        const string gate = "SLFORGE_PRIVATE_STOCK_ITEM_POST";
        const string preceding = "SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE";
        string? saved = Environment.GetEnvironmentVariable(gate);
        string? savedPreceding = Environment.GetEnvironmentVariable(preceding);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[82];
        var sentinel = new Span<byte>(storage, 656);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, JailbirdAttackedPostV1*, int> attack = &GameIngress.JailbirdAttacked;
        delegate* unmanaged[Cdecl]<nint, JailbirdExplodedPostV1*, int> bird = &GameIngress.JailbirdExploded;
        delegate* unmanaged[Cdecl]<nint, MicroHidExplodedPostV1*, int> hid = &GameIngress.MicroHidExploded;
        delegate* unmanaged[Cdecl]<nint, MicroHidWindDownPostV1*, int> wind = &GameIngress.MicroHidWindDown;
        nint attached = 0;
        try
        {
            foreach (var (enabled, priorEnabled, token) in new (bool, bool, nint)[]
                { (true, true, 9001), (true, false, 9002), (false, true, 9003), (false, false, 9004) })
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
                Check(get(token, &baseline, 584) == 0 && baseline.Major == Events.ContractMajor &&
                    (priorEnabled ? baseline.Bytes == 584 && baseline.BeforeRoleChange != null
                                  : baseline.Bytes <= 576 && baseline.BeforeRoleChange == null), "Prior role prefix");
                foreach (uint capacity in new uint[] { 584, 591, 592, 600, 608, 615, 616, 632 })
                {
                    bool full = enabled && capacity >= 616;
                    uint used = full ? 616U : baseline.Bytes;
                    sentinel.Fill(0xB9);
                    Check(get(token, storage + 1, capacity) == 0 && *(uint*)(storage + 1) == used &&
                        ((uint*)(storage + 1))[1] == Events.ContractMajor, "Stock item prefix width");
                    Check(new ReadOnlySpan<byte>((byte*)&baseline + 4, (int)baseline.Bytes - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)baseline.Bytes - 4)),
                        "Stock item changed older advertised pointer bytes");
                    var offer = (Events*)(storage + 1);
                    if (full)
                    {
                        // Nonzero is not proof of a callable entry, especially for
                        // four slots with different pointee extents. Pin trusted
                        // Cdecl entry addresses before calling an advertised slot.
                        Check((nint)offer->JailbirdAttacked == (nint)attack &&
                            (nint)offer->JailbirdExploded == (nint)bird &&
                            (nint)offer->MicroHidExploded == (nint)hid &&
                            (nint)offer->MicroHidWindDown == (nint)wind,
                            "All four stock item slots must match the exact expected Cdecl entries");
                        Check((offer->BeforeRoleChange != null) == priorEnabled, "Stock item cross-enabled role decision");
                    }
                    for (int i = 0; i < 8; i++) Check(sentinel[i] == 0xB9, "Write before output");
                    for (int i = 8 + (int)used; i < sentinel.Length; i++)
                        Check(sentinel[i] == 0xB9, "Write beyond stock item prefix");
                }

                var sparse = new PlayerIdentityV1 { PlayerId = -7 };
                var a = new JailbirdAttackedPostV1 { Actor = sparse, Serial = ushort.MaxValue, Charged = 1, Damage = -0.0F };
                var b = new JailbirdExplodedPostV1 { Actor = sparse };
                var h = new MicroHidExplodedPostV1 { Actor = sparse, Serial = ushort.MaxValue };
                var w = new MicroHidWindDownPostV1 { Actor = sparse, Readiness = 1 };
                var expected = (int)(enabled ? NotificationStatus.Ok : NotificationStatus.HostError);
                Check(attack(token, &a) == expected && bird(token, &b) == expected &&
                    hid(token, &h) == expected && wind(token, &w) == expected, "Valid sparse stock items and gate");
                if (enabled)
                {
                    var negotiated = (Events*)(storage + 1);
                    Check(negotiated->JailbirdAttacked(token, &a) == 0 && negotiated->JailbirdExploded(token, &b) == 0 &&
                        negotiated->MicroHidExploded(token, &h) == 0 && negotiated->MicroHidWindDown(token, &w) == 0,
                        "Invoke the actual four delegates returned by GetGameEvents");
                    const int invalid = (int)NotificationStatus.InvalidInput;
                    Check(attack(token, null) == invalid && bird(token, null) == invalid &&
                        hid(token, null) == invalid && wind(token, null) == invalid, "Null stock item row");
                    var badA = a;
                    badA.HitPlayer = 2;
                    Check(attack(token, &badA) == invalid, "Invalid binary hit flag");
                    badA = a;
                    badA.Actor.Reserved = 1;
                    Check(attack(token, &badA) == invalid, "Dirty item actor reserved");
                    badA = a;
                    badA.Damage = float.NaN;
                    Check(attack(token, &badA) == invalid, "Nonfinite hit damage");
                    var badB = b;
                    badB.ReservedTail = 1;
                    Check(bird(token, &badB) == invalid, "Dirty Jailbird reserved tail");
                    var badH = h;
                    badH.ReservedTail = 1;
                    Check(hid(token, &badH) == invalid, "Dirty Micro-HID reserved tail");
                    badH = h;
                    badH.Serial = ushort.MaxValue + 1U;
                    Check(hid(token, &badH) == invalid, "Invalid serial before narrowing");
                    var badW = w;
                    badW.Readiness = BitConverter.Int32BitsToSingle(0x3f800001);
                    Check(wind(token, &badW) == invalid, "Readiness over one");
                }

                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Stock item owner retirement");
                attached = 0;
                const int retired = (int)NotificationStatus.HostError;
                Check(attack(token, &a) == retired && bird(token, &b) == retired &&
                    hid(token, &h) == retired && wind(token, &w) == retired, "Valid retired stock item callbacks");
                sentinel.Fill(0x37);
                Check(get(token, storage + 1, 616) == (int)GameOwnerStatus.UnknownOwner, "Retired owner still offers stock items");
                for (int i = 0; i < sentinel.Length; i++) Check(sentinel[i] == 0x37, "Retired Get wrote output");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(gate, saved);
            Environment.SetEnvironmentVariable(preceding, savedPreceding);
        }
        Console.WriteLine("PASS: stock item post offer 584/592/600/608/615/616, prefix, malformed and retired callbacks");
    }
}
