# Core CI (native, fixture-free tier)

This is an independently runnable Windows/Linux check, not a substitute for the default workspace
test job, the full-inventory coverage validator, or product acceptance with original PB2 data.
The checked-in catalog gives a reviewed disposition to known cases. Mixed targets separately pin
the count and SHA-256 of all remaining declaration and ignored-name sets, without treating them
as fixture-dependent. The report shows their count under HOLD.
A new test, missing test, duplicate, new ignore, unknown listing line or ambiguous Cargo target
fails instead of being silently skipped. A new workspace target is not implicitly admitted to
this bounded tier. Workspace-wide unclassified cases stay unverified in the separate inventory.

`python -I -B tools/core-ci/core.py run --out target/core-ci/report.json`
compiles the enrolled packages once (Cargo locked, jobs=2), binds each harness to a unique Cargo
package/kind/name/source, asks libtest for its **unfiltered** catalog and ignored catalog, then
runs only exact reviewed Core names. It verifies individual results and summary, while strict
fixture mode points to an empty temporary data root. Product/game data is never downloaded.
`inventory` performs discovery only. `classify --snapshot <json>` verifies a previously captured
map keyed by `package/kind/name` with `list` and `ignored` strings. Neither of those modes can set
test execution to PASS. Source revision in a live report is checkout metadata, not a signature.
Raw snapshots supplied by a caller must have independent provenance before use as evidence.

Enrolled targets include the LiteNet library and five virtual transport scenarios, Mirror primitives,
plugin API, bot library, decoder properties, scheduler, multirate, metrics and worker-pool suites.
The 12 scheduler/multirate/metrics/pool targets contain 164 tests verified on both platforms. The bot multiplayer/keepalive
scenarios require full game data and stay NOT RUN here; the helper runs only through its parent.
Do not change a disposition based only on a name or to make a run green. Check source, dependencies
and both platforms; update the catalog in the same reviewed change and retain negative tests.

FullParity is always NOT RUN by this command. A separate local acceptance run needs the matching
complete PB2 dataset and positive runtime/client scenarios. Missing input and a failing product
assertion must remain distinguishable. Do not copy fixture manifests to production to satisfy CI.

For sl-game/slrusted only reviewed ordinary case names may execute. The stored SHA is over
UTF-8 names in sorted order joined by LF without a trailing newline. Both Windows and Linux
unfiltered physical listings agreed on the baseline. Unchanged held names remain explicitly
unclassified; a new name, removal, rename or ignore change fails admission. Use
`audit --snapshot <full-enrolled-snapshot> --out <report>` for the *classification* gate: it exits
2/HOLD if any enrolled declaration lacks source-backed classification. The ordinary execution
gate may pass only its explicitly named Core subset and never reports FullParity. The scope of
this audit is the enrolled native harnesses, not all workspace declarations or doctests.


The workspace preflight runs Cargo metadata only (locked, offline, no dependencies). It accounts
for all workspace target kinds and member/default status and pins their source paths, test and
doctest flags, and required features. New, removed, renamed and reconfigured targets fail with
the exact changed rows before any test build. Its JSON lists unenrolled native and documentation
targets explicitly. This checks the target graph, **not** tests declared inside unenrolled
harnesses or doctest snippets. Update the reviewed baseline when changing the Cargo graph.

Explicit non-Core dispositions do not execute in this workflow. A manual benchmark preserves
its libtest ignore flag; an isolated measurement has timing assumptions; a project-scope
exclusion records policy, not a claim that the test necessarily connects to an external
service. Catalog completeness counts these decisions, not tests passed.

Source candidates are tracked separately in `source-candidates.json`. The workspace report
labels each native target as enrolled, source review only, stale source, or no case
classification. A source-only row binds the selector, Git source blob and line, reason and
supported default platforms. Neither old listings nor a matching source blob enroll a test.
Fresh per-platform unfiltered/ignored listings and exact native execution are required before
promoting Core candidates; world/scoped cases are never included in the ordinary run.

For a prebuilt local delta, verify terminal and raw evidence without rerunning anything:

    python -I -B tools/core-ci/accept_run.py --nomination <plan.json> --nomination-sha256 <trusted-digest> --platform Windows --run-dir <run-directory> --out <new-result.json>

