# Private PB2 FullParity gate

Core CI and this gate answer different questions. Core runs reviewed data-independent cases.
FullParity is private acceptance of a specific build of the independent server on Windows and
Linux against authenticated PB2 input provenance and original-client observations. Neither
gate certifies Northwood approval, performance parity, online services or redistribution.

## Run now (no network, Cargo, server, staging, uploads or client action)

    python -I -B tools/full-parity/gate.py --checkout <clean-candidate> --inventory <official-local-inventory.json> --ordinary-root <qualified-ordinary-export-parent> --out <private-report.json>

Provide `--authority-root <independently-reviewed-root>` when available. `gate.py` invokes the
candidate's existing `tools/private-data-admission/admit.py` on actual bytes in read-only mode.
A previously saved вЂњadmittedвЂќ JSON is not input. Git content for candidate validation helpers
is verified before use. No CLI option trusts a new game-data authority or result manifest.
Exit 2 = BLOCKED; exit 1 = invalid/failed check; exit 0 = independently reviewed evidence for
every required stage matches. A complete stock installation, observed counts from one scene,
a passing Core run or a partial ordinary export cannot substitute for the authoritative runtime
pair. Source/enum projections are not complete runtime schema.

## Once real data is available

1. Follow `tools/private-data-admission/README.md`. Bind the exact build, provenance, all
   seven source hashes and permission for private use. Stage only into a new private location.
   In particular, never put stock DLLs, recordings or world files into a branch, a CI artifact
   uploaded to a remote service, or this directory.
2. On each OS use its own isolated checkout for the **same candidate**. Provision qualified
   release fixtures, data, managed runtime/host paths and nonempty local replay. Set
   `SLRUSTED_STRICT_FIXTURES=1`; `SLRUSTED_TEST_DATA` must resolve to that checkout's `data`;
   set `SL_MANAGED`, `SLFORGE_NETHOST`, `SLFORGE_GAMEPLAY_HOST` and `SLFORGE_TEST_LOG`.
   Physically run the existing `sl-proto` test `strict_release_workspace_fixtures` in
   `release_fixture_preflight` with `--exact`, one slot, `--locked --jobs 2`. Preserve the
   actual exit, raw stdout/stderr, environment evidence (no secrets), candidate SHA/tree and
   actual executable digest. The preflight requires additional replay/oracle/reference
   material; missing historical controls block that lane but alone do not rule out a server
   boot. Its generic 15.0 version check does not establish exact PB2 provenance.
3. Reuse the stock repository's default, ignored and doctest inventory steps from
   `.github/workflows/ci.yml` at this same SHA on each OS. Normalize and independently review
   full workspace inventories and real coverage manifest as documented in `tools/ci-test-coverage.py`.
   Do not relabel an old or partial inventory as full. Physically exercise the reviewed full
   memberships with matching strict fixtures, preserving per-harness raw captures including
   skips/failures. The distinct compound IDs are the SHA-256 of compact UTF-8 JSON of the
   validator's `compound_key(row)` (ensure_ascii=False). A listing/coverage result is never
   an execution. No blanket `--include-ignored`: choose exact legitimate cases.
4. Only the exact tracked helper-only, manual benchmark, and project-scope exclusions from
   the tested candidate's Core policy can be listed as exempt by this gate. They are reported
   separately and never counted as PASS. An ignored case with a legitimate required fixture
   still needs real evidence, as does a required isolated measurement. If a necessary case
   would require a prohibited external connection, change of permissions, unavailable data
   or unimplemented behavior, leave FullParity BLOCKED; do not run it or waive it to pass.
5. On each OS start the **candidate server**, physically observe round restart and clean
   shutdown with local-only isolation, Central Server and public listing off. Separately
   verify an original unmodified client of the matching PB2 version against **each server
   platform**: join, spawn, map interaction, pickup, late join, reconnect and round restart.
   Preserve the first divergence; a stock witness, bot-only run, selected routes, or one
   platform's client observation does not qualify the other platform. Operations requiring
   the owner's own client or approval remain manual.

## Positive result bundle

Keep the evidence private. After independent review of the actual captures (including all
default targets and doctests, individual execution outcomes, OS environments, native
binary provenance, shared fixture identity and distinct witnesses), enroll the SHA-256 of
the **entire** `result-manifest.json` in `REVIEWED_RESULT_MANIFESTS` by source review.
No digest is enrolled initially. Do not copy a digest from an unsolicited bundle into the
policy. The gate can be run from a later tooling revision with `--checkout` still pointing at
the exact accepted candidate, so approving evidence does not require rewriting its commit.

Pass `--evidence <private-directory>`. The result manifest declares `candidate`,
`steam_build`, `data_identity`, the exact documented scope string from the CLI, `no_central`
and `no_listing`, a flat filename-to-SHA256 map `files`, and `server_executables` for Windows
and Linux. The gate rechecks the actual PE/ELF formats and hashes. Use
`windows-inventory.json`, `linux-inventory.json` and `coverage-manifest.json` in the formats
of the existing coverage validator. Its successful result is only `INVENTORY VERIFIED`.
The admission fingerprint is compact canonical JSON SHA-256 over `version`, `steam_build`,
`source_inventory_sha256` and the admission validator's full `files` mapping.

Each `<platform>_<strict|native|lifecycle|original_client>.json` is bound to the exact
candidate, build, data and executable, and references original hashed captures. Strict witness
records include environment, actual code and stdout/stderr filenames. Native records include
the unique `passed_case_ids`, per-harness `batches` (nonoverlapping `case_ids` and filenames
for physical stdout, stderr, and exit code), transparent `policy_exclusions`, `failed`, `skipped`,
`scope_conflicts`, and `strict_fixtures`. Native membership must match the validated platform
inventory minus only allowed exemptions. Lifecycle/client receipts record the exact scenario
dispositions and loopback isolation; original-client receipts additionally bind client
version and unmodified-client evidence. Each stage has its own `primary_capture` (an
environment/run envelope can distinguish sessions with identical deterministic stdout).
A status string without actual, reviewed and immutable underlying evidence is not sufficient.
See `test_gate.py` for **synthetic protocol controls only**, never for release data or reports.

This private decision gate does not run from an Internet-hosted CI job. For development CI
run `python -I -B tools/full-parity/test_gate.py` separately. Those unit controls never
claim a positive FullParity result for a real candidate.

For each structured evidence file, parse the same bytes whose digest was verified. Opaque captures are hashed as streams; native executable headers are retained during that same pass. The strict fixture stage requires the raw process return-code file as well as stdout and stderr.
