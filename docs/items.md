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
| Radio | Enable/range, idle battery drain, state across owner changes, ground visuals, late-join snapshot. Voice and transmit drain are missing. |
| Flashlight, lantern | Authorized held-item toggle and late-join synchronization. |
| Coin | Server-generated flip result and cooldown. |
| Medkit | Server-timed use/cancel, 65 HP healing capped at role maximum, single consumption. Debuff cures are missing. |
| Painkillers | Server-timed activation/cancel/consumption and asset-curve regeneration (50 HP over approximately 15 s). Debuff cures are missing. |
| SCP-500 | Pickup/drop, server-timed activation/cancel/consumption, immediate 100 HP healing and asset-curve regeneration (100 HP over approximately 10 s). Debuff cures are missing. |

Search reservations, distance/role checks and cancellation apply to supported pickups.
Ordinary grenade/medical inventory entries may be collected and dropped before their use
mechanics are implemented; possession alone does not mean an item works.

## Still unfinished

- HE/flashbang use: pin/pull/throw protocol, projectile physics, fuse/explosion, damage,
  line of sight and flash/deafen effects. SCP-018, SCP-2176, snowballs and coal also need
  their specialized projectile/effect logic.
- Revolver, shotgun, Particle Disruptor and SCP-127 action/ammo/hitreg/state machines.
- Micro HID, Jailbird, Marshmallow and SCP-1509 charge, attacks, effects and network state.
- Adrenaline's Invigorated effect (its 40 AHP works); SCP-207/Anti-SCP-207, SCP-268, SCP-1853,
  SCP-1576, SCP-244, SCP-1344 and SCP-021-J use, cooldowns and effects.
- SCP-330 candy state, selection and candy effects; seasonal/special/debug item behaviors.
- A shared status-effect engine, medical cures, wearable combinations beyond armor,
  armor movement/stamina modifiers, radio voice/transmit drain.
- Moving/thrown pickup physics, dynamic item spawns (SCP-079 cameras, pocket escapes), search latency
  compensation and final verification in the official graphical client with multiple players.

## Verification

`cargo test --workspace --no-fail-fast` includes regression tests for item transfers,
ammo conservation/armor swaps and medicine timing, cancellation, healing, consumption,
regeneration and role resets. Tests requiring extracted assets or oracle/harness fixtures
self-skip if those files are absent. Passing automated checks does not replace graphical
client testing of appearance, animations and sounds.
