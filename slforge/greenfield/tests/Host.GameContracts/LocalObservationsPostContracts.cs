using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyLocalObservationsPostOffer()
    {
        const string gate = "SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST";
        const string preceding = "SLFORGE_PRIVATE_THROWN_GRENADE_POST";
        string? saved = Environment.GetEnvironmentVariable(gate);
        string? savedPreceding = Environment.GetEnvironmentVariable(preceding);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[76];
        var sentinel = new Span<byte>(storage, 608);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, LandlineUsedPostV1*, int> phone = &GameIngress.LandlineUsed;
        delegate* unmanaged[Cdecl]<nint, SpectatingTargetChangedPostV1*, int> spectate = &GameIngress.SpectatingTargetChanged;
        nint attached = 0;
        try
        {
            foreach (var (enabled, priorEnabled, token) in new (bool, bool, nint)[]
                { (true, true, 8991), (true, false, 8992), (false, true, 8993) })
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
                Check(get(token, &baseline, 560) == 0 && baseline.Major == Events.ContractMajor &&
                    (priorEnabled ? baseline.Bytes == 560 : baseline.Bytes < 560), "Prior offer length");
                Check(baseline.LandlineUsed == null && baseline.SpectatingTargetChanged == null, "Prior tail leak");
                foreach (uint capacity in new uint[] { 560, 568, 575, 576, 584 })
                {
                    bool full = enabled && capacity >= 576;
                    uint used = full ? 576U : baseline.Bytes;
                    Events offer = default;
                    // The declared capacity can exceed sizeof(Events); allocate that capacity below instead.
                    if (capacity <= 576)
                    {
                        Check(get(token, &offer, capacity) == 0 && offer.Bytes == used &&
                            offer.Major == Events.ContractMajor && (offer.LandlineUsed != null) == full &&
                            (offer.SpectatingTargetChanged != null) == full &&
                            (offer.ThrowableThrown != null) == priorEnabled && (offer.GrenadeExploded != null) == priorEnabled,
                            "Partial or cross-enabled local observation offer: " + capacity);
                        // Within one process, unchanged pointer bytes must match too. Only the width header may differ.
                        Check(new ReadOnlySpan<byte>((byte*)&baseline + 4, (int)baseline.Bytes - 4).SequenceEqual(
                            new ReadOnlySpan<byte>((byte*)&offer + 4, (int)baseline.Bytes - 4)),
                            "Older advertised prefix changed");
                    }
                    sentinel.Fill(0xB9);
                    Check(get(token, storage + 1, capacity) == 0 && *(uint*)(storage + 1) == used, "Redzone width");
                    for (int i = 0; i < 8; i++) Check(sentinel[i] == 0xB9, "Write before output");
                    for (int i = 8 + (int)used; i < sentinel.Length; i++)
                        Check(sentinel[i] == 0xB9, "Write beyond advertised prefix");
                }

                var landline = new LandlineUsedPostV1
                { Actor = new PlayerIdentityV1 { PlayerId = -7 }, PhoneNetId = 44, State = 5 };
                var selection = new SpectatingTargetChangedPostV1
                { Observer = new PlayerIdentityV1 { PlayerId = -8 }, PreviousTargetNetId = 70,
                  PreviousTargetConnectionId = -1, NewTargetNetId = 71, NewTargetPlayerId = -3 };
                int expected = (int)(enabled ? NotificationStatus.Ok : NotificationStatus.HostError);
                Check(phone(token, &landline) == expected && spectate(token, &selection) == expected,
                    "Valid sparse observation cold gate");
                if (enabled)
                {
                    const int invalid = (int)NotificationStatus.InvalidInput;
                    Check(phone(token, null) == invalid && spectate(token, null) == invalid, "Null row");
                    var badPhone = landline;
                    badPhone.State = 256;
                    Check(phone(token, &badPhone) == invalid, "Phone state truncation");
                    badPhone = landline;
                    badPhone.Actor.Reserved = 1;
                    Check(phone(token, &badPhone) == invalid, "Dirty phone actor padding");
                    var bad = selection;
                    bad.Observer.ConnectionId = -1;
                    Check(spectate(token, &bad) == invalid, "Missing observer");
                    bad = selection;
                    bad.Observer.Reserved = 1;
                    Check(spectate(token, &bad) == invalid, "Dirty observer padding");
                    bad = selection;
                    bad.NewTargetConnectionId = -2;
                    Check(spectate(token, &bad) == invalid, "Unknown absence sentinel");
                    bad = selection;
                    bad.PreviousTargetIncarnation = 9;
                    Check(spectate(token, &bad) == invalid, "Dirty previous absence sentinel");
                    bad = selection;
                    bad.NewTargetConnectionId = -1;
                    Check(spectate(token, &bad) == invalid, "Dirty new absence sentinel");
                }
                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner, "Local observation owner retirement");
                attached = 0;
                Check(phone(token, &landline) == (int)NotificationStatus.HostError &&
                    spectate(token, &selection) == (int)NotificationStatus.HostError, "Valid retired pointers accepted");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            Environment.SetEnvironmentVariable(gate, saved);
            Environment.SetEnvironmentVariable(preceding, savedPreceding);
        }
        Console.WriteLine("PASS: local observations #42/#54 exact 560/568/575/576, canary and valid retired callbacks");
    }
}
