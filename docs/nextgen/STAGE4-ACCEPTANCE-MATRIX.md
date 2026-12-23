# SLForge NextGen — Stage 4 Acceptance Matrix

Status: **PREPARED / STATIC BASELINE. No Stage 4 gate is accepted.**
Prepared: 2026-12-23 (MSK) by `review-integration` (Agent 6), independent of the
Stage 4 implementers. Companion audit: `reviews/STAGE4-REVIEW.md`.

Clarification pass (2026-12-23): Lead clarifications are incorporated below.
S4-01 and S4-03 may use one real plugin registered through the supported
production path; S4-02 requires at least two distinct real plugin owners through
that path; reflection-driven evidence cannot satisfy S4-01..S4-03. S4-04 now
requires Linux DX evidence in addition to host-level Q-DX-07 execution on
Windows and Linux. The audited implementation baseline remains `e630e41e`.

Pre-commit static audit (task-54) and delta re-audit (task-56, 2026-12-23): the
current uncommitted tree adds static Stage 4 implementations, tests and
preparation documents. The task-54 findings F-6..F-9 were resolved in the
re-audit, and no blocking defect remains for static-only local preparation
commits. This does not change the evidence bar or accept any gate. No Stage 4
gate has runtime evidence or acceptance; see `reviews/STAGE4-REVIEW.md`.

Baseline audited: `feature/slforge-nextgen` at `e630e41e`; DX
`feature/slforge-dx` at `86019867`; Benchmark `feature/slforge-bench` at
`b9e60ccf`. The only accepted baselines remain the bounded Stage 3 Q-01..Q-05
acceptance (`ACCEPTANCE.md`) and the bounded DX Q-DX-03..Q-DX-06 acceptance
(`D:\SLRusted-Coordination\SLForge-DX\docs\dx\status\ACCEPTANCE.md`). Neither is
generalized to full production acceptance by Stage 4.

This document defines the evidence bar. It records no achieved Stage 4 pass:
`STAGE4-PLAN.md` lists S4-01..S4-06 as not started and not accepted, and at the
audited commit no Stage 4 implementation had landed. Unlanded work is excluded.
A later independent final audit—after all required runtime evidence exists—is
still required.

## Label semantics

| Label | Meaning |
|---|---|
| `NOT STARTED` | No implementation artifact is present in the reviewed tree. |
| `IMPLEMENTED` | Source exists in the reviewed tree; it has not necessarily been compiled or executed. |
| `STATIC VERIFIED` | A named static check, source inspection or document check passed. This is never runtime evidence. |
| `BUILD VERIFIED` | A named build completed with the recorded result. Intermediate evidence only; it cannot satisfy a required runtime gate. |
| `RUNTIME VERIFIED` | The named behavior was executed in the named OS/host and the raw evidence supports that exact claim. |
| `WITNESS-ONLY` | A qualifier for evidence that uses test-only registration or reflection. It can document a limited witness, but it cannot satisfy S4-01, S4-02 or S4-03. |
| `NOT RUN` | The required execution was not performed. |
| `ACCEPTED` | All required evidence for the gate is present and the independent final audit has passed. `ACCEPTED` is always bounded to the recorded Stage 4 scope. |
| `NOT ACCEPTED` | The default until the full evidence and review bar is met. |

Compile-only or static results must never be promoted to `RUNTIME VERIFIED` or
`ACCEPTED`. A gate that depends on another gate cannot be accepted ahead of it
by relabelling the evidence.

## Universal evidence and quality bar

Every gate's evidence package must include:

1. **Source identity** — branch, commit SHA, and whether the tree was dirty;
   the reviewed diff range; no unreviewed edits in the evidence binaries.
2. **Environment** — OS and version, .NET/CLI/Inspector and Rust versions as
   applicable, host architecture, and how the host was launched.
3. **Commands and raw logs** — exact commands with arguments and flags, raw
   stdout/stderr, exit codes and named counts (discovered, executed, passed,
   failed, skipped, ignored). A summary without its raw log is insufficient.
4. **Artifact provenance** — the DLLs, manifests, archives, host executables and
   native libraries used, with SHA-256 hashes and the build/commit that produced
   them.
5. **No hidden skips** — every skipped, ignored or filtered case is identified
   and justified. A required runtime test that did not execute is `NOT RUN`, not
   a pass.
