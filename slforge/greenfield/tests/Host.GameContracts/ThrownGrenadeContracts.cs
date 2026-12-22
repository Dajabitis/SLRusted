using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Features.Items;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyThrownGrenadePostOffer()
    {
        const string gate = "SLFORGE_PRIVATE_THROWN_GRENADE_POST";
        const string firearm = "SLFORGE_PRIVATE_FIREARM_FIRE_POST";
        const string voice = "SLFORGE_PRIVATE_VOICE_OBSERVATIONS";
        const string round = "SLFORGE_PRIVATE_ROUND_OBSERVATIONS";
        string[] names = [gate, firearm, voice, round];
        string?[] saved = Array.ConvertAll(names, static name => Environment.GetEnvironmentVariable(name));
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        ulong* storage = stackalloc ulong[71];
        var bytes = new Span<byte>(storage, 568);
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, ThrowableThrownPostV1*, int> thrown = &GameIngress.ThrowableThrown;
        delegate* unmanaged[Cdecl]<nint, GrenadeExplodedPostV1*, int> exploded = &GameIngress.GrenadeExploded;
        nint attached = 0;
        try
        {
            Environment.SetEnvironmentVariable(voice, null);
            Environment.SetEnvironmentVariable(round, null);
            foreach (var (thrownOn, firearmOn, token) in new (bool, bool, nint)[]
                { (true, true, 8981), (true, false, 8982), (false, true, 8983) })
            {
                Environment.SetEnvironmentVariable(gate, thrownOn ? "1" : null);
                Environment.SetEnvironmentVariable(firearm, firearmOn ? "1" : null);
                var host = GameHost.WithNativeReads(token + 10, services, 8,
                    static (_, _, _) => { }, static (_, _, _) => { });
                var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
                attached = token;
                owner.CompleteStart();
                BindCosts(token);

                Events shortExact = default;
                Check(get(token, &shortExact, 544) == 0, "Previous profile fetch failed");
                foreach (uint capacity in new uint[] { 544, 552, 559, 560 })
                {
                    bool full = thrownOn && capacity == 560;
                    uint used = full ? 560U : firearmOn ? 544U : 56U;
                    Events offer = default;
                    Check(get(token, &offer, capacity) == 0 && offer.Bytes == used &&
                        (offer.ThrowableThrown != null) == full && (offer.GrenadeExploded != null) == full &&
                        (offer.ShotFired != null) == firearmOn && (offer.DryFired != null) == firearmOn &&
                        offer.VoiceChannelChanged == null && offer.RoundRestartRequested == null,
                        "Partial or cross-enabled thrown/grenade offer at capacity " + capacity);
                    if (!full)
                    {
                        Check(new ReadOnlySpan<byte>(&shortExact, (int)used).SequenceEqual(
                            new ReadOnlySpan<byte>(&offer, (int)used)), "Older negotiated prefix changed");
                    }

                    bytes.Fill(0xA7);
                    Check(get(token, storage, capacity) == 0 && *(uint*)storage == used,
                        "Canary provider length disagrees");
                    for (int i = (int)used; i < bytes.Length; i++)
                        Check(bytes[i] == 0xA7, "Provider wrote beyond the advertised length");
                }

                var shot = new ThrowableThrownPostV1
                {
                    Serial = ushort.MaxValue, ItemType = (int)ItemTypeId.GrenadeHe,
                    ProjectileNetId = 77, Full = 1,
                };
                var boom = new GrenadeExplodedPostV1
                {
                    Attacker = new PlayerIdentityV1 { ConnectionId = -1 }, PositionY = -0.0f,
                };
                if (thrownOn)
                {
                    VerifyThrownGrenadeRows(token, thrown, exploded, shot, boom);
                }
                else
                {
                    Check(thrown(token, &shot) == (int)NotificationStatus.HostError &&
                        exploded(token, &boom) == (int)NotificationStatus.HostError,
                        "Flag-off owner accepted direct route pointers");
                }
                Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                    ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                    "Thrown/grenade owner did not retire");
                attached = 0;
                Check(thrown(token, &shot) == (int)NotificationStatus.HostError &&
                    exploded(token, &boom) == (int)NotificationStatus.HostError,
                    "Retired owner accepted valid old route pointers");
            }
        }
        finally
        {
            if (attached != 0) ManagedEventOwner.StopHost(attached);
            for (int i = 0; i < names.Length; i++)
                Environment.SetEnvironmentVariable(names[i], saved[i]);
        }
        Console.WriteLine("PASS: thrown/grenade 544/552/559/560, independent firearm flag, canary, malformed and retired callbacks");
    }

    private static void VerifyThrownGrenadeRows(nint token,
        delegate* unmanaged[Cdecl]<nint, ThrowableThrownPostV1*, int> thrown,
        delegate* unmanaged[Cdecl]<nint, GrenadeExplodedPostV1*, int> exploded,
        ThrowableThrownPostV1 shot, GrenadeExplodedPostV1 boom)
    {
        const int ok = (int)NotificationStatus.Ok;
        const int invalid = (int)NotificationStatus.InvalidInput;
        Check(thrown(token, null) == invalid && exploded(token, null) == invalid, "Null row accepted");
        Check(thrown(token, &shot) == ok && exploded(token, &boom) == ok,
            "Named-permitted raw actor or exact absent attacker refused");

        var badThrow = shot;
        badThrow.Serial++;
        Check(thrown(token, &badThrow) == invalid, "Invalid throw serial");
        badThrow = shot;
        badThrow.ItemType = int.MinValue;
        Check(thrown(token, &badThrow) == invalid, "Undefined throw item type");
        badThrow = shot;
        badThrow.Full = 2;
        Check(thrown(token, &badThrow) == invalid, "Invalid throw strength");
        badThrow = shot;
        badThrow.Cooked = -1;
        Check(thrown(token, &badThrow) == invalid, "Invalid cooked flag");
        badThrow = shot;
        badThrow.Actor.ConnectionId = -1;
        Check(thrown(token, &badThrow) == invalid, "Missing throw actor");
        badThrow = shot;
        badThrow.Actor.Reserved = 1;
        Check(thrown(token, &badThrow) == invalid, "Dirty throw identity padding");
        badThrow = shot;
        badThrow.ReservedTail = 1;
        Check(thrown(token, &badThrow) == invalid, "Dirty throw payload padding");

        var badBoom = boom;
        badBoom.Attacker.ConnectionId = -2;
        Check(exploded(token, &badBoom) == invalid, "Invalid explosion attacker sentinel");
        badBoom = boom;
        badBoom.Attacker.NetId = 1;
        Check(exploded(token, &badBoom) == invalid, "Absent attacker must not retain net id");
        badBoom = boom;
        badBoom.Attacker.PlayerId = -7;
        Check(exploded(token, &badBoom) == invalid, "Absent attacker must not retain player id");
        badBoom = boom;
        badBoom.Attacker.Incarnation = 1;
        Check(exploded(token, &badBoom) == invalid, "Absent attacker must not retain incarnation");
        badBoom = boom;
        badBoom.Attacker.Reserved = 1;
        Check(exploded(token, &badBoom) == invalid, "Dirty attacker identity padding");
        badBoom = boom;
        badBoom.ReservedTail = 1;
        Check(exploded(token, &badBoom) == invalid, "Dirty explosion payload padding");
        badBoom = boom;
        badBoom.PositionX = float.NaN;
        Check(exploded(token, &badBoom) == invalid, "Nonfinite X accepted");
        badBoom = boom;
        badBoom.PositionY = float.PositiveInfinity;
        Check(exploded(token, &badBoom) == invalid, "Nonfinite Y accepted");
        badBoom = boom;
        badBoom.PositionZ = float.NegativeInfinity;
        Check(exploded(token, &badBoom) == invalid, "Nonfinite Z accepted");
        boom.Attacker = new PlayerIdentityV1 { ConnectionId = 0, PlayerId = -7 };
        Check(exploded(token, &boom) == ok, "Named-permitted present attacker with raw zeros refused");
    }
}
