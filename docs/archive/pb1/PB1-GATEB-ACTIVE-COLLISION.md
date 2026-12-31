# Gate B: authored active-phase collision candidate

This Alpha5 QA-fix branch uses the existing diagonal chamber's owner-thread
sequence and the authored Cargo Elevator graph. It does not change chamber
root travel, floor choices, Mirror replication, or any other elevator.

- The native disabled Animator is advanced by the active 0.02 s fixed clock.
  Advance the previously latched inputs before the next map Update; a change
  in sequence or an active UpdateMovement frame reloads the 75-step budget.
  A departure exit crossing retains the within-step remainder. A fresh
  arrival blend begins at its own phase zero, not the outgoing clip's phase.
- At rest the branch starts at its existing selected floor's native settled
  pose. After the root is positioned, apply one body-local affine per
  animated ancestor to both query and Rapier colliders. Derive Trim from
  the unique original convex Platform mesh affine and the authored Platform
  local transform. The Safety ancestor is composed under Platform; the
  original Bridge_safety box retains its own authored transform and shape
  under Safety. No double application or inner-door-progress proxy.
- Require the exact Gate B original solid mesh and box identity. A missing,
  duplicated, non-rigid, or unmatched Rapier landmark does not replace the
  previous collider placement. No new child net object or second collider.

## Exact active-clock evidence

The offline numeric replay consumes only the fixed-time increments and
latched sequence/destination after one observed settled initialization. It
does not copy any subsequent captured pose or phase into the controller.

- V1: two normal directions, 1,666 subsequent samples, 1,389 derived fixed
  updates, all 40 blends, no clip discrepancies. Max Platform/Safety angle
  errors 0.00004449° / 0.00003394°, max observed clip-weight error 0.00000180.
- Independent V2 active direction: 832 subsequent samples, 693 derived fixed
  updates, 19 blends, no clip discrepancies. Max incoming phase error
  0.000000033. The idle-truncated V2 return is excluded.
- Short-arc normalized interpolation and spherical interpolation are
  indistinguishable for this measured rig. Use the deterministic former
  for geometry; this does not assert Unity's generic mixer implementation.

The pinned source/JSON are in the private V2 capture scratch. The new
ignored Rust selectors are separate: active-clock replay through the
actual controller, and the ordinary in-memory Session route through both
collision worlds with the authored data. Do not equate either to an
original-client passenger or idle-speed acceptance. No new native session
was needed to derive this candidate.
