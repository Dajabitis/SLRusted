# SLForge NextGen — integration plan (damage slice)

The runtime under `slforge/nextgen` is intentionally standalone in this increment. This plan describes the smallest safe bridge to the PB2 host once a build/test window exists. Until that bridge is implemented and tested, the slice is a **package-level vertical slice**, not an in-game damage path. This distinction is part of acceptance.

## What exists now

- Contract generation and identity validation (C# + Rust).
- C# and Rust damage models/pipelines with owner-thread guard, pre-handler staging, cancellation, validation, revision precondition, commit abstraction, immutable post event and typed results.
- Generation-owned subscriptions/leases, round epochs, deterministic game clock, command envelope/idempotency primitives.
- Zero-dependency tests, golden identity, static validator.

## What is deliberately not wired

The existing host remains the authority for:

- `PlayerNotifications.BeforeDamage` (`slforge/greenfield/SLForge.Host.Game/Events/Player/PlayerNotifications.cs`);
- `BeforeDamageIngress` (`slforge/greenfield/SLForge.Host.Game/Events/Player/BeforeDamageIngress.cs`);
- dispatch and staged rollback in `slforge/SLForge.SDK/Events/Internal/EventChannel.cs`;
- ALC generation retirement and owner-thread admission.

The NextGen runtime currently has no reference to `SLForge.SDK`, `SLForge.Host.*` or Unity types. That is deliberate: it must compile and be testable in isolation, and it must not fork or replace the live dispatch path before a build can prove compatibility.

## Bridge design (next increment)

1. **Build gate.** Run Q-02..Q-05 in `BUILD-QUEUE.md` on the isolated worktree. Resolve compile/test failures before touching the host.
2. **Entity identity evidence.** Confirm existing ingress supplies victim incarnation/generation and player identity. A NextGen bridge needs `EntityId`, incarnation/generation and a revision on every action.
3. **Revision sidecar.** PB2 has identity but not a universal state revision (research ADR-004/005). Add an additive per-entity revision tracker in the bridge, bumped on lifecycle (spawn/despawn/respawn) and on committed health mutations. It must not live in the Rust core until the semantics are proven.
4. **Atomic commit adapter.** Implement `IDamageWorld` so that `Read` maps the current owner-thread entity and `TryApplyDamage` performs the actual native health change under the same compare-and-swap rules (generation, revision, round epoch, alive). The adapter must call the existing native path, not duplicate its damage formulas.
5. **Single dispatch point.** Route `BeforeDamageIngress` through one owner: either the existing SDK pipeline or the NextGen pipeline, never both. Start behind an opt-in NextGen capability flag and compare results. Existing `PlayerNotifications.BeforeDamage` remains the fallback.
6. **Post delivery.** Emit `AfterDamage` only after the native commit succeeds; pass a detached, immutable snapshot. If the old host requires notifications on another path, ensure it does not duplicate the post event.
7. **Unload and round changes.** The host's generation/round lifecycle must call the generation's deactivate/revoke path. Existing generation leases must not be bypassed.
8. **Rollback.** If any invariant fails, disable the bridge cap and keep the old path. No ABI change should be required for the first bridge.

## Acceptance for the bridge (not met by this increment)

- Build and tests pass in the PB2 toolchain.
- A live game action shows exactly one pre dispatch, zero world writes on veto, one post event after a real commit.
- Plugin unload during dispatch prevents later handlers; in-flight native mutation is either finished before unload or rejected by revision/commit checks.
- Round rollover rejects deferred damage from the prior round.
- Existing SDK event consumers see no behavior change when the NextGen cap is off.

Without a build/test window, none of these can be claimed. They are tracked in the backlog and must be verified by the independent reviewer after Q-02..Q-05.