6. **No weakening** — test changes are reviewed case by case; changed expected
   values are justified against the documented contract, and any removed check
   is called out. A test may not be repaired merely to accept unexpected
   behavior.
7. **No synthetic substitutes** — a CLI test, a mock host, a compile, a manifest
   resolution or a static validator cannot stand in for the runtime behavior a
   gate requires.
8. **Freshness** — evidence must post-date the final source and documentation
   changes that affect the claimed path. A later change forces a targeted rerun
   or a documented demonstration that the path did not change.
9. **Supplied slot** — runtime execution is allowed only in a permitted heavy
   slot, one gate at a time, with the slot holder and timing recorded.
10. **Independent review** — the reviewer is not the implementer of the gate.
    The final audit verifies the diff, raw evidence, labels and exclusion
    statements; it does not simply restate the implementer's report.

Evidence remains in the external acceptance archive; this record does not
authorize rewriting Stage 3 or DX evidence.

## Windows/Linux applicability summary

| Gate | Required Windows evidence | Required Linux evidence |
|---|---|---|
| S4-01 | Build, supported registration and witness execution | Build, supported registration and witness execution |
| S4-02 | Multi-owner dispatch tests with at least two distinct owners | Same, independently executed |
| S4-03 | Rerun of the native witness after the final source change | Native ON witness is the primary gate; Linux logs and provenance are required |
| S4-04 | Host-level generated-plugin execution, enable and managed reload/unload; Q-DX-07 host/loader execution | Host-level generated-plugin execution and Q-DX-07; Linux DX evidence (CLI, Inspector, analyzer and template checks in their applicable scope) |
| S4-05 | Only where the claim, case or report concerns Windows | Only where the claim, case or report concerns Linux; no cross-platform extrapolation |
| S4-06 | Reads and verifies the Windows evidence | Reads and verifies the Linux evidence |

No Linux DX gate was executed in the accepted DX baseline. S4-04 now explicitly
requires both Q-DX-07 host/loader execution and Linux DX evidence; neither may
be claimed from the Windows DX baseline. S4-03 is the Stage 4 gate that
establishes the Linux native witness.

## S4-01 — Supported production registration

**Required outcome.** A supported, plugin-facing registration API and host
binding reaches the live NextGen bridge/generation without reflection,
test-only internals or fixture-only mutation. Registration and removal are
lifecycle-aware, including the unload path.

**Windows/Linux applicability.** Both. Build and execute on Windows and Linux.

**Required evidence.**

- The implemented public API and host binding diff, reviewed for complete
  lifetime handling (register, dispatch, remove, unload/reload).
- Windows and Linux build/test logs with counts, and a runtime test that
  registers through that supported API and reaches the live bridge/generation.
- A witness rerun that uses the supported API; source and evidence showing no
  reflection, no test-only accessor, and no hard-coded instance retrieval.
- Under the Lead's clarification, S4-01 may use one real plugin registered
  through the supported production path. Reflection-driven evidence cannot
  satisfy S4-01, and multi-owner evidence is not required for this gate.
- Negated evidence: a search/review showing no remaining production path uses
  the reflection-based Stage 3 witness technique.
- An independent review that inspects the supported path and the runtime
  witnesses on both OSes.

**Gate labels.** `RUNTIME VERIFIED` on both OSes and `ACCEPTED` only after the
complete evidence and independent review. `IMPLEMENTED`, `STATIC VERIFIED`,
`BUILD VERIFIED` or a reflection-driven `WITNESS-ONLY` result are insufficient.

**Exclusions.** S4-01 does not authorize game-client operation, public
activation, deployment, push, merge, release, or mass implementation of the 682
contract events. Expansion of the 682 events remains forbidden until S4-01 is
proved and independently confirmed.

**Independent review.** Check the diff for supported registration, ownership and
unload handling; verify that the executed test uses the supported API; verify
both OS runs and artifact hashes; check no evidence relies on test-only
reflection.

**Current state.** `NOT STARTED` / `NOT RUN` / `NOT ACCEPTED`.

## S4-02 — Multi-plugin dispatch

**Required outcome.** Dispatch across at least two distinct plugin owners is
deterministic: one documented ordering rule, predictable cancellation,
exception isolation that does not suppress unrelated handlers, correct removal
on unload, and generation safety. The legacy compatibility loop remains
unchanged.

**Windows/Linux applicability.** Both, independently executed.

**Required evidence.**

