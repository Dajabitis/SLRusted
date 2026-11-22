# SCP abilities audit — 14.2.9

Audit of the original SCP role abilities against the SLRusted port, from the decompiled
`Assembly-CSharp.dll` of the installed dedicated server (14.2.9) and the extracted
`data/world/roles.json` (subroutine lists in `SubroutineManagerModule.AllSubroutines` order;
`SyncIndex` = list position + 1).

All SCP abilities travel as `PlayerRoles.Subroutines.SubroutineMessage` (a custom Mirror
message, not per-ability RPCs): `SyncIndex` byte, owner player id, role byte, length-prefixed
payload. The server's confirmation is the same message with the subroutine's `ServerWriteRpc`
payload. Cooldowns are `AbilityCooldown` (`WriteCooldown`: f64 `NextUse`, f64 `InitialTime`,
absolute `NetworkTime.time`).

Status legend: **implemented** = server path present and autotested; **partial** = part of the
mechanic; **missing** = not ported.

## SCP-049 (`Scp049Role`, role id 5)

Subroutines (SyncIndex): 1 `Scp049ResurrectIndicators`, 2 `Scp049AttackAbility`,
3 `Scp049ResurrectAbility`, 4 `Scp049SenseAbility`, 5 `Scp049CallAbility`,
6 `Scp049ChaseThemeProvider` (client-side music).

| Ability | Original class | Command / RPC payload | Status | Notes |
|---|---|---|---|---|
| Attack | `Scp049AttackAbility` | cmd: target player id; rpc: cooldown + `isInstakill` + `isTarget` bools | implemented | 1.5 s cooldown, 1.728 m, `FpcStateProcessor.Mask` LoS, 0.4 s backtracking; CardiacArrest 21 s (prefab `_statusEffectDuration`), instakill on a second hit |
| Cardiac arrest | `CustomPlayerEffects.CardiacArrest` | effect SyncList | implemented | 8 damage / 1 s tick (`TimeBetweenTicks` from the player prefab), ×3 stamina use, cured by SCP-500/Adrenaline |
| Sense | `Scp049SenseAbility` | cmd: target id (0 = fail); rpc: target id + cooldown + duration | implemented | 20 s duration, 25 s cooldown on loss, 2.5 s on fail; view check `_dotThreshold` 0.88 / `_distanceThreshold` 350 (prefab); sprint speed while held |
| Doctor's Call | `Scp049CallAbility` | cmd: empty; rpc: cooldown + duration | implemented | 20 s duration, 45 s cooldown after it ends; zombie shield regen gate |
| Resurrection | `Scp049ResurrectAbility` (`RagdollAbilityBase`) | cmd: ragdoll net id + component byte (0 = cancel); rpc: ragdoll ref + completion f64 + error byte | implemented | 7 s, `RangeSqr` 3.5, 12 s corpse window (18 s for sense targets), max 2 revivals, +200 HS reward, ground check 1 m |
| Corpse indicators | `Scp049ResurrectIndicators` (`RagdollIndicatorsBase`) | rpc: type byte + net id (or full list) | implemented | add/remove/full-resync to owner + spectators |
| Chase theme | `Scp049ChaseThemeProvider` | client-side | missing | music, no server state |

Values from the prefab: HP 2500, HS curve 700→300 (steps at 0.1..0.9 health), regen 5 %/s after
10 s, walk 4.6 / sprint 5.8.

## SCP-049-2 (`ZombieRole`, role id 10)

Subroutines: 1 `ZombieAudioPlayer`, 2 `ZombieIndicatorTracker`, 3 `ZombieAttackAbility`,
4 `ZombieConsumeAbility`, 5 `ZombieBloodlustAbility`.

| Ability | Original class | Command / RPC payload | Status | Notes |
|---|---|---|---|---|
| Spawn health | `ZombieRole.SpawnObject` | public spawn data: u16 max HP + bool confirmation box | implemented | 600 for sense targets, ×0.9 per revival, rounded to tens; HS starts 0 |
| Attack | `ZombieAttackAbility` (`SingleTargetAttackAbility`) | cmd: relative position + quaternion + target list; rpc: `AttackResult` byte | missing | 40 damage, 1.3 s cooldown, 0.7 radius / 0.5 offset sphere |
| Consume | `ZombieConsumeAbility` (`RagdollAbilityBase`) | cmd: ragdoll ref; rpc: ragdoll + completion + error | missing | 7 s, `RangeSqr` 3.3, +100 HP, cannot cancel, human corpses only |
| Bloodlust | `ZombieBloodlustAbility` | rpc: bool looking at target | missing | speed ramps 4.9→5.4 while a human is in view (350 m) |
| Shield | `ZombieShieldController` | stat sync | implemented | 100 max, 20/s regen only within 10 m of an active Doctor's Call |
| Growl | `ZombieAudioPlayer` | rpc: sound id + relative position | missing | random 7.5–11.25 s |

## SCP-096 (`Scp096Role`, role id 9)

