# SLForge NextGen — Stage 4: Production Integration

Status: **PREPARED / STATIC PHASE.** No Stage 4 runtime gate has been executed.
Stage 3 remains accepted only in the bounded Q-01..Q-05 scope recorded in
[ACCEPTANCE.md](ACCEPTANCE.md); DX remains accepted for Q-DX-03..Q-DX-06 in
[the DX acceptance](../../../SLForge-DX/docs/dx/status/ACCEPTANCE.md).
Stage 4 does not convert either bounded acceptance into full production
acceptance.

Prepared: 2026-12-23 (MSK). Starting commits, all local and not pushed:

| Tree | Branch | Starting commit |
|---|---|---|
| NextGen | `feature/slforge-nextgen` | `6a608dae` — Stage 3 acceptance commit |
| DX | `feature/slforge-dx` | `364160d1` — DX acceptance commit |
| Benchmark | `feature/slforge-bench` | unchanged partial preparation; no commit |

Existing checkpoints are preserved: `stage1-checkpoint-f826636f`,
`stage2-checkpoint-74de9019`, `stage3-checkpoint-27a03f93`, and
`checkpoint/pb1-physics-4068d9c4`. Evidence logs and control hashes stay in
`D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\` and are not rewritten
by this stage.

## Slot and execution rule

The heavy compute slot is **released to Sem for Linux Full10** after the Stage 3
and DX acceptance commits were saved. Until the owner gives the next explicit
permission, Stage 4 work is limited to:

- static implementation, design, code review and documentation;
- lightweight, non-build checks (for example Python `-I -B` linters, link and
  fixture-text checks, `git diff --check`, source inspections);
- local Git commits for reviewed changes.

No `dotnet build`, `dotnet test`, `cargo build`, `cargo test`, benchmark
measurement, game launch, server start or other heavy process may start in this
phase. Static checks are labelled `STATIC VERIFIED`, never `RUNTIME VERIFIED`.
No record in this stage may turn a planned or compiled path into an accepted
runtime path.

## Scope

Stage 4 closes, in order of dependency, the open boundaries from Stage 3:

1. a supported production registration path for NextGen plugins that does not
   use reflection or test-only internals;
2. multi-plugin dispatch with deterministic handler order, cancellation and
   exception isolation;
3. a Linux native once-per-damage witness and cross-platform scenarios;
4. real execution of generated plugins, including managed reload/unload and
   DX Q-DX-07;
5. completion of the Benchmark Suite without inventing measurements;
6. an independent audit and a complete acceptance matrix.

The existing damage slice remains the first vertical slice. **Mass
implementation of the 682 contract events is forbidden until the production
registration path (S4-01) is proved and independently confirmed.** No agent may
start that expansion, change the contract surface for it, or use it as a reason
to expand this stage.

Out of scope: full production/public activation, game-client operation,
deployment, push, merge, release, main-branch changes, edits to Sem's tree,
and any production-governance claim. The central server stays disabled and any
server remains loopback-only.

## Workstreams and assignments

Each teammate owns one primary scope. Write scopes are advisory and must be
kept disjoint; the Lead resolves overlaps and owns integration. A teammate
does not commit unless the Lead explicitly asks for a reviewed local commit.

| # | Gate | Owner | Deliverable now (static) | Required runtime evidence later |
|---|---|---|---|---|
| S4-01 | Supported production registration | Agent 1 | Supported plugin-facing registration API and host binding that reaches the live NextGen bridge/generation without reflection; lifecycle-aware registration and removal; design notes and tests added but **not executed** | Windows and Linux build/test; registration through the supported path only; witness rerun; independent review |
| S4-02 | Multi-plugin dispatch | Agent 2 | Deterministic ordering across distinct plugin owners, cancellation semantics, exception isolation, unload removal and generation safety in the runtime dispatch path; focused test sources | Windows and Linux runtime tests with at least two distinct owners, throw/cancel/unload matrices; legacy compatibility loop unchanged |
| S4-03 | Linux native witness and cross-platform scenarios | Agent 3 | Cross-platform witness runner/scripts and a platform-neutral scenario manifest; Windows witness retained; Linux path prepared only | Linux native ON witness (Linux Q-05); Windows rerun; exact logs and provenance |
| S4-04 | Real generated-plugin execution, lifecycle and Linux DX | Agent 4 | A host-level test path that loads an extracted generated plugin, executes enable, observes managed reload/unload, and prepares DX Q-DX-07 and the Linux DX gate; DX documentation and test sources | Q-DX-07 real host/loader execution on Windows and Linux plus Linux DX evidence (CLI/Inspector/analyzer/template checks in their applicable scope), independently reviewed; no claim before runtime |
| S4-05 | Benchmark Suite completion | Agent 5 | Remaining event, interop, scheduler and reporting harnesses/specs, raw-result validator; every case labelled `NOT RUN` with no numbers | Only after permission: build and measure; otherwise the suite remains NOT RUN / NOT READY |
| S4-06 | Independent audit and acceptance matrix | Agent 6 | Complete acceptance matrix, evidence requirements, overclaim review and independent audit of Stage 4 implementation and records | Final audit only after all required runtime gates and logs exist |

The Lead owns the Stage 4 plan, the shared task board, integration and local
commits, keeps one heavy slot at a time when heavy work is eventually allowed,
and reports to the owner every 10–15 minutes.

## Gate status (not a runtime claim)

| Gate | Implementation | Static check | Runtime | Acceptance |
|---|---|---|---|---|
| S4-01 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-02 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-03 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-04 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-05 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-06 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |

The only accepted baseline is Stage 3 Q-01..Q-05 (Q-05 witness-only, Windows)
and DX Q-DX-03..Q-DX-06 (Windows). Linux Q-05, production registration,
multi-plugin native ON, DX Q-DX-07 and Linux DX remain open.

## Acceptance rules for Stage 4

- A gate is accepted only after its required Windows/Linux runtime evidence,
  independent audit and evidence labels are complete. Compile-only or static
  verification cannot produce a runtime pass.
- A reflection-driven witness cannot satisfy S4-01, S4-02 or S4-03. A
  single-owner witness cannot satisfy S4-02 or any multi-plugin native ON
  claim. S4-01 and S4-03 may use one real plugin only if it registers through the
  supported production path; S4-02 requires at least two distinct real plugin
  owners through that path.
- Benchmark results exist only as raw measured samples with the protocol and
  environment recorded. Missing, unrun or incomparable cases stay `NOT RUN` or
  `NOT COMPARABLE`; no synthetic number may be reported.
- Every implementation change is committed locally only after review; previous
  checkpoints, evidence and hashes are preserved. No push, merge, tag
  replacement or release is performed.
- The production registration path must be confirmed before any mass
  implementation of the 682 events is scheduled. Stage 4 planning of that work
  is allowed; execution of the expansion is not.

## Immediate static work packages

1. **Agent 1** — inspect the current reflection-dependent witness and host
   startup, define the smallest supported registration API and lifecycle hook,
   then implement that API and host binding with compile-time consumers. Do not
   modify dispatch semantics or generate 682 event implementations.
2. **Agent 2** — inspect the current runtime dispatch and lifecycle ownership,
   implement deterministic multi-owner ordering, cancellation and exception
   isolation, and add focused test sources. Preserve the legacy compatibility
   row and do not change production registration APIs owned by Agent 1.
3. **Agent 3** — make the witness runner platform-neutral and prepare the
   Linux native scenario. Preserve the Windows witness and its evidence; do
   not run Linux gates in this phase.
4. **Agent 4** — prepare real generated-plugin execution and reload/unload
   coverage for DX Q-DX-07. Use the extracted artifact path and host loader;
   keep runtime evidence NOT RUN.
5. **Agent 5** — finish the benchmark harness/reporting gaps and strengthen the
   raw-result and NOT-RUN guardrails without starting measurements.
6. **Agent 6** — build the Stage 4 acceptance matrix and audit the current
   commit/checkpoint/evidence state for scope, labels and overclaims.

## Transition to runtime

When the owner permits heavy work, the Lead will request the slot, run the
Windows and Linux gates one at a time with `--jobs 2`, preserve raw logs and
check sums, then request the independent final audit. Only then may a bounded
Stage 4 acceptance be recorded. None of these gates is currently authorised to
run.
