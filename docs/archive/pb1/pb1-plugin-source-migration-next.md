# PB1 plugin source migration: next narrow SDK gap

Source baseline: `718c0e21`. This is a static migration matrix, not a
claim that either owner plugin runs on SLForge or that these examples
passed on this exact revision. ABI22 is unchanged.

| Local evidence | Existing route | Do not assume |
| --- | --- | --- |
| [EXILED WelcomeAndCare](../../../slforge/compatibility/exiled-v1/README.md): Joined, Broadcast, AddItem, Hurting; LabAPI Joined/Hurting references | Managed source adapter for join, targeted banner, living-only medkit and amount/cancel policy | Joined is not authenticated/verified; LabAPI mutable DamageHandlerBase is not this SDK's amount view; no drop-in assembly. |
| [AnacondaFullRP medicine](../slforge/SLFORGE-MEDKIT-START-ADMISSION.md), [MedkitPulse](../../../slforge/examples/MedkitPulsePlugin/README.md) and [MedkitRefill](../../../slforge/examples/MedkitRefillPlugin/README.md) | Separate stock start admission, HP-only pulse and inventory-refill examples | Start admission is explicitly Rust only; no complete dose, injury or hint framework. |
| CustomEffectsAndItems BasePlayerSkin: role/leave lifecycle, SuitBinder: ProjectMER/Mirror, as recorded in the [reference notes](../../../slforge/compatibility/exiled-v1/README.md#evidence-not-redistributed-dependencies) | Managed role notifications and generation-owned [scene props](../../../slforge/examples/OwnedScenePropPlugin/README.md); small [lighting port](../../../slforge/examples/FireLightPlugin/STATIONARY-PUDDLE.md) for a separate behavior | Role/leave handling does not import a schematic, Unity component, player-skin hierarchy or animation. Re-express cleanup by generation. |
| [RoundHooks](../../SLFORGE-SDK-V10.md#projects-and-installation): events, command and periodic owner action | Scoped subscriptions and owner scheduling for copied event data | Owner scheduling has its own execution order. Avoid synchronous waits on its queue. |

## Next: typed Rust role assignment

Managed `Player.TrySetRole` and `Role.TrySet` already use
`GameplayApiV1.set_role`. That entry point resolves the exact player
handle and invokes `Session::plugin_set_role`
(`crates/slrusted/src/slforge/gameplay.rs`,
`crates/sl-game/src/session/admin.rs`). Rust's public
`slforge_sdk::Player` presently offers a role read, but not the same
trusted assignment call. Expose one owner-scoped Rust setter through
that Session method, reusing `Player::check` and the existing role
lifecycle. Use a typed flags value matching None/Inventory/Spawnpoint/
Intro/All (0/1/2/4/0xff). Do not write the role field directly, edit ABI22,
add another managed setter, or promise legacy pre-change veto, custom
roles, or skin semantics. The measurable increment is one existing
managed capability callable through the typed Rust SDK with zero new
ABI slots and no direct state writes in a port.

Required focused evidence before adoption:

1. In a strict PB1 fixture, assign an available different role to a
   current player. Verify authoritative role and one role-change
   observation, plus the owner's wire flag byte and material flag
   behavior (e.g. inventory assignment), not just a successful return.
2. Exercise None, a combined known subset, and All as distinct flag
   values. Verify that unavailable/unsupported roles do not change the
   current role or send another transition.
3. Reconnect with a new incarnation; using the old handle must report
   stale and leave the replacement role untouched. Only the fresh
   handle can commit the next transition.
4. Existing managed role-mapping tests remain the reference for flags;
   no managed changes or extra full build are required by the proposal.
   A fixture inspecting in-memory Mirror output is not client QA.