Subroutines: 1 `Scp096StateController`, 2 `Scp096AudioPlayer`, 3 `Scp096TargetsTracker`,
4 `Scp096AttackAbility`, 5 `Scp096ChargeAbility`, 6 `Scp096RageManager`, 7 `Scp096PrygateAbility`,
8 `Scp096RageCycleAbility`, 9 `Scp096TryNotToCryAbility`, 10 `Scp096ChaseThemeProvider`.

| Ability | Original class | Command / RPC payload | Status | Notes |
|---|---|---|---|---|
| Face detection | `Scp096TargetsTracker.IsObservedBy` | rpc: target id list | missing | head point, 0.52 inner dot, 50 m vision, `HeadSize` 0.02 |
| Rage cycle | `Scp096RageCycleAbility` + `Scp096RageManager` | cmd: empty; rpc: activation cooldown / enraged time left | missing | 6.1 s enraging, 20 s base rage + 3 s per extra target (max 35), 5 s calming, 6 s post-rage cooldown |
| Attack | `Scp096AttackAbility` | cmd: position + quaternion + nearby targets; rpc: hit result byte (0x40 = left) | missing | 60 damage, 0.5 s cooldown, 1.2 radius / 1.0 offset sphere, Concussed 2.5 s |
| Charge | `Scp096ChargeAbility` | cmd: empty; rpc: cooldown + duration | missing | 1 s at 18.5 m/s, 5 s cooldown, 90/35 damage, box 0.5×0.9×1.0 |
| Try not to cry | `Scp096TryNotToCryAbility` | cmd: position + quaternion; rpc: empty | missing | wall-facing validation, ×2 HS regen |
| Pry gate | `Scp096PrygateAbility` | cmd: door ref; rpc: door ref | missing | 200 damage in the gate, 2 s pry |
| State sync | `Scp096StateController` | rpc: rage byte + ability byte | missing | Docile/Distressed/Enraged/Calming; None/TryingNotToCry/Attacking/Charging/PryingGate |
| Movement | `Scp096MovementModule` | — | partial | docile 4.2 only; rage speeds missing |

HP 3000, HS regen 2.5 %/s after 15 s. Damage handler `Scp096DamageHandler` (id 5) adds ragdoll
velocity per attack type.

## SCP-173 (`Scp173Role`, role id 0)

Subroutines: 1 `Scp173AudioPlayer`, 2 `Scp173BlinkTimer`, 3 `Scp173ObserversTracker`,
4 `Scp173SnapAbility`, 5 `Scp173TantrumAbility`, 6 `Scp173BreakneckSpeedsAbility`,
7 `Scp173TeleportAbility`, 8 `Scp173ChaseThemeProvider`.

| Ability | Original class | Status | Notes |
|---|---|---|---|
| Observation | `Scp173ObserversTracker` | implemented | vision + reference-point LoS |
| Blink / teleport | `Scp173BlinkTimer`, `Scp173TeleportAbility` | implemented | 3 s baseline, 8 m, breakneck ×1.8 |
| Snap | `Scp173SnapAbility` | implemented | 1.5 m ray, backtracking |
| Breakneck | `Scp173BreakneckSpeedsAbility` | implemented | 40 s recharge, 10 s stare limit |
| Tantrum | `Scp173TantrumAbility` | missing | needs `Stained` effect and the tantrum pool object |
| Hitboxes | `Scp173CharacterModel` | partial | upright capsule approximation |

## SCP-106 (`Scp106Role`, role id 3)

Subroutines include `Scp106Attack`, `Scp106StalkAbility`, `Scp106HuntersAtlasAbility`,
`Scp106VigorAbilityBase` derivatives, `Scp106SinkholeController`, `Scp106HumeShieldController`.
All missing. The pocket dimension models (`pocket_dimension.rs`) exist but are not wired to the
role; `Scp106PocketExitFinder` / `Scp106PocketItemManager` are not ported.

## SCP-939 (`Scp939Role`, role id 16)

Subroutines include `Scp939ClawAbility`, `Scp939LungeAbility`, `Scp939AmnesticCloudAbility`,
`Scp939FocusAbility`, mimicry (`MimicryRecorder`/`MimicryTransmitter`/`EnvironmentalMimicry`/
`MimicPointController`) and the ripple trackers. All missing; the Mimicry voice channel and the
privacy flags are already stored.

## SCP-079 (`Scp079Role`, role id 7)

Not a supported role yet (`is_supported` excludes it). Cameras (`Scp079Camera`), aux energy
(`Scp079AuxManager`), tiers (`Scp079TierManager`), door/elevator/tesla/blackout/lockdown/ping/
speaker abilities and the recontainer are all missing. AdminToys' `Scp079CameraToy` is a
separate admin object, not the role's camera system.

## SCP-3114 (`Scp3114Role`, role id 23)

Holiday-only spawn chance in this build (`spawn_chance` returns 0 off-holiday). Identity,
disguise (`Scp3114Disguise`), strangle, dance, slap and the ragdoll-to-bones converter are
missing.

## Seasonal

SCP-1507 (flamingos), SCP-956, SCP-2536: not roles in the normal round; their damage handlers
exist in `DamageHandlers.DefinedConstructors` (ids 15, 16) but the objects are not ported.
