using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // One coordinatable contract entry; these are cold tests, not game evidence.
    private static void VerifyScpOutcomeOffers()
    {
        VerifyScp049ResurrectionPostPayload();
        VerifyScp914ItemOutcomePayloads();
        const string doctorGate = "SLFORGE_PRIVATE_SCP049_RESURRECTION_POST";
        const string outcomeGate = "SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME";
        const string priorGate = "SLFORGE_PRIVATE_CASSIE_RADIO_POST";
        string? savedDoctor = Environment.GetEnvironmentVariable(doctorGate);
        string? savedOutcome = Environment.GetEnvironmentVariable(outcomeGate);
        string? savedPrior = Environment.GetEnvironmentVariable(priorGate);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[86];
        var bytes = new Span<byte>(storage, 688);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, Scp049ResurrectionPostV1*, int> doctor = &GameIngress.Scp049ResurrectionCompleted;
        delegate* unmanaged[Cdecl]<nint, Scp914ItemOutcomePostV1*, Scp914ItemOutcomeRowV1*, int> outcome = &GameIngress.Scp914ItemOutcome;
        var source = new Scp049ResurrectionPostV1
        {
            Doctor = new PlayerIdentityV1 { NetId = 99, Incarnation = 91 },
            Revived = new PlayerIdentityV1 { ConnectionId = 1, NetId = 101, PlayerId = -7, Incarnation = 9 }
        };
        var body = new Scp914ItemOutcomePostV1 { RowSize = (uint)sizeof(Scp914ItemOutcomeRowV1), SourceItemType = -1 };
        var row = new Scp914ItemOutcomeRowV1 { Kind = 3 }; // fully backed but not consulted on idle
        nint attached = 0;
        try
        {
            foreach (var (onDoctor, onOutcome, onPrior, token) in new (bool, bool, bool, nint)[]
                { (true, true, true, 9061), (true, false, false, 9062), (false, true, false, 9063),
                  (false, false, true, 9064) })
            {
                Environment.SetEnvironmentVariable(doctorGate, onDoctor ? "1" : null);
                Environment.SetEnvironmentVariable(outcomeGate, onOutcome ? "1" : null);
                Environment.SetEnvironmentVariable(priorGate, onPrior ? "1" : null);
                var host = GameHost.WithNativeReads(token + 20, services, 8,
                    static (_, _, _) => { }, static (_, _, _) => { });
                var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
                attached = token;
                owner.CompleteStart();
                BindCosts(token);

                Events prior = default;
                Check(get(token, &prior, 632) == 0 && prior.Major == Events.ContractMajor &&
                    (onPrior ? prior.Bytes == 632 : prior.Bytes <= 616), "Frozen 632 prefix");
                foreach (uint cap in new uint[] { 632, 639, 640, 647, 648, 664 })
                {
                    bool doctorExpected = onDoctor && cap >= 640;
                    bool itemExpected = onOutcome && cap >= 648;
                    uint used = itemExpected ? 648u : doctorExpected ? 640u : prior.Bytes;
                    bytes.Fill(0xB7);
                    Check(get(token, storage + 1, cap) == 0 && *(uint*)(storage + 1) == used &&
                        ((uint*)(storage + 1))[1] == Events.ContractMajor, "Exact independent SCP prefix");
                    Check(new ReadOnlySpan<byte>((byte*)&prior + 4, (int)prior.Bytes - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)prior.Bytes - 4)), "Earlier prefix changed");
                    Events* advertised = (Events*)(storage + 1);
                    if (used >= 640)
                        Check((nint)advertised->Scp049ResurrectionCompleted == (doctorExpected ? (nint)doctor : 0),
                            "SCP-049 slot or hole must be exact");
                    if (used == 648)
                        Check((nint)advertised->Scp914ItemOutcome == (nint)outcome,
                            "SCP-914 slot must be exact, not merely nonzero");
                    for (int i = 0; i < 8; i++) Check(bytes[i] == 0xB7, "Write ahead of the buffer");
                    for (int i = 8 + (int)used; i < bytes.Length; i++)
                        Check(bytes[i] == 0xB7, "Write beyond the declared prefix");
                }

                const int invalid = (int)NotificationStatus.InvalidInput;
                const int unavailable = (int)NotificationStatus.HostError;
                Check(doctor(token, &source) == (onDoctor ? 0 : unavailable), "Valid doctor/target and cold fallback");
                Check(outcome(token, &body, null) == (onOutcome ? 0 : unavailable), "Valid consumed item and cold fallback");
                if (onDoctor)
                {
                    var bad = source;
                    bad.Revived.NetId = 0;
                    Check(doctor(token, &bad) == invalid, "Absent revival identity");
                    bad = source;
                    bad.Doctor.Reserved = 1;
                    Check(doctor(token, &bad) == invalid, "Dirty doctor identity");
                }
                if (onOutcome)
                {
                    var bad = body;
                    bad.RowSize++;
                    Check(outcome(token, &bad, null) == invalid, "Unexpected row stride");
                    Check(outcome(token, &body, &row) == invalid, "Zero count requires null rows");
                    bad = body;
                    bad.Count = 1;
                    Check(outcome(token, &bad, null) == invalid, "Positive count requires valid row storage");
                    Check(outcome(token, &bad, &row) == 0, "Idle ingress intentionally validates only the header, not rows");
                    bad = body;
                    bad.Setting = 5;
                    Check(outcome(token, &bad, null) == invalid, "Invalid setting");
                    bad = body;
                    bad.Reserved2 = 1;
                    Check(outcome(token, &bad, null) == invalid, "Reserved header field");
                }

                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Retire SCP offer owner");
                attached = 0;
                Check(doctor(token, &source) == unavailable && outcome(token, &body, null) == unavailable,
                    "Retired owner must reject otherwise valid payloads");
                bytes.Fill(0x47);
                Check(get(token, storage + 1, 648) == (int)GameOwnerStatus.UnknownOwner,
                    "Retired owner no longer offers the table");
                for (int i = 0; i < bytes.Length; i++) Check(bytes[i] == 0x47, "Retired offer modified backing storage");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(doctorGate, savedDoctor);
            Environment.SetEnvironmentVariable(outcomeGate, savedOutcome);
            Environment.SetEnvironmentVariable(priorGate, savedPrior);
        }
        Console.WriteLine("PASS: cold SCP outcomes old-prefix/hole/stride/retirement 632/640/648");
    }
}
