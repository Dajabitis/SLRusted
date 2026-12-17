# Gate B Animator v2 observation (source only)

GateBAnimatorObservation.cs defines the serialization only. The companion
tools/oracle-plugin/patches/gate-b-animation-v2.patch is intentionally **not
applied** to GateBAnimationProbe.cs. The interrupted owner's existing
time-bounded readiness wait is still an unrelated, unstaged three-line edit.

If separately authorized for a future capture, first verify the patch
against the working probe with git apply --check. It is designed to add its
own changes without editing that wait or changing how the two trips are
requested. The v2 format and filename are distinct from the original
sloracle-gate-b-animation-v1 / gate-b-animation-v1.json. Capture into a new
private output directory; keep the original two-ride trace unchanged.

V2 retains trip, frame, NetworkTime, fixedTime, deltaTime, floor/sequence,
clip names and weights, the four transforms, and collider status. Its
monotonic sample_index spans both trips. An animator_observation object
adds the following from the same existing observer resume:

- current and (when transitioning) next state: full path hash, normalized
  time, length, speed, and speed multiplier. No next state is fabricated
  outside the transition: next and transition_state are JSON null.
- transition_state: full path hash, raw normalized progress, duration and
  its reported unit, and AnyState marker. The reported progress is not a
  replacement for the existing observed clip weights.
- update mode, enabled flag and Animator speed, and the sampled Unity
  fixed time (double), fixed delta and inFixedTimeStep. Nonfinite numeric
  properties are explicitly null.

The sample point is a coroutine resume after MEC WaitForOneFrame. Frame
count, physics-time values and update mode are observations; they do not
establish which native Animator.Update call produced the transforms, the
number/order of manually stepped evaluations, or whether the physics world
had sampled their collider poses. In particular, an AnimatorUpdateMode
setting is not a timing guarantee for a disabled manually updated Animator.
Correlate the existing root/Platform/Safety/Bridge transforms, state phase
and blend weights first. A future authoritative physics alignment would
need a phase witness before/after the actual native evaluation and fixed
physics step, not a reconstruction from wall time or frame sequence.

Official API references:
- [Animator state information](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/AnimatorStateInfo.html)
- [Animator transition information](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/AnimatorTransitionInfo.html)
- [Unity Time API](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Time.html)
- [Manual Animator.Update](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Animator.Update.html)

No second trace, server/client launch, plugin build, or collider wiring is
part of this change. The 1,667-frame v1 capture is still the evidence
referenced by the separate native clip-sampling checkpoint.
