using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using System.Linq;

public sealed class Fixture : Plugin
{
    public override void OnEnabled()
    {
        Write("enabled");
        if (ConfigurationDirectory is not null && DataDirectory is not null)
        {
            var settings = LoadOrCreateConfig(new Settings { Value = "default" });
            Write($"scoped:{System.IO.Path.GetFileName(ConfigurationDirectory)}:{settings.Value}");
        }
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_SERVICE") == "1")
        {
            var args = new AbiWriter();
            args.Int64(1);
            var bytes = SlForgeNative.Invoke("slforge.example.counter", 1, "increment", args.ToArray());
            var reader = new AbiReader(bytes);
            Write("service-increment:" + reader.Int64());
        }
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_THREAD") == "1")
        {
            var thread = new System.Threading.Thread(() =>
            {
                try { SlForgeNative.DrainEvents(); Write("service-thread-fail"); }
                catch (System.InvalidOperationException) { Write("service-thread-rejected"); }
                try { SlForgeGame.TryGetPlayer(1, out _); Write("game-thread-fail"); }
                catch (System.InvalidOperationException) { Write("game-thread-rejected"); }
            });
            thread.Start();
            thread.Join();
        }
        CheckHandlesDuringCommand();
    }
    public sealed class Settings
    {
        public string Value { get; set; } = "";
    }
    public override void OnDisabled() => Write("disabled");
    static void CheckHandlesDuringCommand()
    {
        var dir = System.Environment.GetEnvironmentVariable("SLFORGE_TEST_HANDLES_DIR");
        if (dir is null) return;
        var currentPath = System.IO.Path.Combine(dir, "current.txt");
        var savedPath = System.IO.Path.Combine(dir, "handles.txt");
        if (!System.IO.File.Exists(currentPath)) return;
        var current = System.IO.File.ReadAllText(currentPath).Split(',');
        if (System.IO.File.Exists(savedPath))
        {
            var old = System.IO.File.ReadAllText(savedPath).Split(',').Select(value => uint.Parse(value)).ToArray();
            if (old[0] != uint.Parse(current[0]) || old[2] != uint.Parse(current[1]))
            {
                Write(SlForgeGame.TryGetPlayer(new EntityHandle(old[0], old[1]), out _) ? "stale-player-fail" : "stale-player-ok");
                Write(SlForgeGame.ObjectExists(new EntityHandle(old[2], old[3])) ? "stale-object-fail" : "stale-object-ok");
            }
        }
        if (!SlForgeGame.TryGetPlayer(int.Parse(current[0]), out var player) ||
            !SlForgeGame.TryGetObject(uint.Parse(current[1]), out var obj))
            throw new System.InvalidOperationException("Could not resolve current handles");
        // The new facade must agree with the legacy ABI inside the real owner command.
        if (Player.Get(player.Handle) != player || Player.GetByConnectionId(player.ConnectionId) != player ||
            !player.TryReadIdentity(out var identity) || identity != player.Identity ||
            !player.Exists || !player.TryGetGameObject(out var linked) || linked != obj ||
            GameObjects.Get(obj.NetId) != obj)
            throw new System.InvalidOperationException("Player facade disagrees with the host handles");
        // Spectators may have no health component. Do not treat absence as zero or mutate state.
        bool hasHealth = player.Stats.TryGetHealth(out var health);
        bool hasSnapshot = player.TryReadSnapshot(out var snapshot);
        if (hasHealth != hasSnapshot || (hasSnapshot &&
            (snapshot.Identity != identity || snapshot.Health != health)))
            throw new System.InvalidOperationException("Player facade snapshot disagrees with host state");
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_PLAYER_API_V1") == "1")
        {
            if (!SlForgeGame.HasPlayerApiV1 || !Players.List.Contains(player) ||
                !Players.TryGetByPlayerId(player.PlayerId, out var byId) || byId != player ||
                !Players.TryGetByNetId(player.NetId, out var byNet) || byNet != player)
                throw new System.InvalidOperationException("Player extension list disagrees with host identity");
            var state = player.ReadState();
            if (state.Identity != identity || state.Health.HasValue != hasHealth ||
                (hasHealth && state.Health != health))
                throw new System.InvalidOperationException("Player extension state disagrees with ABI-2 health");
            _ = player.Inventory.Items;
            _ = player.Inventory.Ammo;
            _ = player.TryGetNickname(out _);
            Write("player-api-v1-read-ok");
        }
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_GAMEPLAY_API_V1") == "1")
        {
            if (!SlForgeGame.HasGameplayApiV1)
                throw new System.InvalidOperationException("Gameplay API extension unavailable");
            _ = Round.State;
            _ = Respawn.Waves;
            _ = Facility.Rooms;
            _ = Doors.List;
            _ = Pickups.List;
            _ = AdminToys.List;
            _ = Warhead.TryRead(out _);
            _ = player.TryGetRoom(out _);
            _ = player.Stats.TryReadCombat(out _);
            Write("gameplay-api-v1-read-ok");
        }
        System.IO.File.WriteAllText(savedPath, $"{player.Handle.Id},{player.Handle.Generation},{obj.Handle.Id},{obj.Handle.Generation}");
        Write("handles-captured");
    }
    public override void OnPlayerAdded(PlayerEvent player)
    {
        Write("added:" + player.ConnectionId);
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_EVENT_GAME_API") == "1")
        {
            try
            {
                SlForgeGame.TryGetPlayer(player.ConnectionId, out _);
                Write("event-game-api-fail");
            }
            catch (System.InvalidOperationException) { Write("event-game-api-unavailable"); }
        }
        var dir = System.Environment.GetEnvironmentVariable("SLFORGE_TEST_HANDLES_DIR");
        if (dir is not null)
            System.IO.File.WriteAllText(System.IO.Path.Combine(dir, "current.txt"), $"{player.ConnectionId},{player.NetId}");
    }
    public override void OnPlayerJoined(PlayerEvent player) => Write("joined:" + player.ConnectionId);
    public override void OnGeneratorStarted(GeneratorStartedEvent generatorStarted) => Write("generator-started:" + generatorStarted.GeneratorNetId + ":" + generatorStarted.ColliderId);
    public override void OnGeneratorEngaged(GeneratorEngagedEvent generatorEngaged) => Write("generator-engaged:" + generatorEngaged.GeneratorNetId + ":" + (generatorEngaged.ActorConnectionId?.ToString() ?? "none"));
    public override void OnTeslaShocked(TeslaShockedEvent teslaShocked) => Write("tesla-shocked:" + teslaShocked.TeslaGateNetId);
    public override void OnDecontaminationPhaseChanged(DecontaminationPhaseChangedEvent decontaminationPhaseChanged) => Write("decon-phase:" + decontaminationPhaseChanged.PhaseIndex);
    public override void OnPlayerEscaped(PlayerEscapedEvent playerEscaped) => Write("player-escaped:" + (int)playerEscaped.Scenario);
    public override void OnPlayerTeleported(PlayerTeleportedEvent playerTeleported) => Write("player-teleported:" + playerTeleported.To.X);
    public override void OnAdminToyInteracted(AdminToyInteractedEvent adminToyInteracted) => Write("admin-toy:" + adminToyInteracted.ToyNetId + ":" + adminToyInteracted.Destroyed);
    public override void OnLandlineUsed(LandlineUsedEvent landlineUsed) => Write("landline:" + landlineUsed.PhoneNetId + ":" + (int)landlineUsed.State);
    public override void OnPocketDimensionCaptured(PocketDimensionCapturedEvent pocketDimensionCaptured) => Write("pocket-captured:" + (pocketDimensionCaptured.AttackerConnectionId?.ToString() ?? "none"));
    public override void OnPocketDimensionEscaped(PocketDimensionEscapedEvent pocketDimensionEscaped) => Write("pocket-escaped");
    public override void OnPocketDimensionFailed(PocketDimensionFailedEvent pocketDimensionFailed) => Write("pocket-failed");
    public override void OnIntercomUsageStarted(IntercomUsageStartedEvent intercomUsageStarted) => Write("intercom-started");
    public override void OnIntercomUsageEnded(IntercomUsageEndedEvent intercomUsageEnded) => Write("intercom-ended");
    public override void OnScp914Activated(Scp914ActivatedEvent scp914Activated) => Write("scp914-activated:" + (int)scp914Activated.Setting);
    public override void OnThrowableThrown(ThrowableThrownEvent throwableThrown) => Write("throwable:" + throwableThrown.ProjectileNetId);
    public override void OnWarheadCancelled(WarheadCancelledEvent warheadCancelled) => Write("warhead-cancelled:" + (warheadCancelled.ActorConnectionId?.ToString() ?? "none"));
    public override void OnPlayerHandcuffed(PlayerHandcuffedEvent playerHandcuffed) => Write("handcuffed:" + (playerHandcuffed.AttackerConnectionId?.ToString() ?? "none"));
    public override void OnPlayerHandcuffsRemoved(PlayerHandcuffsRemovedEvent playerHandcuffsRemoved) => Write("handcuffs-removed");
    public override void OnCassieAnnouncementQueued(CassieAnnouncementQueuedEvent cassieAnnouncementQueued) => Write("cassie-queued:" + cassieAnnouncementQueued.Content);
    public override void OnSpectatingTargetChanged(SpectatingTargetChangedEvent spectatingTargetChanged) => Write("spectating:" + spectatingTargetChanged.PreviousTargetNetId + "->" + spectatingTargetChanged.NewTargetNetId);
    public override void OnRadioToggled(RadioToggledEvent radioToggled) => Write("radio:" + radioToggled.Serial + ":" + radioToggled.Enabled);
    public override void OnWarheadLeverToggled(WarheadLeverToggledEvent warheadLeverToggled) => Write("warhead-lever:" + warheadLeverToggled.PanelNetId + ":" + warheadLeverToggled.Enabled);
    public override void OnGeneratorUnlocked(GeneratorUnlockedEvent generatorUnlocked) => Write("generator-unlocked:" + generatorUnlocked.GeneratorNetId);
    public override void OnGeneratorDoorToggled(GeneratorDoorToggledEvent generatorDoorToggled) => Write("generator-door:" + generatorDoorToggled.Opened);
    public override void OnGeneratorActivationStopped(GeneratorActivationStoppedEvent generatorActivationStopped) => Write("generator-stopped:" + generatorActivationStopped.ViaCancelButton);
    public override void OnVoiceChannelChanged(VoiceChannelChangedEvent voiceChannelChanged) => Write("voice-channel:" + (int)voiceChannelChanged.Channel);
    public override void OnMuteFlagsChanged(MuteFlagsChangedEvent muteFlagsChanged) => Write("mute-flags:" + (int)muteFlagsChanged.Flags);
    public override void OnRoundRestartRequested(RoundRestartRequestedEvent roundRestartRequested) => Write("round-restart-requested:" + roundRestartRequested.Automatic);
    public override void OnRoundRestarted(RoundRestartedEvent roundRestarted) => Write("round-restarted");
    public override void OnScp914KnobChanged(Scp914KnobChangedEvent scp914KnobChanged) => Write("scp914-knob:" + (int)scp914KnobChanged.Previous + "->" + (int)scp914KnobChanged.Current);
    public override void OnGrenadeExploded(GrenadeExplodedEvent grenadeExploded) => Write("grenade-exploded:" + grenadeExploded.Position.X + ":" + (grenadeExploded.AttackerConnectionId?.ToString() ?? "none"));
    public override void OnJailbirdAttacked(JailbirdAttackedEvent jailbirdAttacked) => Write("jailbird-attacked:" + jailbirdAttacked.Serial + ":" + jailbirdAttacked.Charged + ":" + jailbirdAttacked.Damage);
    public override void OnJailbirdExploded(JailbirdExplodedEvent jailbirdExploded) => Write("jailbird-exploded:" + jailbirdExploded.Serial);
    public override void OnScp914CycleCompleted(Scp914CycleCompletedEvent scp914CycleCompleted) => Write("scp914-cycle:" + (int)scp914CycleCompleted.Setting + ":" + scp914CycleCompleted.Mode + ":" + (scp914CycleCompleted.ActorConnectionId?.ToString() ?? "none"));
    public override void OnWarheadPanelUnlocked(WarheadPanelUnlockedEvent warheadPanelUnlocked) => Write("warhead-unlocked:" + warheadPanelUnlocked.PanelNetId);
    public override void OnVoiceStartedTransmitting(VoiceStartedTransmittingEvent voiceStartedTransmitting) => Write("voice-started");
    public override void OnDryFired(DryFiredEvent dryFired) => Write("dry-fired:" + dryFired.Serial);
    public override void OnMicroHidExploded(MicroHidExplodedEvent microHidExploded) => Write("microhid-exploded:" + microHidExploded.Serial);
    public override void OnMicroHidWindDown(MicroHidWindDownEvent microHidWindDown) => Write("microhid-winddown:" + microHidWindDown.Readiness.ToString(System.Globalization.CultureInfo.InvariantCulture));
    public override void OnPlayerLeaving(PlayerEvent player)
    {
        Write("leaving:" + player.ConnectionId);
    }
    public override void OnRoleChanged(RoleChangedEvent role)
    {
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_GAMEPLAY_API_V1") != "1") return;
        Write($"role-changed:{role.ConnectionId}:{(int)role.PreviousRole}:{(int)role.NewRole}:{(byte)role.SpawnFlags}");
        try { Player.GetByConnectionId(role.ConnectionId); Write("role-event-game-api-fail"); }
        catch (System.InvalidOperationException) { Write("role-event-game-api-unavailable"); }
    }
    public override void OnBeforeDamage(BeforeDamageEvent damage)
    {
        Write("damage:" + damage.Damage);
        if (damage.Damage == 10) damage.SetDamage(5);
        if (damage.Damage == 20) damage.Cancel();
        if (damage.Damage == 30) System.Threading.Thread.Sleep(1500);
        if (damage.Damage == 40) damage.SetDamage(double.NaN);
    }

    static void Write(string text)
    {
        var path = System.Environment.GetEnvironmentVariable("SLFORGE_TEST_LOG");
        if (path is not null) System.IO.File.AppendAllText(path, text + "\n");
    }
}

public sealed class FailingFixture : Plugin
{
    public override void OnEnabled() => throw new System.InvalidOperationException("enable failed");
    public override void OnDisabled() { }
}

/// Writes an invalid value through reflection to bypass the SDK setter. The host must discard
/// only this plugin's mutation and keep mutations made by earlier plugins in the same event.
public sealed class CorruptFixture : Plugin
{
    public override void OnEnabled() { }
    public override void OnDisabled() { }
    public override void OnBeforeDamage(BeforeDamageEvent damage)
    {
        typeof(BeforeDamageEvent).GetProperty(nameof(BeforeDamageEvent.Damage))!
            .GetSetMethod(nonPublic: true)!
            .Invoke(damage, new object[] { double.NaN });
    }
}
