# EXILED source port v1

**Source migration, not binary compatibility.** This opt-in sample targets the
SDK at `acc08413` (ABI 22) without adding slots, runtime dependencies or a
patch engine. It does not load an EXILED assembly in SLForge. The adapter's
`V1` is a source contract, unrelated to the native service negotiation lane.

## A reproducible port

[WelcomeAndCare.cs](WelcomeAndCare.cs) is an original example, not copied
plugin code. The two handler bodies are compiled from the same source.
`EXILED_REFERENCE` selects legacy config, lifecycle and subscription wiring.
The normal .NET 8 build selects SLForge's plugin base, event subscriptions,
named enum aliases and [callback-scoped views](EventViews.cs). No casts
between numeric IDs from different releases. See
[the embedded harness](../../../crates/slrusted/src/slforge/tests/public_api.rs)
for the independently stated expectations, not a simulator of either API.

| Original callback policy | What the embedded run must observe |
|---|---|
| Broadcast “Welcome!” for 5 seconds at join. | One targeted RPC with the exact payload per valid join; no network send or client rendering asserted. |
| Give one medkit only to a living player. | None in the lobby; exactly one on a live late join, after owner drain. A queued event for an old connection incarnation must not affect its replacement. |
| Halve positive damage to scientists; cancel a 99-point attempt. | A 10-point attempt removes 5 HP. The 99-point attempt changes no HP. After unload a 10-point attempt removes 10 HP. |
| Preserve existing denials, zero and instant-kill sentinel. | These guards are in the shared handler; the above embedded scenario does not exercise every guard or every role. |

Run offline on the owner's existing Windows setup, with one build slot.
Use trusted local references of the corresponding version. Build outputs
belong outside source control. The type check never starts EXILED or loads
the old sample; it is **not** an EXILED runtime comparison.

```powershell
# From the repository root. Set these to the local input directories first:
# $legacyRefs: owner-authorized EXILED 9.15.1 reference directory
# $nethost: .NET 8 win-x64 nethost.dll; $fixtures: complete 15.0 data directory
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
$env:SLRUSTED_TEST_DATA = $fixtures
./slforge/compatibility/exiled-v1/check-reference.ps1 -References $legacyRefs
# Offline restore only if this worktree is fresh; the projects need no packages.
foreach ($project in 'slforge/SLForge.InProcess', 'slforge/tests/FixturePlugin') {
    dotnet restore $project --source $emptyLocalFeed -p:NuGetAudit=false
    if ($LASTEXITCODE) { throw "Restore failed: $project" }
}
./slforge/tests/run-public-api.ps1 -ExiledSourcePort -Nethost $nethost
```

`$emptyLocalFeed` is an existing empty directory. The reference check uses
the installed .NET 8 SDK compiler and .NET Framework 4.8 reference pack. The
test requires the same five extracted fixture files as the original harness:
`schema/schema.json` and `world/{identities,mapgen,roles,items}.json`. Its
manifest set must omit `welcome-plugin` and select
`ExiledSourcePort.WelcomeAndCare` for `damage-modifier` so unload targets the
right generation. This leaves **five manifests, six scenarios**; the other
four scenarios are existing SDK controls, not additional ports. Expect
`EXILED_SOURCE_PORT_VERIFIED=WelcomeAndCare` only after a real CLR round trip.
Without the switch the six original manifests remain unchanged.

## Compatibility map at the baseline

“Direct” means an equivalent scoped operation, not a matching legacy type.
“Adapter” means this port implements a limited source view. “Rewrite” needs
an explicit semantic decision; there is no silent fallback.

