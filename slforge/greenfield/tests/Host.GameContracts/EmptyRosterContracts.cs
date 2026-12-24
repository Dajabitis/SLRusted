using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    internal static void Run(string scope)
    {
        VerifyLifecycleGates();
        VerifyArrivalRetiredOffer();
        VerifyPlayerLeavingOffer();
        VerifySessionObservationsOffer();
        VerifyPlayerTransitionsOffer();
        VerifyPlayerTransitionsGateIndependence();
        VerifyRoundObservationsOffer();
        VerifyVoiceObservationsOffer();
        VerifyFirearmFirePostOffer();
        VerifyThrownGrenadePostOffer();
        VerifyLocalObservationPayloads();
        VerifyLocalObservationsPostOffer();
        VerifyStockItemPostOffer();
        VerifyFacilityPropsPostOffer();
        VerifyCassieRadioPostOffer();
        // Requalify the 648 profile without the newly appended 664 group.
        // This contract deliberately sends a 664-byte caller buffer.
        const string facilityPropsGate = "SLFORGE_PRIVATE_FACILITY_PROPS_POST";
        string? savedFacilityProps = Environment.GetEnvironmentVariable(facilityPropsGate);
        try
        {
            Environment.SetEnvironmentVariable(facilityPropsGate, null);
            VerifyScpOutcomeOffers();
        }
        finally { Environment.SetEnvironmentVariable(facilityPropsGate, savedFacilityProps); }
        VerifyScp914RetiredOffer();
        VerifyItemLifecycleRetiredOffer();
        VerifyPocketRetiredOffer();
        VerifyInventoryStateOffer();
        VerifyWarheadOffer();
        VerifyIntercomOffer();
        VerifyHandcuffOffer();
        VerifyConnectionStatePostOffer();
        VerifyStockEffectStateOffer();
        VerifyItemCompletedOffer();
        VerifyCustomEffectPostOffer();
        VerifyCustomEffectTickOffer();
        VerifyDamageTailOffers();
        VerifyBeforeCustomEffectOffer();
        VerifyRefusedPackages(scope);
        Console.WriteLine("PASS: confirmed empty installed owner only; late load refused, mutable/active owners still dispatch, refused inventory preserved");
    }

    internal static void RunUtf8IngressStatus()
    {
        Events layout = default;
        Check(sizeof(Events) == 688 && sizeof(Services) == 64 && sizeof(Commands) == 24,
            "Unexpected full wire table sizes after the D-017 additive tail");
        Check((byte*)&layout.CustomEffectTicked - (byte*)&layout == 664 &&
            (byte*)&layout.BeforeDamageWithId - (byte*)&layout == 672 &&
            (byte*)&layout.AfterDamage - (byte*)&layout == 680 && sizeof(AfterDamagePostV1) == 96,
            "Old 672-byte event prefix or appended D-017 callback offsets changed");
        Check(sizeof(ItemUseCompletedV1) == 56 && sizeof(StockEffectStateV1) == 40 &&
            (byte*)&layout.ItemUseCompleted - (byte*)&layout == 288 &&
            (byte*)&layout.EffectStateChanged - (byte*)&layout == 408,
            "UTF-8 notification layout or slot offset changed");
        VerifyStockEffectStateOffer();
        VerifyItemCompletedOffer();
        VerifyDamageTailOffers();
        Console.WriteLine("PASS: strict UTF-8 notification statuses, owner admission and wire layout");
    }

    // D-017 extends the full table without changing the existing caller prefix.
    private static void VerifyDamageTailOffers()
    {
        const uint oldCapacity = 672;
        const uint fullCapacity = 688;
        const GameRouteOptions routes = GameRouteOptions.CustomEffectTick |
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage;
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, BeforeDamageInput*, BeforeDamageProposal*, int> legacyBefore = &GameIngress.BeforeDamage;
        delegate* unmanaged[Cdecl]<nint, BeforeDamageInputV2*, BeforeDamageProposal*, int> beforeWithId = &GameIngress.BeforeDamageWithId;
        delegate* unmanaged[Cdecl]<nint, AfterDamagePostV1*, int> afterDamage = &GameIngress.AfterDamage;
        delegate* unmanaged[Cdecl]<nint, CustomEffectPostV1*, byte*, int> tick = &GameIngress.CustomEffectTicked;
        ulong* storage = stackalloc ulong[88];
        var bytes = new Span<byte>(storage, 704);
        Events offProfile = default;
        foreach (var (active, token) in new (bool, nint)[] { (false, 9231), (true, 9232) })
        {
            GameHost host = GameHost.ForTests(routes, activateNextGen: active);
            Check((host.NextGenBeforeDamage is not null) == active && (host.NextGenAfterDamage is not null) == active,
                "NextGen activation did not match the test profile");
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            try
            {
                Check(owner.CompleteStart() == 0, "Empty damage-tail owner did not complete startup");
                BindCosts(token);
                Events full = default;
                uint expectedFull = active ? fullCapacity : oldCapacity;
                Check(get(token, &full, fullCapacity) == 0 && full.Bytes == expectedFull && full.Major == Events.ContractMajor,
                    "Unexpected full-capacity event offer");
                Check((nint)full.BeforeDamage == (nint)legacyBefore && (nint)full.CustomEffectTicked == (nint)tick,
                    "Old pre-damage or final #77 callback changed");
                Check((nint)full.BeforeDamageWithId == (active ? (nint)beforeWithId : 0) &&
                    (nint)full.AfterDamage == (active ? (nint)afterDamage : 0), "D-017 tail not gated by activation");
                if (active)
                    Check(new ReadOnlySpan<byte>((byte*)&offProfile + 4, (int)oldCapacity - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)&full + 4, (int)oldCapacity - 4)),
                        "NextGen activation changed the old event prefix");
                else
                    offProfile = full;

                foreach (uint capacity in new uint[] { oldCapacity, 680, 687, fullCapacity })
                {
                    uint used = active && capacity == fullCapacity ? fullCapacity : oldCapacity;
                    bytes.Fill(0xB8);
                    Check(get(token, storage + 1, capacity) == 0 && *(uint*)(storage + 1) == used,
                        "Old caller must never receive the partial D-017 tail");
                    Check(new ReadOnlySpan<byte>((byte*)&full + 4, (int)used - 4).SequenceEqual(
                        new ReadOnlySpan<byte>((byte*)(storage + 1) + 4, (int)used - 4)),
                        "Capacity changed existing prefix or fully admitted tail bytes");
                    for (int i = 0; i < 8; i++) Check(bytes[i] == 0xB8, "Write ahead of the buffer");
                    for (int i = 8 + (int)used; i < bytes.Length; i++) Check(bytes[i] == 0xB8, "Write beyond the offered prefix");
                }
            }
            finally { Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok, "Damage-tail owner did not retire"); }
        }
        Console.WriteLine("PASS: old event prefix 672 preserved; D-017 tail requires full 688 capacity and activation");
    }

    private static void VerifyLifecycleGates()
    {
        const nint token = 8611;
        Check(Proof(token) == 0, "Unknown owner returned a proof.");
        GameHost mutable = NewHost();
        ManagedEventOwner.Attach(token, mutable);
        Check(Proof(token) == 0, "An ad hoc owner sealed a mutable roster.");
        mutable.Plugins.Load("idle", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
        mutable.Plugins.Unload("idle");
        Check(ManagedEventOwner.Retire(token) == GameOwnerStatus.Ok, "Mutable owner did not retire.");

        const nint fresh = 8612;
        GameHost host = NewHost();
        var owner = ManagedEventOwner.BeginStart(fresh, host, new NativePluginCost());
        Check(Proof(fresh) == 0, "Unfinished startup returned a proof.");
        owner.CompleteStart();
        Check(Proof(fresh) == 0, "Host without bound costs returned a proof.");
        BindCosts(fresh);
        Check(Task.Run(() => Proof(fresh)).GetAwaiter().GetResult() == 0, "Cross-thread proof was accepted.");
        using (var view = host.Plugins.EnterCallbacks())
            Check(Proof(fresh) == 0, "An active roster scope returned a proof.");
        Check(ManagedEventOwner.TryEnter(fresh, out var entered), "Could not enter installed owner.");
        try { Check(Proof(fresh) == 0, "A live event lease returned a proof."); }
        finally { entered!.Exit(); }

        Check(Proof(fresh) == WireProof.SealedEmptyRoster && Proof(fresh) == WireProof.SealedEmptyRoster, "Stable empty proof missing.");
        try
        {
            host.Plugins.Load("late", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
            throw new InvalidDataException("A later load invalidated the proof.");
        }
        catch (InvalidOperationException failure) when (failure.Message.Contains("sealed", StringComparison.Ordinal)) { }
        Check(ManagedEventOwner.StopHost(fresh) == GameOwnerStatus.Ok && Proof(fresh) == 0, "A stale proof survived stop.");

        const nint next = 8613;
        GameHost live = NewHost();
        var active = ManagedEventOwner.BeginStart(next, live, new NativePluginCost());
        live.Plugins.Load("idle", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
        active.CompleteStart();
        BindCosts(next);
        Check(Proof(next) == 0, "An idle plugin could later subscribe, but its route was lost.");
        live.Plugins.Unload("idle");
        Check(Proof(next) == 0, "A previously populated owner was reclassified as empty at startup.");
        Check(ManagedEventOwner.StopHost(next) == GameOwnerStatus.Ok, "New host did not stop.");
    }

    // Scope-only negative: no synthetic positive delivery and no game-loop claim.
    private static void VerifyArrivalRetiredOffer()
    {
        const string flag = "SLFORGE_PRIVATE_PLAYER_ARRIVAL";
        const nint token = 8614;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8615, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            Events offer = default;
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Check(get(token, &offer, (nuint)sizeof(Events)) == 0 && offer.Bytes == 160 &&
                offer.PlayerAdded != null && offer.PlayerJoined != null, "Arrival offer not live");
            PlayerIdentityV1 invalid = default;
            Check(offer.PlayerAdded(token, &invalid) == (int)NotificationStatus.InvalidInput &&
                offer.PlayerJoined(token, &invalid) == (int)NotificationStatus.InvalidInput,
                "Live callback did not reach payload validation");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Arrival owner did not retire");
            attached = false;
            PlayerIdentityV1 valid = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6 };
            Check(offer.PlayerAdded(token, &valid) == (int)NotificationStatus.HostError &&
                offer.PlayerJoined(token, &valid) == (int)NotificationStatus.HostError,
                "A copied arrival pointer accepted a valid row after owner retirement");
            Console.WriteLine("PASS: retired Arrival offer rejects both copied callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    // Actual copied managed ingress pointers, not a synthetic positive game delivery.
    private static void VerifyScp914RetiredOffer()
    {
        const string flag = "SLFORGE_PRIVATE_SCP914_POST";
        const nint token = 8616;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8617, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            Events offer = default;
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Check(get(token, &offer, (nuint)sizeof(Events)) == 0 && offer.Bytes == 184 &&
                offer.Scp914Activated != null && offer.Scp914KnobChanged != null &&
                offer.Scp914CycleCompleted != null, "SCP914 offer not live");
            Scp914Activated key = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6, Setting = 1 };
            Scp914KnobChanged knob = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6, Previous = 0, Current = 1 };
            Scp914CycleCompleted cycle = new() { ConnectionId = -1, Setting = 1, Mode = 1 };
            key.Reserved = knob.Reserved = cycle.Reserved = 1;
            Check(offer.Scp914Activated(token, &key) == (int)NotificationStatus.InvalidInput &&
                offer.Scp914KnobChanged(token, &knob) == (int)NotificationStatus.InvalidInput &&
                offer.Scp914CycleCompleted(token, &cycle) == (int)NotificationStatus.InvalidInput,
                "Live SCP914 callback did not reach payload validation");
            key.Reserved = knob.Reserved = cycle.Reserved = 0;
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "SCP914 owner did not retire");
            attached = false;
            Check(offer.Scp914Activated(token, &key) == (int)NotificationStatus.HostError &&
                offer.Scp914KnobChanged(token, &knob) == (int)NotificationStatus.HostError &&
                offer.Scp914CycleCompleted(token, &cycle) == (int)NotificationStatus.HostError,
                "A copied SCP914 pointer accepted a valid row after owner retirement");
            Console.WriteLine("PASS: retired SCP914 offer rejects all three copied callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyItemLifecycleRetiredOffer()
    {
        const string flag = "SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST";
        const nint token = 8618;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8619, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            Events shortOffer = default, offer = default;
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Check(get(token, &shortOffer, 231) == 0 && shortOffer.Bytes == 56 &&
                shortOffer.ItemUseStarted == null && shortOffer.ReloadCancelled == null,
                "Partial item offer advertised");
            Check(get(token, &offer, (nuint)sizeof(Events)) == 0 && offer.Bytes == 232 &&
                offer.ItemUseStarted != null && offer.ItemUseActivated != null &&
                offer.ItemUseCancelled != null && offer.ReloadStarted != null &&
                offer.ReloadCompleted != null && offer.ReloadCancelled != null,
                "Item lifecycle offer not live");
            ItemUsePostV1 item = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6, Serial = 7, ItemType = 14 };
            ReloadPostV1 reload = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6, Serial = 8, ItemType = 41 };
            item.Reserved = reload.ReservedTail = 1;
            CheckItemLifecycleStatus(offer, token, &item, &reload, NotificationStatus.InvalidInput);
            item.Reserved = reload.ReservedTail = 0;
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Item lifecycle owner did not retire");
            attached = false;
            CheckItemLifecycleStatus(offer, token, &item, &reload, NotificationStatus.HostError);
            Console.WriteLine("PASS: retired item lifecycle offer rejects all six copied callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void CheckItemLifecycleStatus(Events offer, nint token, ItemUsePostV1* item,
        ReloadPostV1* reload, NotificationStatus status)
    {
        Check(offer.ItemUseStarted(token, item) == (int)status &&
            offer.ItemUseActivated(token, item) == (int)status &&
            offer.ItemUseCancelled(token, item) == (int)status &&
            offer.ReloadStarted(token, reload) == (int)status &&
            offer.ReloadCompleted(token, reload) == (int)status &&
            offer.ReloadCancelled(token, reload) == (int)status,
            $"Unexpected item lifecycle callback status, expected {status}");
    }

    private static void VerifyPocketRetiredOffer()
    {
        const string flag = "SLFORGE_PRIVATE_POCKET_POST";
        const nint token = 8620;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8621, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            Events shortOffer = default, offer = default;
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Check(get(token, &shortOffer, 255) == 0 && shortOffer.Bytes == 56 &&
                shortOffer.PocketDimensionCaptured == null && shortOffer.PocketDimensionFailed == null,
                "Partial Pocket offer advertised");
            Check(get(token, &offer, (nuint)sizeof(Events)) == 0 && offer.Bytes == 256 &&
                offer.PocketDimensionCaptured != null && offer.PocketDimensionEscaped != null &&
                offer.PocketDimensionFailed != null && offer.ReloadStarted == null,
                "Full isolated Pocket offer not live");
            PlayerIdentityV1 subject = new() { ConnectionId = 3, NetId = 4, PlayerId = 5, Incarnation = 6 };
            PocketCapturePostV1 capture = new() { Victim = subject, Attacker = new() { ConnectionId = -1, NetId = 1 } };
            PlayerIdentityV1 malformed = subject;
            malformed.Reserved = 1;
            Check(offer.PocketDimensionCaptured(token, &capture) == (int)NotificationStatus.InvalidInput &&
                offer.PocketDimensionEscaped(token, &malformed) == (int)NotificationStatus.InvalidInput &&
                offer.PocketDimensionFailed(token, &malformed) == (int)NotificationStatus.InvalidInput,
                "Malformed absent actor or subject accepted");
            capture.Attacker = new() { ConnectionId = -1 };
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Pocket owner did not retire");
            attached = false;
            Check(offer.PocketDimensionCaptured(token, &capture) == (int)NotificationStatus.HostError &&
                offer.PocketDimensionEscaped(token, &subject) == (int)NotificationStatus.HostError &&
                offer.PocketDimensionFailed(token, &subject) == (int)NotificationStatus.HostError,
                "A copied Pocket pointer accepted a valid row after owner retirement");
            Console.WriteLine("PASS: retired Pocket post offer rejects all three copied callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyConnectionStatePostOffer()
    {
        const string flag = "SLFORGE_PRIVATE_CONNECTION_STATE_POST";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8919;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8920, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 431) == 0 && offer.Bytes == 56 &&
                offer.ConnectionOpened == null && offer.ConnectionClosed == null,
                "Half-present connection post offer became visible");
            Check(get(token, &offer, 432) == 0 && offer.Bytes == 432 &&
                offer.ConnectionOpened != null && offer.ConnectionClosed != null &&
                offer.ConnectionOpening == null && offer.EffectStateChanged == null,
                "Full connection post offer missing or implicitly enabled an independent route");
            var row = new ConnectionStateV1 { ConnectionId = -1 };
            Check(offer.ConnectionOpened(token, &row) == (int)NotificationStatus.InvalidInput &&
                offer.ConnectionClosed(token, &row) == (int)NotificationStatus.InvalidInput,
                "Invalid connection ID was accepted");
            row.ConnectionId = 41;
            row.Reserved = 1;
            Check(offer.ConnectionOpened(token, &row) == (int)NotificationStatus.InvalidInput &&
                offer.ConnectionClosed(token, &row) == (int)NotificationStatus.InvalidInput,
                "Dirty padding was accepted");
            Check(offer.ConnectionOpened(token, null) == (int)NotificationStatus.InvalidInput &&
                offer.ConnectionClosed(token, null) == (int)NotificationStatus.InvalidInput,
                "Missing row was accepted");
            row.Reserved = 0;
            Check(offer.ConnectionOpened(token, &row) == (int)NotificationStatus.Ok &&
                offer.ConnectionClosed(token, &row) == (int)NotificationStatus.Ok,
                "Valid copied row was refused");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Connection post owner did not retire");
            attached = false;
            Check(offer.ConnectionOpened(token, &row) == (int)NotificationStatus.HostError &&
                offer.ConnectionClosed(token, &row) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied callbacks");
            Console.WriteLine("PASS: connection post offer short/full, malformed payload and two retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyStockEffectStateOffer()
    {
        const string flag = "SLFORGE_PRIVATE_STOCK_EFFECT_STATE";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8917;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8918, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 415) == 0 && offer.Bytes == 56 && offer.EffectStateChanged == null,
                "Short stock effect offer became visible");
            Check(get(token, &offer, 416) == 0 && offer.Bytes == 416 && offer.EffectStateChanged != null &&
                offer.PlayerHandcuffed == null && offer.PlayerHandcuffsRemoved == null &&
                offer.CustomEffectApplied == null && offer.CustomEffectRemoved == null,
                "Full stock effect offer missing or implicitly enabled an earlier route");
            var call = offer.EffectStateChanged;
            var row = new StockEffectStateV1 { Actor = new PlayerIdentityV1 { ConnectionId = 1 }, Intensity = 255 };
            Check(call(token, &row, null) == (int)NotificationStatus.Ok,
                "Independent intensity/enabled or empty name was rejected");
            row.Intensity = 0;
            row.Enabled = 1;
            Check(call(token, &row, null) == (int)NotificationStatus.Ok,
                "Enabled was inferred from intensity");
            row.Enabled = -1;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Invalid enabled accepted");
            row.Enabled = 0;
            row.Intensity = 256;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Invalid intensity accepted");
            row.Intensity = 0;
            row.Actor.Reserved = 1;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Dirty identity padding accepted");
            row.Actor.Reserved = 0;
            row.Reserved = 1;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Dirty payload padding accepted");
            row.Reserved = 0;
            row.NameBytes = -1;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Negative name length accepted");
            row.NameBytes = 4097;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Oversized name accepted");
            row.NameBytes = 1;
            Check(call(token, &row, null) == (int)NotificationStatus.InvalidInput, "Missing borrowed bytes accepted");
            byte malformedUtf8 = 0xff;
            Check(call(token, &row, &malformedUtf8) == (int)NotificationStatus.HostError,
                "Malformed UTF-8 no longer returns the Named handler failure status");
            byte validUtf8 = (byte)'A';
            Check(call(token, &row, &validUtf8) == (int)NotificationStatus.Ok,
                "Active owner refused a valid UTF-8 stock effect callback");
            Check(ManagedEventOwner.TryEnter(token, out var outer), "Could not hold the current owner");
            try
            {
                Check(call(token, &row, &validUtf8) == (int)NotificationStatus.Ok,
                    "Same-owner notification was refused during a held admission");
            }
            finally { outer!.Exit(); }
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Stock effect owner did not retire");
            attached = false;
            Check(call(token, &row, &validUtf8) == (int)NotificationStatus.HostError,
                "Retired owner accepted its copied stock effect callback");
            Console.WriteLine("PASS: stock effect short/full offers, invalid fields, UTF-8 and retired callback");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyHandcuffOffer()
    {
        const string flag = "SLFORGE_PRIVATE_HANDCUFF_POST";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8657;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8658, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 407) == 0 && offer.Bytes == 56 &&
                offer.PlayerHandcuffed == null && offer.PlayerHandcuffsRemoved == null,
                "Partial Handcuff offer became visible");
            Check(get(token, &offer, 408) == 0 && offer.Bytes == 408 && offer.PlayerDied == null &&
                offer.PlayerHandcuffed != null && offer.PlayerHandcuffsRemoved != null,
                "Full Handcuff offer missing or implicitly enabled an earlier route");
            var victim = new PlayerIdentityV1 { ConnectionId = 1 };
            var cuff = new HandcuffedPostV1 { Victim = victim,
                Attacker = new PlayerIdentityV1 { ConnectionId = -1, Incarnation = 1 } };
            var release = new HandcuffsRemovedPostV1 { Victim = victim, Cause = -17, ReservedTail = 1 };
            Check(offer.PlayerHandcuffed(token, &cuff) == (int)NotificationStatus.InvalidInput &&
                offer.PlayerHandcuffsRemoved(token, &release) == (int)NotificationStatus.InvalidInput,
                "Handcuff offer accepted malformed actor/padding");
            cuff.Attacker.Incarnation = 0;
            release.ReservedTail = 0;
            Check(offer.PlayerHandcuffed(token, &cuff) == (int)NotificationStatus.Ok &&
                offer.PlayerHandcuffsRemoved(token, &release) == (int)NotificationStatus.Ok,
                "Optional actor sentinel or raw Named cause was rejected");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Handcuff owner did not retire");
            attached = false;
            Check(offer.PlayerHandcuffed(token, &cuff) == (int)NotificationStatus.HostError &&
                offer.PlayerHandcuffsRemoved(token, &release) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied callbacks");
            Console.WriteLine("PASS: Handcuff short/full offers, malformed payload and two retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyIntercomOffer()
    {
        const string flag = "SLFORGE_PRIVATE_INTERCOM_POST";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8655;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8656, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 359) == 0 && offer.Bytes == 56 &&
                offer.IntercomUsageStarted == null && offer.IntercomUsageEnded == null,
                "Partial Intercom offer became visible");
            Check(get(token, &offer, 360) == 0 && offer.Bytes == 360 && offer.WarheadStarted == null &&
                offer.IntercomUsageStarted != null && offer.IntercomUsageEnded != null,
                "Full Intercom offer missing or implicitly enabled an earlier route");
            var invalid = new PlayerIdentityV1 { ConnectionId = -1 };
            Check(offer.IntercomUsageStarted(token, &invalid) == (int)NotificationStatus.InvalidInput,
                "Intercom start accepted an absent actor");
            invalid.ConnectionId = 1;
            invalid.Reserved = 1;
            Check(offer.IntercomUsageStarted(token, &invalid) == (int)NotificationStatus.InvalidInput,
                "Intercom start accepted an unsupported layout");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Intercom owner did not retire");
            attached = false;
            invalid.Reserved = 0;
            Check(offer.IntercomUsageStarted(token, &invalid) == (int)NotificationStatus.HostError &&
                offer.IntercomUsageEnded(token) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied callbacks");
            Console.WriteLine("PASS: Intercom short/full offers, malformed payload and two retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyWarheadOffer()
    {
        const string flag = "SLFORGE_PRIVATE_WARHEAD_POST";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8651;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8652, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 343) == 0 && offer.Bytes < 344 &&
                offer.WarheadStarted == null && offer.WarheadDetonated == null &&
                offer.WarheadCancelled == null && offer.WarheadLeverToggled == null && offer.WarheadPanelUnlocked == null,
                "Partial Warhead offer became visible");
            Check(get(token, &offer, 344) == 0 && offer.Bytes == 344 &&
                offer.BeforeCustomEffectApplied == null && offer.ItemUseCompleted == null &&
                offer.WarheadStarted != null && offer.WarheadDetonated != null &&
                offer.WarheadCancelled != null && offer.WarheadLeverToggled != null && offer.WarheadPanelUnlocked != null,
                "Full Warhead offer missing or implicitly enabled an earlier route");
            var start = new WarheadStartedPostV1 { Automatic = 2 };
            var actor = new PlayerIdentityV1 { ConnectionId = -1, NetId = 1 };
            var lever = new WarheadLeverPostV1 { Actor = new PlayerIdentityV1 { ConnectionId = 1 }, Enabled = 2 };
            var panel = new WarheadUnlockPostV1 { Actor = new PlayerIdentityV1 { ConnectionId = 1 }, ReservedTail = 1 };
            Check(offer.WarheadStarted(token, &start) == (int)NotificationStatus.InvalidInput &&
                offer.WarheadCancelled(token, &actor) == (int)NotificationStatus.InvalidInput &&
                offer.WarheadLeverToggled(token, &lever) == (int)NotificationStatus.InvalidInput &&
                offer.WarheadPanelUnlocked(token, &panel) == (int)NotificationStatus.InvalidInput,
                "Malformed Warhead rows accepted by a live owner");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Warhead owner did not retire");
            attached = false;
            start.Automatic = 0;
            actor.NetId = 0;
            lever.Enabled = 1;
            panel.ReservedTail = 0;
            Check(offer.WarheadStarted(token, &start) == (int)NotificationStatus.HostError &&
                offer.WarheadDetonated(token) == (int)NotificationStatus.HostError &&
                offer.WarheadCancelled(token, &actor) == (int)NotificationStatus.HostError &&
                offer.WarheadLeverToggled(token, &lever) == (int)NotificationStatus.HostError &&
                offer.WarheadPanelUnlocked(token, &panel) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied callbacks");
            Console.WriteLine("PASS: Warhead short/full offers, malformed payloads and five retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyInventoryStateOffer()
    {
        const string flag = "SLFORGE_PRIVATE_INVENTORY_STATE_POST";
        string? previous = Environment.GetEnvironmentVariable(flag);
        const nint token = 8631;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8632, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 287) == 0 && offer.Bytes < 264 &&
                offer.ItemSelected == null && offer.ItemRemoved == null && offer.AttachmentChanged == null,
                "Partial InventoryState offer became visible");
            Check(get(token, &offer, 288) == 0 && offer.Bytes == 288 &&
                offer.ConnectionOpening == null && offer.PocketDimensionEscaped == null &&
                offer.ItemSelected != null && offer.ItemRemoved != null && offer.AttachmentChanged != null,
                "Full InventoryState offer missing");
            var selected = new ItemSelectedPostV1 { ConnectionId = 1, PreviousSerial = 65536 };
            var removed = new ItemRemovedPostV1 { ConnectionId = 1, Cause = 5 };
            var attachments = new AttachmentChangedPostV1 { ConnectionId = 1, Reserved = 1 };
            Check(offer.ItemSelected(token, &selected) == (int)NotificationStatus.InvalidInput &&
                offer.ItemRemoved(token, &removed) == (int)NotificationStatus.InvalidInput &&
                offer.AttachmentChanged(token, &attachments) == (int)NotificationStatus.InvalidInput,
                "Invalid InventoryState rows accepted by a live owner");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "InventoryState owner did not retire");
            attached = false;
            selected.PreviousSerial = 3;
            removed.Cause = 0;
            attachments.Reserved = 0;
            Check(offer.ItemSelected(token, &selected) == (int)NotificationStatus.HostError &&
                offer.ItemRemoved(token, &removed) == (int)NotificationStatus.HostError &&
                offer.AttachmentChanged(token, &attachments) == (int)NotificationStatus.HostError,
                "Retired owner accepted one of its copied callbacks");
            Console.WriteLine("PASS: InventoryState short/full offers and three retired callbacks");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyBeforeCustomEffectOffer()
    {
        const string flag = "SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT";
        const nint token = 8653;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8654, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 303) == 0 && offer.Bytes == 56 && offer.BeforeCustomEffectApplied == null,
                "Partial BeforeCustomEffect offer became visible");
            Check(get(token, &offer, 304) == 0 && offer.Bytes == 304 &&
                offer.BeforeCustomEffectApplied != null && offer.ItemUseCompleted == null && offer.WarheadStarted == null,
                "Full BeforeCustomEffect offer missing or implicitly enabled another route");

            var actor = new PlayerIdentityV1 { ConnectionId = 1, NetId = 2, PlayerId = 3, Incarnation = 4 };
            var proposal = new CustomEffectProposal { Intensity = 2, Duration = 3, HealPerSec = 1, Cancelled = 1 };
            byte good = (byte)'x';
            byte bad = 0xff;
            var copied = offer.BeforeCustomEffectApplied;
            Check(copied(token, &actor, &bad, 1, &proposal) == (int)DecisionStatus.InvalidInput &&
                proposal.Intensity == 2 && proposal.Duration == 3 && proposal.HealPerSec == 1 && proposal.Cancelled == 1,
                "Malformed type changed the seeded decision");
            Check(copied(token, &actor, &good, 1, &proposal) == (int)DecisionStatus.Ok &&
                proposal.Intensity == 2 && proposal.Duration == 3 && proposal.HealPerSec == 1 && proposal.Cancelled == 1,
                "Live empty owner did not preserve the seeded decision");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "BeforeCustomEffect owner did not retire");
            attached = false;
            Check(copied(token, &actor, &good, 1, &proposal) == (int)DecisionStatus.HostError &&
                proposal.Intensity == 2 && proposal.Duration == 3 && proposal.HealPerSec == 1 && proposal.Cancelled == 1,
                "Retired owner accepted one of its copied callbacks or changed its seed");
            Console.WriteLine("PASS: BeforeCustomEffect 303/304 offer, atomic malformed input, copied callback after retirement");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyItemCompletedOffer()
    {
        const string flag = "SLFORGE_PRIVATE_ITEM_USE_COMPLETED";
        const nint token = 8640;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8641, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 295) == 0 && offer.Bytes == 56 && offer.ItemUseCompleted == null,
                "Partial completion offer accepted");
            Check(get(token, &offer, 296) == 0 && offer.Bytes == 296 && offer.ItemUseCompleted != null &&
                offer.AttachmentChanged == null, "Full standalone completion offer missing");

            // Every non-null pointer has enough backing storage for the claimed
            // length, even if a future regression decodes before rejecting it.
            byte bad = 0xff;
            var row = new ItemUseCompletedV1 { ConnectionId = 1, Serial = 1, TypeBytes = 1 };
            int invalid = (int)NotificationStatus.InvalidInput;
            Check(offer.ItemUseCompleted(token, &row, null, null) == invalid,
                "Vanilla accepted inconsistent length");
            row.InstanceGeneration = 1;
            Check(offer.ItemUseCompleted(token, &row, &bad, null) == invalid,
                "Incomplete custom generations accepted");
            row.TypeGeneration = 2;
            Check(offer.ItemUseCompleted(token, &row, null, null) == invalid &&
                offer.ItemUseCompleted(token, &row, &bad, null) == invalid,
                "Null or invalid UTF-8 id accepted");
            byte* bigType = stackalloc byte[129];
            byte* bigState = stackalloc byte[16385];
            new Span<byte>(bigType, 129).Fill((byte)'a');
            new Span<byte>(bigState, 16385).Fill((byte)'a');
            row.TypeBytes = 129;
            Check(offer.ItemUseCompleted(token, &row, bigType, null) == invalid,
                "Oversized id was accepted");
            row.TypeBytes = 1;
            row.StateBytes = 1;
            Check(offer.ItemUseCompleted(token, &row, bigType, &bad) == invalid,
                "Invalid UTF-8 state was accepted");
            row.StateBytes = 16385;
            Check(offer.ItemUseCompleted(token, &row, bigType, bigState) == invalid,
                "Oversized state was accepted");
            int foreignStatus = -1;
            var foreignThread = new Thread(() =>
            {
                var otherRow = new ItemUseCompletedV1
                {
                    ConnectionId = 1, Serial = 1, InstanceGeneration = 1, TypeGeneration = 2, TypeBytes = 1,
                };
                byte otherBad = 0xff;
                delegate* unmanaged[Cdecl]<nint, ItemUseCompletedV1*, byte*, byte*, int> invoke =
                    &GameIngress.ItemUseCompleted;
                foreignStatus = invoke(token, &otherRow, &otherBad, null);
            }) { IsBackground = true };
            foreignThread.Start();
            Check(foreignThread.Join(TimeSpan.FromSeconds(5)) &&
                foreignStatus == (int)NotificationStatus.HostError,
                "Foreign owner must be refused before malformed completion UTF-8 is decoded");

            byte* validType = stackalloc byte[2] { 0xc3, 0xa9 };
            byte validState = (byte)'A';
            row.TypeBytes = 2;
            row.StateBytes = 1;
            Check(offer.ItemUseCompleted(token, &row, validType, &validState) == (int)NotificationStatus.Ok,
                "Valid custom completion was refused after malformed input");
            row.StateBytes = 0;
            Check(offer.ItemUseCompleted(token, &row, validType, null) == (int)NotificationStatus.Ok,
                "Custom completion with empty state was refused");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Completion scope did not retire");
            attached = false;
            row = new() { ConnectionId = 1, Serial = 1 };
            Check(offer.ItemUseCompleted(token, &row, null, null) == (int)NotificationStatus.HostError,
                "Retired completion pointer admitted a valid vanilla row");
            Console.WriteLine("PASS: completion short/full offer, bounded malformed data and retired scope");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyCustomEffectPostOffer()
    {
        const string flag = "SLFORGE_PRIVATE_CUSTOM_EFFECT_POST";
        const nint token = 8650;
        string? previous = Environment.GetEnvironmentVariable(flag);
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8651, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 375) == 0 && offer.Bytes == 56 &&
                offer.CustomEffectApplied == null && offer.CustomEffectRemoved == null,
                "Partial custom effect post offer accepted");
            Check(get(token, &offer, 376) == 0 && offer.Bytes == 376 &&
                offer.CustomEffectApplied != null && offer.CustomEffectRemoved != null &&
                offer.IntercomUsageEnded == null && offer.BeforeCustomEffectApplied == null,
                "Full isolated custom effect post offer missing or enabling predecessors");
            byte* bytes = stackalloc byte[129];
            new Span<byte>(bytes, 129).Fill((byte)'a');
            var row = new CustomEffectPostV1 { ConnectionId = 1, InstanceGeneration = 3, TypeBytes = 129 };
            int bad = (int)NotificationStatus.InvalidInput;
            Check(offer.CustomEffectApplied(token, &row, bytes) == bad, "Oversized effect id accepted");
            row.TypeBytes = 1;
            row.Cause = 6;
            Check(offer.CustomEffectRemoved(token, &row, bytes) == bad, "Unknown removal reason accepted");
            row.Cause = 0;
            bytes[0] = 0xff;
            Check(offer.CustomEffectApplied(token, &row, bytes) == bad, "Invalid UTF-8 accepted");
            bytes[0] = (byte)'a';
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Custom effect post scope did not retire");
            attached = false;
            Check(offer.CustomEffectApplied(token, &row, bytes) == (int)NotificationStatus.HostError &&
                offer.CustomEffectRemoved(token, &row, bytes) == (int)NotificationStatus.HostError,
                "Retired owner accepted an otherwise valid post fact");
            Console.WriteLine("PASS: custom effect post short/full offer, bounded input and copied retirement");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
        }
    }

    private static void VerifyRefusedPackages(string root)
    {
        if (!Path.IsPathFullyQualified(root) || Path.Exists(root)) throw new ArgumentException("Expected a fresh scope.", nameof(root));
        string plugins = Path.Combine(root, "plugins");
        var manifest = new { id = "refused.same", apiVersion = 2, entryAssembly = "Probe.dll", entryType = typeof(ToggleHealedProbe).FullName };
        foreach (string folder in new[] { "duplicate-a", "duplicate-b" })
        {
            string path = Directory.CreateDirectory(Path.Combine(plugins, folder)).FullName;
            File.Copy(typeof(ToggleHealedProbe).Assembly.Location, Path.Combine(path, "Probe.dll"));
            File.WriteAllBytes(Path.Combine(path, "plugin.json"), JsonSerializer.SerializeToUtf8Bytes(manifest));
        }
        string configs = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName;
        string data = Directory.CreateDirectory(Path.Combine(root, "data")).FullName;
        byte[] inventory = JsonSerializer.SerializeToUtf8Bytes(new[] { new { plugins, dependencies = Array.Empty<string>(), configs, data } });
        const nint token = 8614;
        Services services = new() { Bytes = (uint)sizeof(Services), Major = Services.ContractMajor };
        delegate* unmanaged[Cdecl]<nint, nint, void*, nuint, void*, nuint, int> start = &GameIngress.StartGameHostV2;
        using var errors = new StringWriter();
        TextWriter previous = Console.Error;
        try
        {
            Console.SetError(errors);
            fixed (byte* bytes = inventory)
            {
                GameIngress.StartupInputs inputs = new() { Scopes = bytes, ScopeBytes = (nuint)inventory.Length };
                Check(start(token, 8615, &services, services.Bytes, &inputs, (nuint)sizeof(GameIngress.StartupInputs)) == 0,
                    "Configured startup failed.");
            }
        }
        finally { Console.SetError(previous); previous.Write(errors.ToString()); }
        string[] refusals = errors.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
        Check(refusals.Length == 2 && refusals.All(line => line.Contains("refused 'refused.same'", StringComparison.Ordinal)) &&
            refusals.Any(line => line.Contains("duplicate-a", StringComparison.Ordinal)) &&
            refusals.Any(line => line.Contains("duplicate-b", StringComparison.Ordinal)), "Expected both duplicate refusals.");
        BindCosts(token);
        Events table = default;
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        Check(get(token, &table, (nuint)sizeof(Events)) == 0 && table.FirearmAdsChanged != null && table.TrySealEmptyRoster != null,
            "The cold proof or ordinary ADS route disappeared.");
        Check(table.TrySealEmptyRoster(token) == WireProof.SealedEmptyRoster, "Refused packages were mistaken for active generations.");
        Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok, "Refused-only owner did not stop.");
        Check(table.TrySealEmptyRoster(token) == 0, "A stale negotiated callback returned a proof.");
    }

    private static GameHost NewHost() => new(ManagedNotificationSession.Bind, static (_, _, _) => { }, static (_, _, _) => { });

    private static int Proof(nint token)
    {
        delegate* unmanaged[Cdecl]<nint, int> callback = &GameIngress.TrySealEmptyRoster;
        return callback(token);
    }

    private static void BindCosts(nint token)
    {
        delegate* unmanaged[Cdecl]<nint, nuint, delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void>, int> bind =
            &GameIngress.SetGameCostSink;
        Check(bind(token, (nuint)token + 1, &IgnoreCost) == 0, "Cost binding failed.");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void IgnoreCost(nuint token, byte* plugin, int pluginBytes, byte* operation, int operationBytes, ulong nanoseconds) { }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidDataException(message);
    }
}