- Windows and Linux runtime tests using the supported registration path and at
  least two distinct plugin owners. A single-owner or reflection-driven witness
  cannot satisfy this gate.
- A matrix of at least: ordering with distinct priorities and ties; successful
  cancellation; a throwing handler isolated from later handlers; unload/removal
  of one owner while another continues; generation/unload safety; and legacy
  compatibility behavior.
- Exact expected order and before/after state, raw logs, counts and exit codes.
- A diff review showing the legacy compatibility loop is unchanged, or a
  reviewed justification for any necessary change.
- Evidence that the tests use the S4-01 supported API rather than a test-only
  injection path.

**Gate labels.** `RUNTIME VERIFIED` on both OSes, followed by `ACCEPTED` only
with the independent review and S4-01's supported path in place.

**Exclusions.** No 682-event expansion, public activation, production
governance, or benchmark/performance claim. S4-02 does not accept legacy
compatibility as proven merely because older tests still pass.

**Independent review.** Verify distinct owners are truly distinct, ordering is
deterministic and tied to the documented rule, cancellation and exception paths
are both exercised, unload is real, and no legacy loop change was hidden.

**Current state.** `NOT STARTED` / `NOT RUN` / `NOT ACCEPTED`.

## S4-03 — Linux native witness and cross-platform scenarios

**Required outcome.** A Linux native ON witness with a platform-neutral runner
and scenario manifest. The Windows witness is retained and rerun after the final
source change. This is the Stage 4 replacement for the Windows-only Stage 3
witness limitation.

**Windows/Linux applicability.** Linux is the primary required platform; a
Windows rerun is also required.

**Required evidence.**

- A Linux native ON witness executed in a real Linux host process, using the
  supported registration path from S4-01. No reflection-driven registration and
  no test-only owner retrieval.
- Under the Lead's clarification, S4-03 may use one real plugin, but it must
  register through the supported production registration path. Reflection-driven
  or test-only registration cannot satisfy this gate; multi-owner evidence is
  not an S4-03 requirement.
- An exact, platform-neutral scenario manifest and runner, with the Windows and
  Linux scenarios identified as the same case unless a documented platform
  difference exists.
- Raw Linux logs and provenance: host executable, native library, managed host,
  test binary, fixture data and input manifest hashes; kernel/OS and tool
  versions; exit codes.
- A Windows rerun on the final source, with raw evidence and the same artifact
  provenance discipline as the Stage 3 Q-05 witness.
- Evidence of the intended semantics: ON flag active, supported-path pre/legacy
  or scenario path, one authoritative state change, correlated post event and
  clean host shutdown. The exact assertions must match the written scenario
  manifest.
- The native witness must be protected from early-return or empty-fixture
  vacuity; the data root and strict-fixture policy must be recorded.

**Gate labels.** `RUNTIME VERIFIED` on Linux and the Windows rerun, then
`ACCEPTED` only after the independent audit. A Stage 3 Windows `WITNESS-ONLY`
result is not Linux evidence and cannot be reused as the new gate's Linux result.

**Exclusions.** S4-03 does not itself establish Linux DX evidence (that belongs
to S4-04); no game-client operation, production activation, public release, or
more than the recorded scenario set.

**Independent review.** Verify that both witnesses use the supported path and
are not reflection-driven, compare the scenario manifests, validate hashes and
toolchains, and check that the Windows rerun post-dates the final change.

**Current state.** `NOT STARTED` / `NOT RUN` / `NOT ACCEPTED`.

## S4-04 — Real generated-plugin execution, lifecycle and Linux DX

**Required outcome.** A real host-level test path loads an extracted generated
plugin, executes enable, and observes managed reload and unload on Windows and
Linux. Q-DX-07 is closed at the host-loader level, and the Linux DX evidence
(CLI, Inspector, analyzer and template checks in their applicable scope) is
executed. This is not game-client operation.

**Windows/Linux applicability.** Both. Q-DX-07 host/loader execution must be
evidenced on Windows and Linux, and Linux DX evidence must be produced on
Linux. The accepted DX baseline contains Windows evidence only; none of it
supplies Linux evidence. The final acceptance record must state which
platform(s) actually ran.

**Required evidence.**

- A real generated plugin artifact built from a ready template, extracted to a
  plugin directory. Its DLL, manifest and archive hashes and build provenance
  must be recorded.
- A host-level or loader-level test that instantiates the plugin, executes its
  enable path and observes an actual effect. Merely resolving an entry type,
  checking assignability, or validating a manifest is not enough.
