# Jailbird and Micro-HID value projection: source-only

The four value paths prepare #66 JailbirdAttacked, #67 JailbirdExploded,
#72 MicroHidExploded and #73 MicroHidWindDown on exact shared 173d.
This change does not add a C layout, callback, route registration, public API,
feature switch, wire slot, native/managed startup change or production test
credit. Named reference candidates remain independent and unchanged:
Jailbird a11d4538 and Micro-HID 5319c9d1. Neither was run by this package.

## Acceptance and source of truth

All four copy the current native fact's signed player ID, NetId, connection
and incarnation into the existing PlayerIdentityV1. Connection zero, partial
NetId/incarnation and serial zero are accepted as passive unprivileged data,
as in Named. Negative connections and serials above ushort.MaxValue are
refused. The existing Greenfield Reserved field must be zero; Named has no
analogous actor-reserved field. Never resolve a live Player or item from this
data and do not infer missing identity fields. No resolver or world accessor is
used by these leaves.

| Event | Value shape beyond actor + serial | Named raw reference and provenance |
| --- | --- | --- |
| #66 JailbirdAttacked | two independent Boolean fields, finite nonnegative f32 damage | Named raw Charged and HitPlayer must independently be 0/1. Neither bit dictates a new validation rule for the other or for damage. No float normalization or narrowing. |
| #67 JailbirdExploded | no further field | Named generic item message had to be Jailbird. This dedicated typed value has no configurable item discriminator or custom pointer. |
| #72 MicroHidExploded | no further field | Named generic item message had to be MicroHid. Dedicated typed value is not interchangeable with #67. |
| #73 MicroHidWindDown | finite f32 readiness in closed [0,1] | Named repurposed Damage plus fixed Charged=0/HitPlayer=1; this dedicated readiness value avoids unrelated flag/field aliases. |

Source: Named EntryPoint.cs guards, production.rs adapters, existing SDK
ItemEvents.cs constructors and the stock Session producers in jailbird.rs,
microhid.rs and admin.rs. These value leaves do not implement a wire
discriminator, change Named raw limits, allocate a new mask or enforce
current living-state access. The old Named word-zero interest masks for
#66/#67/#72/#73 are bits 52/53/58/59 and are not Greenfield bit assignments.
At eventual integration, use the existing typed subscription facts and
the accepted owner-generation mask/provider machinery; do not copy the
legacy bit numbers into a new table or infer exact crossings from costs.

Jailbird stock ordered #66 then #67 is preserved by the same Session owner
FIFO. The phase fixture separately distinguishes actual HE effect/damage,
post-blast expiry, stale serial and post-Stop native-only continuation; no
implication about client rendering or callback relation to all blast side
effects. For Micro-HID preserve full/fractional wind-down readiness as copied;
lethal overcharge is #72 with the spectator incarnation observed at drain,
not the old life and not an extra #73. Do not recompute the identity from a
later player or replace it with a just-observed attacker. Existing independent
activation, reload/retirement and owner tests stay separate from the pure
projection boundary.

## Composition after explicit coordinator authorization

Root owns schema/generated tables, native/managed startup and driver registration.
Only after the exact preceding offers and an explicit reservation, register
the new native module and the managed cold VerifyItemPostPayloads method;
these leaves deliberately have no hub or Program registration. Have generated
ingress pass primitive fields to the dedicated Try methods after validating
the existing owner/admission context. For valid values use standard lazy
GameNotifications delivery (static factory, eager=false, existing typed
Has/Dispatch methods with labels jailbird_attacked, jailbird_exploded,
microhid_exploded, microhid_wind_down). Invalid values return InvalidInput with
no callback/cost; retired owner, unsupported offer and lease failures remain
the existing distinct outcomes. No direct SDK plugin dispatch from value leaves,
extra queue, callbacks into Session, or per-event app/environment lookup.

Before acceptance compare old prefixes and sealed offer refusal plus Stop ACK;
require exact generated layouts, separate active/idle/actual-off and native
post-stop runs on Windows/Linux with installed current plugins and stock facts.
Use distinct positive and malformed boundary controls, not a null-only reject.
Named idle/disposed/native-only controls are not proof of actual Greenfield
off or zero crossings. Exact test/cost and original-client/performance gates
still apply. No unstated slot, flag, run or build is granted here.
