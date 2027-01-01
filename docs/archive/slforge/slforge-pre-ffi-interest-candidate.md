# Candidate: one monotonic pre-FFI interest gate

**Status: source decision only, not selected or verified.** Documentation base
`f1208930` contains the pickup migration sources. The separate `f1d40b75`
BeforeDamage composition is also source-only. First prove that route against
Named; consider this optimization for **BeforeDamage only** after that proof.
This is not a request to change startup defaults, the Loader or any release.

## Optional, typed capability

Add one optional typed Cdecl **Services** tail at offset 24 (32 bytes on the
existing little-endian x64 ABI). Candidate signature:
`SetBeforeDamageInterest(owner, operation) -> status`, with exactly
`Arm`, `Mark` and `ForceOpen`. Names and status values are not frozen.
Use one canonical wire declaration if selected. Do not change Events, the
24-byte Services prefix, V1 `SetEventInterestWord` (which accepts only the
Healed bit), or the sealed-empty roster proof. The capability is an in-bounds
non-null pointer bound to this installed owner, not inferred from output
capacity or absence of a bit. Older and unnegotiated pairs dispatch normally
when they have the decision route.

Native keeps one atomic state per owner for this event:

| State | Managed bridge behavior |
| --- | --- |
| Unarmed (initial) | Dispatch. |
| ArmedZero | May skip this owner’s managed crossing only. |
| OpenForLife | Dispatch. A successful Mark or ForceOpen never clears it. |
| Closing | Normal owner retirement closes admission; this is not a zero-interest proof. |

Arm is owner-thread-only, after settled installed startup, cost binding, and
proof that every admitted generation (including future activations) uses the
guard below. Arm is a compare-exchange from Unarmed only; an earlier or racing
Mark wins. Mark/ForceOpen can set OpenForLife from Unarmed or ArmedZero
even during activation; repeating them after OpenForLife is harmless. Never infer zero from an unready or
partially rolled-back owner. The route reads the owner’s atomic state without
a lookup lock, reverse call or new poll. Native game logic and other native
subscribers are unchanged.

## Managed preparation and acknowledgments

1. **Before enabling and publishing a generation**, install its guard in
   ManagedNotificationSession after construction and before OnEnabled. Install
   and replay constructor-time registrations under the same SDK channel gate;
   a concurrent registration is wholly
   before or after installation. The constructor’s private registrations
   are not an admitted roster. Mark inherited real `OnBeforeDamage` overrides
   before roster publication, using the same cached virtual delegate as
   delivery. A hidden method is not an override.
2. **Before publishing a registration** in an armed or potentially armable
   owner, Mark the exact owner and event and require a positive acknowledgment
   before visible snapshot/sequence mutation or return of the token. Both
   `Events.BeforeDamage` and `Events.Player.Hurting` use the same staged
   channel. `DamageInterestChanged`/ordinary `onChanged` runs after publication
   and cannot enforce this ordering. A Mark before snapshot publication may
   cause an extra crossing, never a missed admitted callback.
3. **On rejection or uncertainty**, continue only with an acknowledged
   ForceOpen for the same owner. Otherwise leave the registration unpublished
   and report failure; failed constructor replay/virtual qualification must
   not activate the generation. Do not defer to a dirty flag or retry through
   the Named route. After first interest, disposal, failed enable and unload
   cannot re-arm this owner. Detach the guard only after the channel is stopped.

The guard captures the bound callback and exact opaque owner ID immutably;
workers do not read mutable fields of GameEventInterest. Worker Mark uses a
synchronized **interest-only** lookup for that non-reused ID, not the TLS-only
V1 setter; it grants no access to the owner-thread game API. It completes
without invoking managed code. Release native registry locks before any
managed shutdown callback. The fast path stores no mutable payload and
performs no new per-event or per-tick FFI operation.

## Stop, phases and required evidence

Close new marks and event admission without waiting on the admitted callback
that requested retirement. Expire the scoped Rust subscription and drain
before releasing the owner. Keep its exact native records alive on Busy or
error. In particular V1 Healed publication must still work during
`StopGameHost` → `Interest.Flush` → `StopAll` and retirement retries. Only
acknowledged retirement under the existing Stop contract allows revocation
and removal of the token; late marks cannot affect a successor. No separate
stop export, second owner or second lifetime token.

ShotFired is a later, separate informational candidate. [The queued producer](../../../crates/sl-game/src/session/firearms.rs)
emits once for each committed `Effect::Shot` from the saved item and owner,
after ammo is spent and before hit registration. It is not ADS, DryFired or a
hit count. [Admin force attachments](../../../crates/sl-game/src/admin/commands/gameplay.rs)
can also drain this outbox outside the normal gameplay interest poll. A
scheme that only discovers listeners at the next tick therefore cannot
prove coverage of every shot source. Leave that producer and attribution
unchanged; require pickup parity before extending the rollout.

Before selecting the gate, require exact old/new-prefix controls, worker
mark versus arm/dispatch (an event before any flush) and stop/restart races,
inherited/hidden virtuals, constructor replay, forced-open/rejected
registration with retry, and failed-stop
retry with V1 intact. Run approved Named versus installed Greenfield replay
of the same committed stimulus and compare payload/decisions, callbacks,
lifetime and per-plugin cost; count actual managed crossings separately for
empty, loaded-idle, first-interest and disposed-after-interest rosters.
Monotonic interest does not promise zero crossings after the last handler
leaves. No tests or benchmarks were run for this note.

Keep `HostDamage`, `HostShotFired` and their Named bindings while any
supported startup requires them. [Removal requires verified parity, an
approved cutover and no supported legacy dependency](slforge-event-rollout.md).
