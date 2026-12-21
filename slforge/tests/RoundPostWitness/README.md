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
