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

## Verified local gate

Source `5a995d691197b640ed98625e3e6d7fe474c31ab9`, parent
`8cdd1fe4f340d58b40d382c4de411f44bd692ef2`. Host and example built in Release
with zero warnings/errors and only an empty local restore feed. The fresh Debug
Embedded CoreCLR/Session acceptance test passed **1/1**, 0 ignored (62 filtered),
`SLFORGE_MEDKIT_PULSE=ok`, 4.60 s including a real delayed owner pulse. The
five extracted inputs were read without modification and individually matched
the local unified data hashes.

The admitted stock use completed and consumed exactly once at 99 HP; the distinct
owner task then applied one +1 pulse. The test rejected a duplicated completion,
kept the ordinary ineligible use's +65, preserved cancellation without consumption,
and left the late, overlapping and custom-item cases vanilla. Prior callbacks
could not heal after either reload or same-role reassignment. No original client,
network server, full medical system or aggregate launch was tested. The frozen
SLRusted release candidate was not changed or rebuilt for this example.

| Local artifact | SHA-256 |
| --- | --- |
| `slrusted-813b90db4eeaca50.exe` | `B8F21F3B18C2AF6343828F2566371B95F74B23B910831975219B07C7BE622D0E` |
| `SLForge.InProcess.dll` | `7A2DF7ED0E2CF5C6C2480D1D9A272DC096D4D987478D48E56DD11827B1E60940` |
| `SLForge.SDK.dll` | `18D19B49358AE47FF60FAD109337CD7FD3A63D8B06C2EE798B47B1E300EE88F4` |
| `MedkitPulsePlugin.dll` | `EB5DC47F747646389B26FB62E86E3900FA86FD1504001B16B360837C649A72A4` |