- Real managed reload and unload executed and observed, with counts or
  observable state transitions showing the lifecycle steps occurred. The test
  must identify what is a mock and must not substitute a fake plugin for the
  generated artifact.
- Windows and Linux host/loader runs, each with its own commands, raw logs,
  environment, counts, exit codes and artifact hashes. A single-platform result
  does not cover the other.
- Linux DX evidence for the CLI, Inspector, analyzers and templates in their
  applicable scope, executed on Linux with raw outputs and test counts. The
  Windows DX Q-DX-03..Q-DX-06 results and earlier template-compile results do
  not substitute for Linux execution.
- Raw logs, commands, host process, loader path, OS/tool versions and artifact
  hashes. The test must not count Q-DX-06's directory validation or
  `ResolveEntry` as plugin execution.
- If the test depends on the new NextGen registration path, the S4-01 evidence
  and its supported-API status must be recorded; test-only access is not a
  production claim.

**Gate labels.** `RUNTIME VERIFIED` for the host-level scope on Windows and
Linux and for the recorded Linux DX evidence, then `ACCEPTED` only after the
independent review. `IMPLEMENTED`, `BUILD VERIFIED`, `STATIC VERIFIED`, template
compilation or host entry resolution are not substitutes. No game-client
runtime claim may be attached.

**Exclusions.** Full game launch, game-client operation, deployment, public
activation, push/merge/release and production governance. `.sfpkg` is not
directly host-loadable; use the extracted directory and say so. The Linux DX
evidence does not establish a full Linux DX acceptance beyond the recorded
checks.

**Independent review.** Inspect the tests for real plugin instantiation and
execution on both OSes, verify the loaded binary is the generated artifact by
hash, verify Windows and Linux Q-DX-07 enable/reload/unload evidence, verify
Linux DX outputs in their applicable scope, and check that mocks or the DX
Q-DX-06 loader check were not substituted.

**Current state.** `NOT STARTED` / `NOT RUN` / `NOT ACCEPTED`.

## S4-05 — Benchmark Suite completion

**Required outcome.** Complete the remaining event, interop, scheduler and
reporting harnesses/specs and the raw-result validator. Every case that has not
been measured stays `NOT RUN`; no number may be invented or inferred.

**Windows/Linux applicability.** Apply to each platform for which a result or
cross-platform claim is made. A Windows measurement cannot be presented as a
Linux result, and no platform may be implied without its own evidence. There are
no authorized Stage 4 measurements at present.

**Required evidence.**

- The completed suite sources and protocol/specification covering the required
  event, interop, scheduler and reporting cases.
- A raw-result format and validator that rejects missing metadata, duplicate or
  impossible samples, and unlabelled cases; every case not executed is recorded
  as `NOT RUN`.
- If measurements are later authorized: raw samples with run IDs, per-case
  environment, toolchain and release/commit, repetitions and the protocol
  version. Results must be kept separate by OS and comparability class.
- A coverage table showing every promised case's label. Missing or incomparable
  cases remain `NOT RUN` or `NOT COMPARABLE`; no cherry-picked aggregate.
- Independent review of the validator and of any claim derived from the raw
  results.

**Gate labels.** Until measurement evidence exists the suite is `NOT RUN` /
`NOT READY`. A completed harness can be `STATIC VERIFIED`, but that is not a
benchmark result. If runtime measurements are later allowed and executed, use
`RUNTIME VERIFIED` only for the recorded cases and then `ACCEPTED` only for the
bounded measured scope. No performance claim may be accepted from an unrun,
inferred or synthetic case.

**Exclusions.** No benchmark measurement in the current static phase, no
comparative performance claim, no invented numbers, and no production capacity
or latency claim.

**Independent review.** Verify that all reported numbers trace to preserved raw
samples and the recorded environment; check the validator's rejection paths; and
verify that every unrun case is clearly labelled. No performance claim may be
made from the Stage 3 or DX logs.

**Current state.** `NOT STARTED` / `NOT RUN` / `NOT READY` / `NOT ACCEPTED`.

## S4-06 — Independent audit and acceptance matrix

**Required outcome.** An independent reviewer, separate from the implementers,
produces the complete Stage 4 acceptance matrix, audits the implemented diff and
runtime evidence, records findings with severity, and issues the final bounded
Stage 4 verdict only when all required gates have complete evidence.

