# Round lifecycle post-notification parity

Source-only isolated candidate. Run separate Named, Greenfield with the cohort,
and Greenfield off cases against one exact normal server and unchanged witness
compiled using its exact SDK via SLForgeSdkPath. Stage only the fixture DLL and
plugin.json under an otherwise empty plugin-root direct child.

Run smoke integration selector installed_round_post_events_keep_successful_rebuild_order
(exact, ignored, nocapture), using the Cargo compiler-artifact for the CLI baked
into that exact smoke binary. Set SLRUSTED_TEST_DATA, SLFORGE_ROUND_POST_HOST,
SLFORGE_ROUND_POST_PLUGINS, SLFORGE_NETHOST, SLFORGE_ROUND_POST_LOG,
SLFORGE_ROUND_POST_SERVER_LOG, SLFORGE_ROUND_POST_CASE=named|green|green-off.
Use fresh absolute log paths and an isolated TEMP/TMP/TMPDIR per case.
Set SLFORGE_PRIVATE_ROUND_COHORT=1 only in the green case; leave Generator,
Facility and BeforeDamage flags off. Keep raw exits, config, assets and complete
matching runtime/SDK/plugin hashes; the helper starts only offline 127.0.0.1
with Central listing and refresh disabled. Run only after root slots the owner.

This reuses the real stock protocol smoke sequence: two scenes, one surviving
connection, fresh local identities, one true role-spawn and first finish winner,
complete normal replacement and second-start proof. Active arms expect exactly
one typed row each for 29(1), 30(1), 63(no payload), 29(1). Off still validates
same protocol/control but has no managed event rows. The paired test does not
prove request-only or failed-build silence or exact per-generation costs. The
existing Session native pre-lobby order witness is separate; keep its selectors
and qualify installed failure separately. No forced callback/bus injection.

## Named round restart request, #62

Two separate local cases reuse the exact same loopback smoke selector above:
`SLFORGE_ROUND_POST_CASE=named-request-auto` or `named-request-admin`. Copy
`request-plugin.json` to `plugin.json` beside the pinned RoundPostWitness DLL
in the empty test plugin root. Keep Greenfield flags off. Auto uses the actual
one-player round end and restart timer; admin sends the actual local
`roundrestart` operator command exactly once before a round begins. Both
require two fully built scenes on one offline loopback connection with fresh
local player NetIds, one request (automatic `1` or admin `0`), one subsequent
`RoundRestarted`, the exact typed ordering, and one nonrejected/non-dropped
request cost. Setup/offline control is the same as the standard round suite.
These cases do not assert failed-build silence, Greenfield support, or original
client verification.

## Dedicated #63 enabled active/idle pair

Reuse the same installed smoke selector and exact baked ordinary server
on a new pinned candidate. Run two separately isolated cases,
`SLFORGE_ROUND_POST_CASE=green-restart-active` with `plugin.json`
and `green-restart-idle` with `round-restarted-idle.json` renamed to
`plugin.json`. Both build the same current SDK2 witness binary and
enable only `SLFORGE_PRIVATE_ROUND_COHORT=1`; leave the separate Round
Observations flag and other cohorts off. No old package or SDK substitution.

Both cases exercise the normal same-peer round restart with two actual
completed scenes, one round end, and live #29 and #30 callback controls.
The idle manifest alone disables the #63 subscription. After the second
typed #29, the fixture requests `slforge costs` and requires two #29 and
one #30 charges for the witness. It checks exactly one active #63 callback
and charge, or no idle #63 callback or charge row. These are witness
charges, not a process-wide or FFI call counter. The separate `green-off`
arm does not sample costs, and `green-request-idle` is idle for #62, not #63.
Neither is a substitute for this pair.

Preserve raw scoped logs, pinned native/managed artifacts, case flags and
normal exit. Windows and Linux execution require separate coordinator
admission; this test-only change carries no runtime or route-count claim.
