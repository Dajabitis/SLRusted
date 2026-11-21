# Item implementation status

This page tracks item mechanics for SCP:SL 14.2.9. Regenerate the local item and prefab metadata
with these extractor modes.

```text
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py <SCPSL_Data> data/world items
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py <SCPSL_Data> data/world identities
```

## Implemented mechanics

| Items | Behavior |
|---|---|
| Standard/custom keycards, Surface Access Pass | Serial, held permissions, drop/pickup; custom detail payloads, configured text/colors/printed serial/rank/wear and late-join synchronization. `givecard` creates configured cards. |
| COM-15/18/45, FSP-9, Crossvec, E-11-SR, AK, Logicer, FR-MG-0, A7 | Automatic action, attachments, magazine/chamber/action state, reload/unload, ADS state sync and hitscan damage. The held weapon applies its prefab's weight-based sprint and stamina modifiers where present. Magazine, chamber and attachments survive drop, collection by another player and late joining. |
| 9 mm, 5.56, 7.62, .44, 12 gauge ammo | Reserve synchronization, partial pickup, remaining box count, dropping and armor-dependent capacity. |
| Light/combat/heavy armor | Collection replaces the old vest, damage efficacy, wearable synchronization, ammo and category capacity. Excess items/ammo are dropped on capacity loss. Worn armor applies movement and stamina penalties, with SCP-1853 immunity. |
| Micro-HID | While held, caps movement at 5.4 m/s and multiplies sprint stamina cost by 1.30 using the extracted modules. Charge and fire modes remain pending. |
| Radio | Enable/range, idle and transmit battery drain, voice relay, transmitter position, state across owner changes, ground visuals and late-join snapshot. |
| Flashlight, lantern | Authorized held-item toggle and late-join synchronization. |
| Coin | Server-generated flip result and cooldown. |
| Medkit | Server-timed use/cancel, 65 HP healing capped at role maximum, single consumption, cures Burned. |
| Painkillers | Server-timed activation/cancel/consumption and asset-curve regeneration (50 HP over approximately 15 s), cures Concussed. |
| SCP-500 | Pickup/drop, server-timed activation/cancel/consumption, immediate 100 HP healing and asset-curve regeneration (100 HP over approximately 10 s), cures Burned, Concussed and Deafened. |
| Adrenaline | 40 AHP, full stamina, eight seconds of Invigorated and cures Concussed. |
| SCP-207 | Pickup/drop, server-timed consumption, 30 HP and full stamina on activation, four intensities with the extracted stack damage and movement multipliers, no sprint stamina cost, SCP-500 cure. Mixing it with Anti-SCP-207 disables the fresh drink and explodes the drinker after 1.05 s. |
| Anti-SCP-207 | Pickup/drop, server-timed consumption, the extracted stack healing at full or missing health and the growing persistent AHP process once full, speed penalty, SCP-500 cure. The damage modifier (death save, tesla immunity) and the `Vitality` override are not ported. |
| SCP-1576 | Pickup/drop, four-second use, 30 s transmission, receivers within 110 units of an active headset, effect intensity following the remaining time and a 120 s per-serial cooldown. |
| SCP-1853 | Danger stacks, the SCP-207 and Anti-SCP-207 conflicts, Poisoned damage and weapon, search and use modifiers. |
| SCP-268 | Timed use, Invisibility, a personal cooldown and forced holstering when the effect expires. |
| SCP-330 | Bowl, six-candy bag, individual or full-bag drops, partial transfers, server-timed eating, the standard color effects and `addcandy`. The third take applies SeveredHands. |
| SCP-1344 | Inspection, staged equipping, wearable and status synchronization, blindness decay, cancelable removal and SeveredEyes damage. |
| SCP-244a/b | Timed deployment, tipped-jar activation, chance-based HCZ spawn for SCP-244b, fog growth, room and door transfer, longer searches of deployed jars, and fog lingering after retrieval or blast destruction. Hypothermia accounts for exposure, temperature, damage, movement, searching and automatic firearm draw/reload/ADS speed. A timed Remote Admin effect can force exposure. |
| SCP-018 and SCP-2176 | Throws, contacts, activation and explosion or shatter. SCP-2176 also triggers flashes, local lockdown and Tesla overload. |
| HE and flashbang | Pin, weak/full throw, cancel, drop after pin pull, synchronized fuse and motion, blast cover, damage and timed effects. The blast also damages breakable windows (`_playerDamageOverDistance` with line-of-sight blockers) and damageable doors (`_doorDamageOverDistance`, no line-of-sight check). |

Search reservations, distance/role checks and cancellation apply to supported pickups.
Supported equipment keeps its serial when dropped on death or recovered after escape.

## Still unfinished

- Remaining grenade chain reactions, SCP-018's client physics-module switch, and specialized
  projectile mechanics for snowballs and coal.
- Revolver, shotgun, Particle Disruptor and SCP-127: the shared archetype plumbing, templates,
  per-serial state and command routing exist, but their fire/reload/effect handlers are empty.
  Those items can be given and collected, yet do not act.
- Micro HID, Jailbird, Marshmallow and SCP-1509: templates, state containers, melee helpers and
  message parsing exist; charge, attacks, effects and the Session integration are stubs.
- SCP-244 door animation thresholds, Hypothermia recoil and inaccuracy modifiers, Hume Shield role-specific regeneration
  suppression and forced exposure. The server currently attenuates fog by distance and height and
  checks for obstructing doors across rooms.
- SCP-1853 danger sources for `CardiacArrest` and `RageTarget`, plus darkness and fog in its
  visibility check.
- Anti-SCP-207's damage modifier (the death save and tesla immunity) and the `Vitality`
  movement override.
- Black candy's teleport outcome and seasonal candy behaviors.
- Remaining status effects and cures, and wearable combinations beyond armor.
- Ordinary pickup physics, dynamic item spawns (SCP-079 cameras, pocket escapes), search latency
  compensation and final verification in the official graphical client with multiple players.

## Verification

`cargo test --workspace --no-fail-fast` covers item transfers, ammo conservation, armor swaps,
medicine timers and role resets. `special_items` exercises SCP-330 and SCP-244, and
`client_messages` covers the SCP-1344 status protocol, equipping and removal. Grenade tests
check throws, fuses, cover and friendly fire against the extracted settings. Tests requiring
extracted assets or oracle fixtures skip when those files are absent. Graphical client testing
of appearance, animations and sounds remains open.
