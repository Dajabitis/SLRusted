# Item implementation status

Target: SCP:SL 14.2.9. This is a partial implementation, not full item parity.
The server uses locally extracted item metadata; regenerate it with:

```text
tools/asset-extract/.venv/Scripts/python tools/asset-extract/extract.py <SCPSL_Data> data/world items
```

## Implemented mechanics

| Items | Behavior |
|---|---|
| Standard/custom keycards, Surface Access Pass | Serial, held permissions, drop/pickup; custom detail payloads, configured text/colors/printed serial/rank/wear and late-join synchronization. `givecard` creates configured cards. |
| COM-15/18/45, FSP-9, Crossvec, E-11-SR, AK, Logicer, FR-MG-0, A7 | Automatic action, attachments, magazine/chamber/action state, reload/unload, hitscan damage. State survives drop, collection by another player and late joining. |
| 9 mm, 5.56, 7.62, .44, 12 gauge ammo | Reserve synchronization, partial pickup, remaining box count, dropping and armor-dependent capacity. |
| Light/combat/heavy armor | Collection replaces the old vest, damage efficacy, wearable synchronization, ammo and category capacity. Excess items/ammo are dropped on capacity loss. Movement/stamina penalties are not ported. |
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
| HE and flashbang | Pin, weak/full throw, cancel, drop after pin pull, synchronized fuse and motion, blast cover, damage and timed effects. The blast also damages breakable windows (`_playerDamageOverDistance` with line-of-sight blockers) and damageable doors (`_doorDamageOverDistance`, no line-of-sight check). |

Search reservations, distance/role checks and cancellation apply to supported pickups.
Supported equipment keeps its serial when dropped on death or recovered after escape.

## Still unfinished

- Explosion pickups, projectiles (IExplosionTrigger) and rigidbody pushes; windows only take
  bullet and blast damage (no SCP-018/Disruptor-specific paths yet), and doors have no
  administrative repair.
- Full rigidbody contacts and chain reactions for grenades, and specialized projectile
  mechanics for SCP-018, SCP-2176, snowballs and coal. SCP-018/SCP-2176 have templates, states
  and message hashes but no flight, collision, detonation or shatter logic.
- Revolver, shotgun, Particle Disruptor and SCP-127: the shared archetype plumbing, templates,
  per-serial state and command routing exist, but their fire/reload/effect handlers are empty.
  Those items can be given and collected, yet do not act.
- Micro HID, Jailbird, Marshmallow and SCP-1509: templates, state containers, melee helpers and
  message parsing exist; charge, attacks, effects and the Session integration are stubs.
- SCP-268, SCP-244, SCP-1344 and SCP-021-J use and cooldowns. Their `Invisible` and `Scp1344`
  effects exist and the voice visibility check honours them, but the items do not apply them.
- SCP-1853 danger stacks, `Poisoned`, the SCP-207 conflict and its weapon/search/use modifiers;
  only the effect itself and the heavy-item penalty immunity are in place.
- Breakable windows: status SyncVar and collider groups are implemented, nothing damages them yet.
- Anti-SCP-207's damage modifier (the death save and tesla immunity) and the `Vitality`
  movement override.
- SCP-330 candy state, selection and candy effects; seasonal/special/debug item behaviors.
- Remaining status effects and cures, wearable combinations beyond armor,
  armor movement/stamina modifiers.
- Ordinary pickup physics, dynamic item spawns (SCP-079 cameras, pocket escapes), search latency
  compensation and final verification in the official graphical client with multiple players.

## Verification

`cargo test --workspace --no-fail-fast` includes regression tests for item transfers,
ammo conservation/armor swaps and medicine timing, cancellation, healing, consumption,
regeneration and role resets. Grenade tests check the throw protocol, fuses, cover and
friendly fire against the extracted grenade settings. Tests requiring extracted assets or oracle/harness fixtures
self-skip if those files are absent. Passing automated checks does not replace graphical
client testing of appearance, animations and sounds.