The nomination enumerates newly selected and previously passed names per platform plus artifact
digests. The acceptance tool requires a matching terminal receipt, zero exit codes, unfiltered
and ignored listings, complete exact batch logs and individual success lines. Missing evidence
does not promote a candidate: no terminal receipt returns NOT RUN (exit 2), an active run
returns HOLD, and a mismatch or failed run returns FAIL. It does not execute product code or
independently authenticate where the nomination and raw logs came from.

For staged targets, generate a platform-specific plan without compiling or executing code:

    python -I -B tools/core-ci/source_plan.py --platform linux --checkout <checkout> --harness sl-net/lib/sl_net --out <plan.json>

Repeat `--harness` for compatible targets in one cohort. Only after a build slot is granted,
add `--capture` on that native OS: the command builds once with default features, locked,
release, Cargo offline and jobs=2, selects each exact Cargo compiler artifact, hashes it and
collects both complete libtest lists. Selection mismatches fail; other declarations remain HOLD.
Neither plan nor capture executes cases. Feature-only declarations are not default tests.
The two project-isolated networking cases are deliberately not ordinary Core cases.

### NextGen native admission

The reviewed default `slforge-nextgen-runtime` integration targets `damage_slice` (13 cases)
and `differential` (3 cases, 26 tracked language-neutral fixtures) were listed, checked for
ignored cases, and executed by exact names on Windows and native Linux at
`e40b96aa8549fbcb0faa069d84d58f9eef645990`. Both unfiltered rosters match and contain no
ignored cases. Both runs passed all 16 against a strict empty original-game fixture root.
The two terminal receipt SHA-256 values are Windows
`28b1999bfce6c5e5002abd123ad2d56b2f5f101846a07e46a3abe5a2f8cb65ac` and Linux
`9f55c63f40a9d7d0cf56f15b68bf0cc9cb950960a7626c0735201f199cd77364`.
NextGen crate sources, fixtures, Cargo manifests/lock and toolchain are unchanged through
admission candidate `f57bec4026c0c15f002249ab7c0cc675b96b92f1`; this is scoped admission,
not execution proof for every later integration revision.

The `slforge-nextgen-contracts` and `slforge-nextgen-runtime` library harnesses and their
individual rustdoc lists had zero declarations and zero ignored on both platforms at that
same tested revision. They stay explicitly outside the enrolled native test tier and within
the workspace target baseline (test/doc metadata remains true). The current catalog schema
requires nonempty reviewed Core cases; no dummy case or empty PASS enrollment is created.
Their zero-declaration observation is historical, not a persistent discovery exemption:
review and re-list on source/target changes before claiming broader inventory coverage.
Doctests remain outside Core execution. The ordinary catalog re-lists both newly enrolled
integration targets on each run and fails on any changed declaration or ignored disposition.

### Four additional sl-game native cases

The full `sl-game/lib/sl_game` roster was physically enumerated at
`f2fcdbc5955df9e7a5a73e210779df99bd835a86` on Windows and native Linux: 863 declarations
(859 previously reviewed plus four), 20 unchanged ignored, and no other drift. Raw normal
and ignored list SHA-256 values matched byte-for-byte on the two OSes:
`d81b095a9192fc757f75a4816f75fa7db80e84650c0cc478c2000f8eb9aec117` and
`96d08b4e983be104a2d52efd7dbf7eb6443fd8e35d353853d7bfce647f992e3b`.
The four new exact tests (synthetic door opener, virtual in-geometry determinism, tape
primary-action block, and static role/team mapping) passed 4/4 per OS with a strict empty
original-game fixture root, default features and optional local replay/oracle inputs cleared.
Terminal receipt SHA-256: Windows `e632b49b90c7eae6aef3fbe5c73e5567f39bd2f7861f518075d72066ec10b9fd`;
Linux `06927aefe9a24f0eb70736674c3becdcf7c04a2594842a5d9a3ff7cba4fbab52`.
Game sources, Cargo manifest/lock and toolchain were unchanged through `f322d454`.
Only these four source-reviewed names are added to the existing Core roster (total 1307);
this scoped execution is not full product Core/FullParity, original-client or physical parity.
The ordinary Core gate continues to classify the complete unfiltered and ignored roster
and fails if any further declaration/ignore drift occurs.
### Complete pretest roster evidence and source-only candidate hints

