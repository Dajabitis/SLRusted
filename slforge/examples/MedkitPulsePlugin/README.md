# Medkit pulse example

This standalone SDK example adapts a single HP-only case from the AnacondaFullRP
medical handling studied at 85bede89: after successful treatment of an eligible
injury-free patient, wait three seconds and apply one clamped +1 HP pulse.
It does not include or read the original plugin.

Opt in to the demo with the player command `medkit-pulse` when you are alive
and missing at most 1 HP. An operator should only use this isolated example to
exercise the no-limb-treatment subcase. The sample has no injury repository and
does not infer injury status from HP. Only one current life can hold this tiny
sample lease. A lease expires after 20 seconds; when it is cleared or expires,
unclaimed stock item uses stay vanilla.

- Start records the selected serial plus the exact life. The next safe owner
  drain validates eligibility again; if admission is too late, the use is vanilla.
- The policy suppresses only the native payload of that exact ordinary Medkit.
  It cannot cancel item use or modify health. A copied completed event proves
  the serial and life, including a check that it is not a custom item. Completion
  starts just one real 3-second `RunOnce`.
- The pulse executes only in the safe owner context, against the same live life,
  at still-at-most-1-HP deficit. Cancellation, unload or role change drops old
  work; if the life/HP ceases to be eligible after suppression, nothing is added.
  The native item is always consumed according to the game's normal completion,
  never consumed a second time and never regranted by this demo.

The real source also has pre-use refusals, injury and blood subsystems, custom
hints, longer treatment, and multi-use items. Those features are **not** ported.
This sample does not replicate the old global suppression of all Medkit-looking
objects. Stock items that were not admitted and custom Medkit-looking items
keep their existing effects. Other medicines are not handled.

With the matching local host/SDK and fixture data, use the opt-in CoreCLR
validation command in `slforge/tests/run-medkit-pulse.ps1`. No stock client or
running network server is needed.
