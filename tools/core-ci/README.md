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