After a successful build and exact Cargo artifact binding, discover **both** unfiltered and
ignored lists for every enrolled native harness even when an earlier harness has drift or
listing failure. The report lists each inventory status, error, actual membership and
missing/unclassified/ignored differences. Only validated UTF-8 listing text is retained
with exact stdout byte length and SHA-256 (JSON preserves line endings), and invalid or
unexpected output is digest-only. Snapshot inventory is still read-only and records UTF-8
text rather than pretending to be native bytes. Any inventory error fails the entire atomic
pretest gate: no selectors execute, no target is silently skipped, no unknown case is admitted.

For an inexpensive diagnostic pass before physical discovery, run:

    python -I -B tools/core-ci/source_declaration_audit.py --out target/core-ci/source-hints.json

The scanner uses tracked Rust blobs and approximate per-target source scopes, follows tracked
explicit path/plain module hints and compares direct test-declaration **leaf** names against the
catalog. It records source paths/lines/blobs for unmatched hints, ambiguous leaf mappings and
catalogue selectors without direct source hints. It cannot resolve actual cfg/ignore state,
macro expansion, module identity or every platform-specific declaration; it is intentionally
not a gate, not a complete native roster, and does not change any catalog or source queue.
The real unfiltered/ignored libtest inventory on both platforms remains authoritative. Never
promote a candidate solely from a source hint or absence of one.

### Five additional ordinary cases and two required scoped fixtures

GitHub Core run `51620979556` on `8512a60bd3637fa9d846c09b9e63c6fda1f7e425` captured
all 23 enrolled native targets: 1510 declarations and 112 ignored per OS. All 46 full/ignored
listings were byte-identical across Windows/Linux; three target rosters had seven new names,
with zero missing names or changed reviewed ignore flags. The run failed closed before any
selector was executed. Hosted report SHA-256: Windows
`74e67ef5a668b0bcc160dd506677b29c91f89e67a175aed49c3bb43ed1d9fcd8`, Linux
`859b312e6bd5b977839536cf92250d573519e1ba8cf6b4a4fdc7865e4d0711f2`.

Five source-reviewed ordinary cases then physically passed by exact name, default features,
strict empty game fixture roots and cleared optional replay/oracle/Q-05 inputs on both native
platforms at that exact revision. Their three full/ignored rosters (physics 131/0, plugin API
17/0, server bin 210/92) matched the hosted raw bytes, all six SHA-256 values on both platforms.
The ordinary cases verify literal pickup contact solver settings, in-process pre/post damage
correlation, and three boolean AfterDamage route-demand contracts. Terminal receipt SHA-256:
Windows `4b039816a04ce79409391d93f7f2e00a24c1ded529f2eaf0523335dc375d88d9`,
Linux `8b13a702b1abdbf57e3c9829164d4788b955b9333785a6e6a5bc469ae6566803`.
Test source blobs, Cargo manifest/lock and toolchain are unchanged through `9f9fce1f`.
Only these five add to Core (1312 exact selectors); this is scoped admission, not full Core PASS.

