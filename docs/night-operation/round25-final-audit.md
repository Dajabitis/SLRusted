# Round 2.5 final audit

The architecture checkpoint is `2e91960` on `checkpoint/round25-runtime`.
The merge `8d8811a` has `2e91960` and `2d5c27e` as parents. Git merged all paths
without conflicts. The wall and simulation schedulers and the Mirror send loop had no
changes on the gameplay side. The merged Session still consumes the per-frame physics
deadline immediately before Rapier, and FPC history still reserves only for target entries
and invalidates on disconnect and role transitions.

## Source and asset checks

- `Scp096MovementModule.UpdateSpeedAndOverrides` installs a forward override for the local
  client during Charging. The dedicated server receives that motion through the remote FPC motor.
  Applying the local input lock to the remote motor suppressed the charge after its grace
  period. Charging now keeps the normal remote motor validation at charge speed.
- `Scp096PrygateAbility.ServerProcessCmd` validates and operates the gate, then publishes
  the RPC. The local or host RPC path supplies the target gate. This port retains the explicit
  server-side pry state and gate hit window introduced by the gameplay branch to support the
  integrated sequence without a host. That choice can differ from a headless reference server
  and remains on the comparative client checklist. Gate snapshot allocations are reused.
- `ScpAttackAbilityBase.ClientProcessRpc` invokes the claw's `OnAttacked` callback. The
  dedicated server does not run that callback. The integrated cloud keeps the authoritative
  `LandHit` pause and attacker-specific pause. Its affected set follows current occupants.
- `Scp939AmnesticCloudInstance.ServerUpdateSpawning` retires an attempt when its role is
  pooled. A placed `TemporaryHazard` retains its own lifetime. Fading identities stay
  in the world under their original net id when their owner changes role, dies, disconnects
  or starts another attempt. The hazard and fade advance on simulation time.
- `Scp106PocketItemManager.OnAdded` classifies newly registered pickups. The periodic loop
  only checks tracked objects. Roof selection uses a fixed 64-entry buffer and the existing
  physics queries. Rarity is derived from `ItemTierFlags` and the warning uses the extracted
  message identity and RelativePosition. Return velocity remains an approximation.
- `BreakableWindow` uses its serialized HP and protection flag. Facility collision loading
  groups Glass instances by their network identity so blink overlap and collider disable
  reach the physical pane. Windows keep the existing immediate server collision registration.

The merged extractor was run in an isolated output directory against the local 14.2.9
dedicated-server data. Fresh `identities.json`, `roles.json` and `elevators.json` matched
the supervisor's files byte for byte. The output includes the extracted PryableDoor masks
and durations and BreakableWindow HP values 5, 10, 20, 45 and 120. Regenerate
`data/world/identities.json` in any checkout that predates the PryableDoor fields.

[Official-client checklist](../../CLIENT_QA_REQUIRED.md)
