# Original-client acceptance

Owner-operated tests, not automated server test claims. **15.0 acceptance is pending.** Use the exact matching original 15.0 client, candidate SHA and generated data. The owner reported client availability planned for December 13, 2026; no run is claimed here. Use isolated loopback unless explicitly authorized otherwise. Record build SHA, OS, game version, seed, tickrate, exact scenario, owner/observer perspective, PASS/FAIL/NOT TESTED and logs/video when useful.

## Alpha 5 — required client gates

- [ ] Connect, authenticate in authorized scope, spawn, disconnect/reconnect, late join, round restart. Check owner vs observers and scene object lifecycle.
- [ ] Role spawn flags: human and ordinary SCP, `UseSpawnpoint` on/off; position, yaw/pitch, inventory; `ShowIntroScreen` set/cleared independently. Verify intro for owner and no unintended observer UI.
- [ ] SCP-953 camera: pounce/grapple entry, decision, return on ordinary completion; interruption by death, role change, release and disconnect.
- [ ] SCP-953 slash, fox hunt, bewitch, essence, disguise transitions, appearance, chase theme, sounds/subtitles; living and dead target drag; abandoned body freeze. Active late join and fresh join after attacker disconnect are different scenarios.
- [ ] ChaosCar: first/third-person driving visuals, settings, steering/braking, position override, exiting role, current and new observer.
- [ ] Surface ArtPass and Christmas: SZ doors, Gate A closed/open, passenger enters/exits rotated cabin, stops and cabin leaves; Gate B, Miniwave and diagonal cargo, blast gates/chopper in correct variant.
- [ ] Facility: EWL and other lockers, Jailbird/3-X pickup binding while moving, open/reverse/close, accepted-item revalidation, late join/reconnect, pedestal interaction and dynamic collision.
- [ ] Physics: G-drop vertical/horizontal/stopped player, keycard/weapon/medkit, shallow passive grenade sliding, sleep/wake, death drop and ragdoll. SCP-018 initial bounce, subsequent bounce/acceleration and visible divergence. Record initial conditions separately.
- [ ] Weapons: SCP-127 pickup voice/draw, Logicer hold LMB/full-empty reload, shotgun single missing/14 of 16/empty/interrupted reload and firing readiness. Separate animation mismatch from ammo/chamber state.
- [ ] SCP-096: face target → rage cycle (distressed/enraged/calming), TryNotToCry freeze and doubled Hume regen, left/right slaps, Charge (victim directly ahead hit; beside or behind 096 not hit; door/window in the box damaged once), PryGate kill while prying, HumeShield blocked while enraged, late join during distress, death/role-change/reconnect clearing the rage. Slap/charge through a closed door or wall must miss even in range; looking at the face through dense SCP-244 fog or in a darkened room with no light (held flashlight/firearm light on = seen) must not add a target; damaging 096, including a lethal hit, adds the attacker as a target; with movement lag, a slap may connect at the victim's claimed (recent) position and a moving 096's sphere follows the claimed pose.
- [ ] SCP-106: attack corrosion then pocket capture, last-human kill instead of capture in a started round, Stalk (submerge, hidden from healthy enemies, visible to traumatized/injured close by, vigor drain/regen), Hunter's Atlas (cost by distance, no emergence beside locked containment gates), vigor stat for owner and spectators, pocket decay/exit, passthrough slowdown at doors and glass, late spectator receiving stalk/vigor state. Walk through a closed passable door and a box-glass panel while slowed, but stay blocked by a non-passable door; a submerged SCP-106 takes no firearm/Tesla/explosion/MicroHID damage; Atlas emerges at a connector or passable door of the chosen room and never beside a Tesla gate; SCP-953 fully disguised as SCP-106 passes the same doors/glass (disguise lifecycle itself is Phase 2).
- [ ] Radio two ranges, effects, representative roles/abilities, warhead, decontamination, escape and respawn; test changed behaviours in 15.0 first.
- [ ] Server restart/reload, multi-client lifecycle, disabled CLR baseline and trusted plugin fixture if enabled; repeat affected cases on Linux when matching build exists.

Do not reopen previously accepted 14.2.9 cases unless changed or needed for a 15.0 acceptance scenario. Server tests and Oracle traces complement, not replace, these checks. Conversely client appearance does not replace strict server checks or the missing SCP-953 authoritative pose.

## Record template

| Case | Build / seed / TPS | Owner | Observer | Result / evidence |
|---|---|---|---|---|
| Example (not a result) | actual values | steps | steps | NOT TESTED |

Update this checklist and [STATUS](STATUS.md) after real owner testing. Historical detailed checklists and results are in the private documentation history archive; see [History](docs/HISTORY.md).
