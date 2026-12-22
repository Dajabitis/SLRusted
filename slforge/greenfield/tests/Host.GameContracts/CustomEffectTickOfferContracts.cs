using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // One coordinatable entry; source-only until the full candidate's test owner runs it.
    private static void VerifyCustomEffectTickOffer()
    {
        VerifyCustomEffectTickPayload();
        const string gate = "SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK";
        const string priorGate = "SLFORGE_PRIVATE_FACILITY_PROPS_POST";
        string? saved = Environment.GetEnvironmentVariable(gate);
        string? savedPrior = Environment.GetEnvironmentVariable(priorGate);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[88];
        var bytes = new Span<byte>(storage, 704);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, CustomEffectPostV1*, byte*, int> tick = &GameIngress.CustomEffectTicked;
        nint attached = 0;
        try
        {
            foreach (var (enabled, priorEnabled, token) in new (bool, bool, nint)[]
                { (true, true, 9227), (true, false, 9228), (false, true, 9229), (false, false, 9230) })
            {
                Environment.SetEnvironmentVariable(gate, enabled ? "1" : null);
                Environment.SetEnvironmentVariable(priorGate, priorEnabled ? "1" : null);
                var host = GameHost.WithNativeReads(token + 20, services, 8,
                    static (_, _, _) => { }, static (_, _, _) => { });
                var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
                attached = token;
                owner.CompleteStart();
                BindCosts(token);

                Events previous = default;
                Check(get(token, &previous, 664) == 0 && previous.Major == Events.ContractMajor &&
                    (priorEnabled ? previous.Bytes == 664 : previous.Bytes <= 648), "Existing 664 or smaller offer");
                foreach (uint cap in new uint[] { 664, 665, 671, 672, 688 })
                {
                    bool full = enabled && cap >= 672;
                    uint used = full ? 672u : previous.Bytes;
                    bytes.Fill(0xB8);
                    Check(get(token, storage + 1, cap) == 0 && *(uint*)(storage + 1) == used &&
                        ((uint*)(storage + 1))[1] == Events.ContractMajor, "Exact #77 offer width");
                    Check(new ReadOnlySpan<byte>((byte*)&previous + 4, (int)previous.Bytes - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)previous.Bytes - 4)), "Earlier prefix changed");
                    Events* advertised = (Events*)(storage + 1);
                    if (full)
                    {
                        Check((nint)advertised->CustomEffectTicked == (nint)tick, "Exact compiled Cdecl #77 slot");
                        Check((advertised->AdminToyInteracted != null) == priorEnabled &&
                            (advertised->AudioLogPlaybackStarted != null) == priorEnabled,
                            "Independent earlier 664 capability, or both slots absent");
                    }
                    for (int i = 0; i < 8; i++) Check(bytes[i] == 0xB8, "Write ahead of the buffer");
                    for (int i = 8 + (int)used; i < bytes.Length; i++)
                        Check(bytes[i] == 0xB8, "Write beyond declared #77 prefix");
                }

                const int invalid = (int)NotificationStatus.InvalidInput;
                const int unavailable = (int)NotificationStatus.HostError;
                var row = new CustomEffectPostV1 { PlayerId = -7, TypeBytes = 1, InstanceGeneration = 3 };
                byte valid = (byte)'x';
                Check(tick(token, &row, &valid) == (enabled ? 0 : unavailable), "Cold gate with real valid data");
                if (enabled)
                {
                    byte badUtf8 = 0xFF;
                    Check(tick(token, &row, &badUtf8) == invalid, "Validate idle bytes without admitting a bad value");
                    Check(tick(token, &row, null) == invalid, "Positive extent requires bytes");
                    var bad = row;
                    bad.InstanceGeneration = 0;
                    Check(tick(token, &bad, &valid) == invalid, "Zero instance generation");
                    bad = row;
                    bad.TypeBytes = CustomEffectTickPayload.MaxTypeBytes + 1;
                    Check(tick(token, &bad, &valid) == invalid, "Reject oversized type before reading any bytes");
                }

                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Retire tick owner");
                attached = 0;
                Check(tick(token, &row, &valid) == unavailable, "Valid retired tick pointer rejected");
                bytes.Fill(0x46);
                Check(get(token, storage + 1, 672) == (int)GameOwnerStatus.UnknownOwner,
                    "Retired owner offers no new slot");
                for (int i = 0; i < bytes.Length; i++) Check(bytes[i] == 0x46, "Retired endpoint wrote bytes");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(gate, saved);
            Environment.SetEnvironmentVariable(priorGate, savedPrior);
        }
        Console.WriteLine("PASS: cold custom effect tick offer 664/671/672, no cross-enable, UTF-8/retirement");
    }
}