**Windows/Linux applicability.** Reads and verifies all Windows and Linux
evidence required by S4-01..S4-05. It cannot accept a gate whose platform
evidence is absent.

**Required evidence.**

- This acceptance matrix and the initial baseline review
  (`reviews/STAGE4-REVIEW.md`), kept current as work lands.
- A final review after implementation and runtime, covering the full final diff,
  code-level tests, raw logs, counts, artifact hashes, source freshness,
  environment, label correctness, exclusions and overclaim checks.
- Every finding recorded with severity and disposition: `CLOSED`, `CARRIED` or
  `OPEN`. No HIGH or CRITICAL finding may remain open for acceptance.
- An explicit statement of what is not accepted, what was not run, and which
  prior baseline remains in force.
- Evidence that the reviewer did not implement the gates under review and did
  not substitute a summary for raw logs.

**Gate labels.** The initial baseline is `STATIC VERIFIED` at most and is not
gate acceptance. The final result may be `ACCEPTED` only after all S4-01..S4-05
required evidence exists. The default at this point is `NOT RUN` / `NOT
ACCEPTED`.

**Exclusions.** S4-06 is not itself a feature implementation, a production
release, a push, a merge, or authorization for the 682-event expansion. It does
not convert Stage 3/DX bounded acceptance into full production acceptance.

**Independent review requirements.** Review the delivered Stage 4 behavior and
the underlying raw evidence; verify that compilation is not being passed off as
runtime; verify supported registration (no reflection/test-only ownership) for
S4-01..S4-03; verify at least two distinct owners for S4-02; verify that S4-01
and S4-03 may use one real plugin only through the supported production path;
and verify that all residual findings are explicitly carried or closed.

**Current state.** Initial baseline matrix and review delivered under task-51;
the final independent audit and any S4 acceptance remain `NOT RUN` / `NOT
ACCEPTED`.

## Gate dependencies and acceptance order

1. S4-01 supported registration is proved and independently confirmed before
   S4-02 and S4-03 acceptance, and before any 682-event expansion is scheduled.
2. S4-02 and S4-03 build on the supported path; S4-02 additionally requires at
   least two distinct real plugin owners. Their runtime claims may not use the
   Stage 3 reflection witness. S4-01 and S4-03 may use one real plugin through
   the supported path.
3. S4-04's host-level execution is independent of the S4-01 API only if its
   tests do not use that API; otherwise it inherits S4-01's evidence status. Its
   Q-DX-07 and Linux DX evidence must be produced on both required platforms.
4. S4-05 remains separate; its label never follows from the other gates.
5. S4-06 final acceptance comes last and covers every gate in scope.

## Stage 4 exclusions inherited by every gate

Full production/public activation, game-client operation, deployment, push,
merge, release, main-branch changes, edits to Sem's tree and production
governance are out of scope. The central server remains disabled and any server
remains loopback-only. The 682 contract events are not to be mass-implemented
until S4-01 has been proved and independently confirmed. No Stage 4 result may
be described as full production acceptance.

## Clarifications recorded and remaining condition

The Lead's clarifications resolve the two interpretation items raised by the
initial audit. The matrix now applies them:

1. **Witness ownership and registration (F-1 resolved).** A reflection-driven
   witness cannot satisfy S4-01, S4-02 or S4-03. S4-01 and S4-03 may use one
   real plugin, but only through the supported production registration path;
   S4-02 requires at least two distinct real plugin owners through that path. The
   amended `STAGE4-PLAN.md` records this rule.
2. **S4-04 platform scope (F-3 resolved).** S4-04 requires Q-DX-07 host/loader
   execution on Windows and Linux, plus Linux DX evidence for the CLI, Inspector,
   analyzers and templates in their applicable scope. A single-platform or
   Windows-only result is insufficient.
3. **Benchmark availability (still requiring a heavy-slot decision).** S4-05
   cannot be accepted, and no performance result can be reported, until a
   permitted heavy slot runs the measured cases. Until then every case remains
   `NOT RUN` / `NOT READY`. No measurement is authorized by this matrix.

## Final audit entry criteria

The final independent audit may start only when the Lead confirms all required
runtime gates have been run, the raw evidence and artifact hashes are preserved,
the final source commit is identified, all reported findings have dispositions,
and the slot and environment records are available. The final report must
reproduce this matrix's labels for each gate, list what is accepted, and carry
an explicit list of everything not run or not accepted.