| Capability and observed use | Classification | SLForge boundary |
|---|---|---|
| EXILED joined / verified; LabApi PlayerEvents.Joined | Adapter for EXILED join; verified not mapped | EXILED fires on ReferenceHub.Start, before verification. PlayerSubscriptions.Joined delivers later at the safe owner phase and skips stale identities. It is not proof of verification. |
| Player broadcast, item, role | Direct operations plus adapter | Player.Broadcast(text, seconds) targets one player. The view reverses arguments and maps only a medkit grant; rejection throws. It returns no EXILED Item. Role.Type in a damage callback is a snapshot, not an editable live role. |
| EXILED Hurting | Adapter | Amount uses EXILED float precision over BeforeDamageEvent.Damage; replacement validation and sticky cancellation remain SDK policy. No re-allow, live victim mutation, or arbitrary DamageHandler replacement. |
| LabApi 2.0 PlayerHurtingEventArgs | Rewrite | Exposes a mutable DamageHandlerBase and IsAllowed, not EXILED Amount. Port only a matching amount/decision policy; do not cast handlers across frameworks. |
| Custom items, effects and roles | Rewrite / unverified | PublicItems/PublicEffects and generation-scoped registrations support authored behavior. A whole EXILED CustomRole, legacy skin or icon renderer is not established by this sample. |
| MEC Timing.RunCoroutine, KillCoroutines, WaitUntilDone | Rewrite | RunEvery/RunOnServerAsync offer lifecycle-bound owner callbacks, not MEC segment ordering or Unity frame semantics. Re-express state/termination explicitly. |
| UnityEngine GameObject, Transform, Component | Rewrite; client-only code unsupported | World.GameObject is a network handle here. No MonoBehaviour, AddComponent, Transform hierarchy or prefab execution on a player's client is implied. |
| Unity Physics, SphereCastNonAlloc, OverlapSphereNonAlloc | Rewrite | Physics.Raycast and RaycastPlayers are separate APIs. PhysicsBodies uses replicated toys. A Unity query mask, trigger set or non-alloc buffer contract cannot be assumed identical. |
| Mirror Spawn/ShowForConnection/HideForConnection | Rewrite | Use supported AdminToys and per-recipient Visuals for their documented cases. PluginObjectTracker ties tagged objects to a generation. No arbitrary SyncVars or Mirror authority shim. |
| ProjectMER SpawnSchematic, animation, spawn/destroy hooks | Rewrite / unverified | Supported poses and per-player primitives alone do not import a ProjectMER hierarchy or reproduce animation callbacks. |
| HintServiceMeow dynamic hint layout | Unsupported as a drop-in | A broadcast is a banner, not layered text layout, queueing or dynamic priorities. |
| Harmony Prefix, Postfix, ReversePatch, Transpiler | Rewrite / deferred | Only use a future approved typed gameplay hook. No Harmony target was applied here and no IL or binary rewrite is provided. |
| Authentication, bans, anti-cheat, listing | Out of scope | Do not patch security controls. |

### Evidence, not redistributed dependencies

* EXILED checkout `03aa51c9`: `Exiled.Events/Handlers/Player.cs`, the
  `Joined` patch, `JoinedEventArgs`, `HurtingEventArgs` and
  `Exiled.API/Features/Player.cs`. Source props default to 9.15.0; the
  separate local type-check references are Exiled.API/Events 9.15.1.
* The installed Dedicated 15.0 LabApi 2.0.0.0 (SHA-256
  `BB45433C498060DBECD3DD7C3E4BDB5E710D815E05381CCF7B13F11991DB407A`)
  was inspected statically for PlayerEvents, PlayerJoinedEventArgs,
  PlayerHurtingEventArgs and Player. It is **not** the older 1.1.7 reference.
* Owner's CustomEffectsAndItems source: manager Initialize/Dispose is
  library lifecycle, not a standalone plugin. BasePlayerSkin handles role
  and leave events; SuitBinder uses ProjectMER and Mirror; HitEffects uses
  Unity queries and MEC. Do not copy those dependencies into this sample.
* Owner's AnacondaFullRP 1.9.7.3 from the 0.9.2 Wardrobe bundle (SHA-256
  `7A533F4FDF01A1966453B16788ABF44F12E64C8376C07708730597537EFE4A66`):
  read-only PE assembly/member references include Joined/Hurting,
  Broadcast/AddItem, CustomEffectsAndItems 1.0, EXILED 9.15.1, LabApi 1.1.7,
  MEC, Mirror, ProjectMER 1.0, HintServiceMeow 6.0 and Harmony 2.2.2.
  Member references indicate dependencies, not runtime reachability.
  No owner DLL was executed or rewritten.

The old server, actual client, end-to-end installation, reload of this
specific port and third-party plugin compatibility are not proven by a
successful embedded test. No native patch or ForgeIR is part of this gate.