The other two declarations are required `requires_scoped_fixture`, **not** Core and **not**
FullParity exemptions. The nonignored lower-drawer owner-tick case requires an explicit
absolute `SLRUSTED_FACILITY_ROUTE_TEST_DATA` with qualified exact PB2 `schema/schema.json`,
`world/identities.json`, `world/mapgen.json`, `world/locker_anim.json`, `world/roles.json`,
`world/items.json` and `world/colliders.json`. The ignored Q-05 native ON witness retains its
source ignore flag and requires the dedicated pinned `verify_nextgen_native_on.py` scorer,
matching qualified managed/native runtime hosts and versioned map fixtures (`schema`,
`identities`, `mapgen`, `roles`, `items`; use the scorer's full required-input gate).
Neither fixture case ran in the ordinary cohort. Missing or unqualified exact data remains
BLOCKED, not PASS; FullParity must account for both separately with physical evidence.
The FullParity gate already permits explicit exemptions only for helper-only/manual benchmark/
project-scope rows, not required scoped fixture rows; no waiver or gate change is introduced.

### PB2 selective carry: exact native admission on 32227ba0

On `32227ba07e4fafa4d23b619cf2d24114247ba3f1`, physically captured the complete default-feature normal and ignored
rosters for five native harnesses and executed only 28/29 newly admitted exact selectors
on Windows/Linux respectively (strict empty stock-fixture roots, no original game data).
Both terminal and owned-process closure receipts passed. The previous donor d091
Linux run independently executed the same 29 newly admitted names; it does not
replace the integrated-candidate evidence.

- `sl-game/lib/sl_game`: 870 normal / 20 ignored on both OSes, seven new ordinary selectors.
- `fixture_admission`: Windows 12/0, Linux 13/0; sole extra is
  `symlink_pin_escaping_root_is_refused`, explicitly `#[cfg(unix)]`.
- `pb2_culture_parsing` 3/0, `pb2_scp953_lifecycle` 4/0, `pb2_static_history` 2/0 on both.
- Nine of ten normal/ignored raw listings are byte-identical across OSes; the
  Unix-only guard normal roster has precisely one extra selector and no ignored drift.
- Actual Cargo metadata verifies all 250 workspace target rows; four added
  harnesses are ordinary default test targets, no required features or doctests.

Verified source paths, committed blobs, declaration lines/cfg, exact raw-list digests,
and exact-case execution evidence are bound in the scoped admission ledger SHA-256
`fb87c02e65e12465517ddeff3da60e2b70480570c1bb71f40013cad6fa6883d5`. Terminal SHA-256: Windows
`ee1a7e8dcfb0d29ab89c56e204e6e2adbd7385005dee1a1396f0c69cb0269a61`;
Linux `c8019b96f47e72e0d449de272d3ed16a78b471e42d37d0aa500196b37b23a744`.
Inventory SHA-256: Windows
`7225dcaf1b08aa0075cedf5a20b53b36310f67b208dab024c07127b4716f5631`;
Linux `30c90577591dc7d741fedd862ad6148e6bb69a94b6d2c88930af0067fdf36160`.
All seven added lib cases are in `doors.rs` (1), `effects.rs` (1), and
`session.rs` (5). The four integration target sources are the matching
`crates/sl-game/tests/<target>.rs` files.

The mandatory Core catalog now has 27 enrolled target harnesses and 1340 exact
Windows selectors / 1341 exact Linux selectors. This is scoped admission,
**not** a new whole-Core execution result; both complete Core runs remain required.
The normal/ignored gates remain atomic and fail closed. `platform_core` admits only
named, nonignored selectors on the listed native platform; they must be absent
from both rosters elsewhere. Read-only classification/audit snapshots require
`--snapshot-platform windows|linux` when the catalog contains platform rows.
A native run cannot override its platform. Other historical dispositions,
ignored lists and out-of-scope source-candidate HOLDs remain unchanged.


### Provisional Linux-only PB2 admission (25 Dec 2026)

This section and its six catalog additions apply only to the independently reviewed
`integration/sem-linux-provisional-parity-20261225` working branch. It does not
promote canonical cross-platform admission or permit a release. Windows tests on
this composition are **NOT RUN**; both historical c321 Windows strict Process
Guard failures remain open. The common new tests compile on ordinary platforms;
no artificial cfg or platform_core classification is used to hide them.

The Linux scoped c3214a4067401959785d94ec9df48790a072dd95 run passed 21/21, strict
empty fixture root, default features, owned-process closure PASS: terminal
`91489c495688f89f9fed93ff9bd26c6ba3436d5edcd8be4713fb69665d2aeef0`, outer
`1c4a2926a17a689524892a85c51bc88c73d728e884bc0ca99dd008662601782d`.
Raw lib declarations 872/20; fixture admission 14/0, including the existing
Unix-only symlink check. One additional common fixture-admission test and two
common lib tests were physically admitted on Linux. Exact typed ridlist repair
`737a9b5e416dc38b7ad19e247a65db7691e4b54c` passed one selected test (873/20 full
lib roster, 872 filtered, exact previous ignored listing unchanged); terminal
`0c7caf640a4975e6e111aff115cba2047c2f8f9b748cf126323299571711e736`, outer
`c5434f49a9173ada58db4cb7f5486248ff66a5f300a446900537fb2d14c32474`.
Raw lib normal SHA `9e02efce15bc051b91671a8d06419311a7de5dfb6d2140dcb3ccc7001a9a82a5`,
ignored SHA `96d08b4e983be104a2d52efd7dbf7eb6443fd8e35d353853d7bfce647f992e3b`.
The prior 34c25 compiler E0282 exit101 remains FAIL, test NOT RUN; it is not
reclassified by the typed repair. The old catalog negative rejected exactly
these three new lib selectors, and the previous fixture catalog negative
rejected exactly the new fixture admission selector.

| Common ordinary selector | Exact source line / Git blob |
|---|---|
| `zones::tests::nested_room_identifiers_are_recorded_for_ridlist` | `crates/sl-game/src/zones.rs:389`, `bfeb8c407aed8f3cb554be30e7418fe099d27786` |
| `session::scp953_late_join_tests::repeated_ready_does_not_replay_role_rpcs_or_snapshot` | `crates/sl-game/src/session.rs:12388`, `20fd1d792caed5d7afc8d60f1a95b6aeed187b66` |
| `empty_root_fails_against_production_pb2_profile` | `crates/sl-game/tests/fixture_admission.rs:220`, `e672e61b49a505e087522f44bffb6b30464ef520` |
| `admin::commands::shared::tests::pb2_ridlist_reports_nested_duplicate_unnamed_and_rebuilt_rosters` | `crates/sl-game/src/admin/commands/shared.rs:1998`, `fcff8582f46f09e7bbe13757a6bd69f1f3883484` |

Two added **ignored scoped-fixture** witnesses are disposition-only, not Core:
`slforge::tests::public_api::tesla_shocked_named_fixture::installed_pb2_tesla_is_windup_not_damage`
(`crates/slrusted/src/slforge/tests/public_api/tesla_shocked_named_fixture.rs:103`,
`a6af707b44ec4eaf2cdc78e1abc795092efc408e`) and
`slforge::tests::public_api::pocket_post_boot::installed_pb2_pocket_post_cohort`
(`crates/slrusted/src/slforge/tests/public_api/pocket_post_boot.rs:403`,
`2cc9f41bed414d8fc58b4b48ef4ff264dc4afe25`). The actual Linux roster 212/94
was collected during retained run02 Terse libtest enumeration; no prior selectors
or ignores were removed. The outer run02 missing-summary FAIL remains historical;
run03 used the exact retained source/native compile artifact and separate 13-pin
local PB2 diagnostic roots, seven arms PASS under strict owned closure (four
scoped routes #37 and #43-45, Linux only). Run03 terminal
`45b844720239d75fcf21e905838baa4b4aafdbdd8742e4000bc5f003d53356d5`, outer
`cb72727f3eeb67637adc47dffdb3e76fec2535501e2e5493c369fcb0799c5828`.
No PB1 fixture substitution, independent schema/identity pair admission or
package acceptance is asserted. Windows scoped route execution NOT RUN.

Projected final composed Linux Core: 1345 ordinary / 1545 total declarations /
114 ignored; Windows projection only: 1344 / 1544 / 114, not an accepted run.
The 27 enrolled harnesses / 250 target metadata rows remain subject to actual
full inventory. Exact final default unfiltered/ignored libtest lists **with
native summary** must be captured and independently classified; never synthesize
a summary from terse logs. Execute all reviewed Core selectors on the exact new
composed HEAD under the unchanged strict guard. The preceding scoped results
are not whole Core/Workspace, FullParity, package, client or release acceptance.
FullParity remains BLOCKED (independent PB2 schema/identity admission false).
All historical ignored selectors, classes and source-candidate HOLDs remain intact.

### Additional provisional owner lobby and scoped ability #34 (Linux only)

The preceding projection is historical. Subsequent independently reviewed test-only
carries from sibling donor commits use published `271bbc709ebb56a6ddaec46cf4636be288eaaecb`
as composition base. Neither donor changes production behavior, ABI, or fixture
admission. Both existing fixture-backed tests remain unchanged and classified as
requires_game_data (the old PB1 ability wrapper remains ignored).

- Ordinary `slforge_sdk::lobby_state_tests::lobby_state_owner_facade_is_fixture_independent`,
  `crates/sl-game/src/slforge_sdk/lobby_state_tests.rs:80` / Git blob
  `839a915f6ccbc38ecaaf767c9f4a8623b20a6670`, exact donor
  `605065e0dc6d92194233556ab4add63c72828d55`: Linux strict empty-fixture scope
  1/1 PASS, roster 874/20, old catalog rejected exactly this new ordinary selector.
  Native terminal `d9ed6291da90ee6f9aa2e328f1aea5510f081ee32426c33d4e2072c565a7c3f3`,
  outer `fc38b9da4e8e0a07ab2c5b5f2b8b9e8b43117a7f46b7d9166f6ff0b13d2b6cb4`;
  raw normal `b673938d4f80370b26446dcb6f160b949f9018baf75f4914ec8ef81a27300168`,
  ignored `96d08b4e983be104a2d52efd7dbf7eb6443fd8e35d353853d7bfce647f992e3b`.
- Ignored scoped fixture `slforge::tests::public_api::pocket_post_boot::ability_used_named_fixture::installed_pb2_ability_is_inline_invocation`,
  `crates/slrusted/src/slforge/tests/public_api/ability_used_named_fixture.rs:100` /
  Git blob `3e96b64d6b1096316dc36ebc6ccab2941ec17941`, exact donor
  `eeb5d595a6ce3b30c1260aceaa7798b8d998be15`: Linux #34 run02 three scoped
  arms PASS, raw terse 213/95 set-only observation, one exact new selector in
  both sets, no Core enrollment. Native `d89ab8a3e4ebe1cdf036761efde5642506247d463fc190a4db515b45b0441443`,
  outer `60910932de6509cbadc395e6ddfd72b59e7b008bc419a8fffc6d223d88da35fd`,
  roster receipt `4d519d867651b514e68c517b30bd844ecd26d4f11c53773e3650a01a67d36bc5`.
  Native full `7d20118a678e6783cf08f34b9cc1d8661d0ad0b4646c013afc57ad9fb4ac767d`,
  ignored `154efc22ebc32e2be195e0ef1466ad78feabd5b331a8d66b7b6bf848c4f758d7`.
  Historical run01 artifact-pin mismatch FAIL remains untouched (native
  `e6d9a6f0ea8f152b1c93a34e65899091d72a3330543e3dc6b0e1154c56ad7b50`, outer
  `2a96c53e5bd98f8286cdc6cff9a64cae4e854f57ea6fb19720c010729da50ca5`).

New projection Linux **1346 Core / 1547 total declarations / 115 ignored**;
Windows projection only **1345 / 1546 / 115**, NOT RUN. Exact complete
final candidate native roster with normal and ignored summaries is mandatory,
not synthesized from retained scoped terse output. The 250 target metadata rows
and 27 reviewed harnesses are unchanged in the projection. No Windows native
Guard, full fixture pair, FullParity, original client, package or release
acceptance is inferred. Historical tests, ignores, and HOLDs remain intact.

### SCP3114 reveal-owner regression classification (integrated candidate)

The integrated source commit `1739327119936c5248590ad1c1d261b5fec34bfa`
contains the exact gameplay blob `9b7378c32ce6438202e6e006b83278c8b9889264`
from donor `cd4917bd854a1851fdf02a4e5539e9888c0c6b81`. These two ordinary
nonignored unit tests use local parameter/state fixtures only; neither needs
stock game data, an actual server, or a client:

| Common Core selector | Source |
|---|---|
| `scp3114::tests::reveal_arms_strangle_before_next_owner_update` | `crates/sl-game/src/scp3114.rs:1253` |
| `scp3114::tests::reveal_window_expiry_and_redisguise` | `crates/sl-game/src/scp3114.rs:1378` |

Windows source-scoped RED/GREEN evidence: the prior implementation with the
same two regression tests failed both; exact candidate module six passed.
Independent receipt SHA-256
`9032a780e2e622e9dae672b9946db7c76598d43c7d78a87862c41298b60b2587`.
Linux exact committed donor native module six passed; the original outer
closure HOLD is preserved (independent receipt
`daff12ef73c067f620526a684e4ec714dbcbe648c2b365b2af8a3e0574b5744b`).
A separate late natural closure receipt
`310da40ce4eb952460ac779bc1360d1617324e98b34136f27af08646256fbedd`
does not rewrite that historical result. No client/manual causation or full
integrated Core acceptance follows from these scoped tests.

This adds two reviewed selectors and no ignored/disposition changes. The
projected `sl-game/lib/sl_game` roster is 876 declarations / 20 ignored,
785 Core. Projected Windows Core total is 1347, Linux 1348; these are not
physical results for the integrated revision. Record actual unfiltered and
ignored native inventories with summaries, classify and execute the exact
Core roster on the final candidate for each platform. Other historical counts
and admissions remain revision scoped. No FullParity or release claim.
