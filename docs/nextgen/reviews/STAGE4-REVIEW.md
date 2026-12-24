# Stage 4 Independent Review — Initial Baseline, Pre-Commit Static Audit and Delta Re-Audit

Status: **INITIAL BASELINE PASS; PRE-COMMIT STATIC AUDIT PASS after the task-56
re-audit (F-6..F-9 resolved) — static-only local preparation commits are
acceptable. No Stage 4 gate is accepted.** Static only.
Reviewed: 2026-12-23 (MSK) by `review-integration` (Agent 6), independent of the
Stage 4 implementers. Shared tasks: `task-51` (initial baseline), `task-54`
(pre-commit static audit) and `task-56` (delta re-audit); all read-only with
respect to code.
Companion matrix: `../STAGE4-ACCEPTANCE-MATRIX.md`.

Second pass: the Lead's clarifications of 2026-12-23 for F-1, F-2 and F-3 are
incorporated below and the findings are marked resolved. The implementation
baseline remains `e630e41e`.

Third pass (task-54): static audit of the Stage 4 implementation, test and
witness files in the current uncommitted tree. No build, test, witness, game or
server was run, and no code or acceptance evidence was edited. The gate evidence
bar in the matrix is unchanged.

Fourth pass (task-56): delta re-audit of the fixes for F-6..F-9. The same heads
were current; no commit, build, test or run occurred. The re-audit found one
additional real-owner test file and corrected documentation, with no new defect.
This pass also edited no code, test, benchmark, build output or evidence.

Baseline: `feature/slforge-nextgen` at `e630e41e`; DX `feature/slforge-dx` at
`86019867`; Benchmark `feature/slforge-bench` at `b9e60ccf`. The NextGen worktree
was clean when the audit began. The accepted baseline remains the bounded Stage 3
Q-01..Q-05 acceptance and the bounded DX Q-DX-03..Q-DX-06 acceptance.

## Scope and method

Read-only review of the repository and acceptance records. I did not run
`dotnet` or `cargo`, did not launch a game or server, did not edit code, and did
not commit, merge, push or release. The only files I added are this report and
the Stage 4 acceptance matrix. This baseline predates Stage 4 implementation:
nothing below accepts an unlanded or unexecuted gate.

Inspected: `docs/nextgen/STAGE4-PLAN.md`, `docs/nextgen/ACCEPTANCE.md`,
`docs/nextgen/PROGRESS.md`, `docs/nextgen/PROJECT-STATE.md`,
`docs/nextgen/AGENT-STATUS.md`,
`D:\SLRusted-Coordination\SLForge-DX\docs\dx\status\ACCEPTANCE.md`, git refs,
commit objects, branch topology, remotes and the evidence roots under
`D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\`.

## Overall verdict

**PASS for the initial baseline state; NOT ACCEPTED for Stage 4 as a whole.**
All Stage 4 gates S4-01..S4-05 remain unimplemented, unrun and not accepted at
the audited commit. S4-06's initial static baseline deliverable is this matrix
and review; its final audit has not happened. This is consistent with
`STAGE4-PLAN.md` and is not a deficiency by itself.

No full-production, push, merge, release or public-activation claim was found.

### Post-snapshot note

At the time of the second pass, after the audited snapshot, the Lead amended the
plan and status records and new uncommitted Stage 4 test and witness files
appeared in the nextgen worktree (including a modified native-witness script and
new dispatch-test, witness-runner and scenario-manifest files). Those files are
not part of the audited `e630e41e` baseline and are neither evidence nor
acceptance for any gate. The second-pass update read only the Lead's
clarification text in the plan and status records. The third pass below reviews
the then-uncommitted files for static compliance only. A later audit must still
use a committed, identified source state and fresh evidence. The baseline
assertions remain scoped to the audit snapshot.

## Pre-commit static audit (task-54, re-audited under task-56)

Reviewed the uncommitted Stage 4 trees over the unchanged heads: NextGen
`e630e41e` (`feature/slforge-nextgen`), DX `86019867` (`feature/slforge-dx`) and
Benchmark `b9e60ccf` (`feature/slforge-bench`). The NextGen diff adds the
registration service, multi-plugin tests and native-witness changes; DX adds the
host-witness and Linux-gate preparation; Benchmark adds the prepared harness,
reporting and documentation set. This pass did not compile, test, run or commit
any of it.

### Verdict (as re-audited under task-56)

**Ready for static-only local preparation commits. No Stage 4 gate is accepted.**
The task-54 position was "does not clear" while F-6 and F-7 were open. The
task-56 delta confirms that F-6 is fixed, F-7 is answered by real-owner tests,
F-8 and F-9 are corrected and no new defect was found. The tree may be committed
locally as static Stage 4 preparation with every gate still marked
`IMPLEMENTED` / `PREPARED`, `NOT RUN` and `NOT ACCEPTED`. Build evidence, runtime
execution and the final independent audit are still required before any
acceptance. This review authorizes no push, merge or release.

### Pre-commit gate position

| Gate | Implementation (static) | Build/runtime | Acceptance |
|---|---|---|---|
| S4-01 | IMPLEMENTED, uncommitted; supported service and host tests; F-6 fixed | BUILD NOT RUN; RUNTIME NOT RUN | NOT ACCEPTED |
| S4-02 | IMPLEMENTED — supported-service host tests with two real plugin owners; F-7 fixed | BUILD NOT RUN; RUNTIME NOT RUN | NOT ACCEPTED |
| S4-03 | IMPLEMENTED (single real plugin via supported service; 5-phase verifier) | BUILD NOT RUN; RUNTIME NOT RUN | NOT ACCEPTED |
| S4-04 | PREPARED — DX host/loader witness; Linux gate script; registration seam documented | BUILD NOT RUN; RUNTIME NOT RUN | NOT ACCEPTED |
| S4-05 | PREPARED — 4 manifests, 23 cases, all NOT RUN / NOT COMPARABLE | BUILD NOT RUN; RUNTIME NOT RUN | NOT READY / NOT ACCEPTED |
| S4-06 | This pre-commit review/re-audit; final audit pending | Not applicable | NOT ACCEPTED |

### Static checks

- **S4-01 registration.** `INextGenPluginRegistration` /
  `NextGenPluginRegistration` publish a supported plugin-facing service;
  `ManagedNotificationSession.Enable` registers it only during enable and
  `CleanOwnedResources` disposes/revokes it. `GameHost` creates the NextGen
  routes only after activation succeeds, and the service binds handlers to the
  loader-assigned plugin identity and generation. The new host-level tests use
  `GameHost.ForTests` and load real SDK plugins; no reflection is used to find
  the bridge or host. F-6 is fixed: all four `EventHandler<T>` references in the
  service are now fully qualified as
  `SLForge.NextGen.Runtime.Events.EventHandler<T>`. No build was run, so the
  compile result is still not empirically verified. The direct host E2E
  legacy-probe tests and the new registration tests are not themselves a
  production acceptance record.
- **S4-02 dispatch tests.** The new `TwoRealPluginRegistrationTests` loads two
  distinct real SDK plugin classes through `GameHost` in each scenario and
  registers all NextGen handlers only through
  `Context.Services.Get<INextGenPluginRegistration>()`. Its five tests cover
  equal-priority ordering, a veto crossing owners, a faulting owner rolling back
  while the later owner survives, unload/reload isolation, and post-route fault
  and unload/reload isolation. It asserts the production handler inventory shows
  the real owners and generations. The older `MultiPluginDispatchTests` still
  contains synthetic-owner unit tests; it is not the S4-02 acceptance basis.
  The new tests use the production loader and test-host entry point, not a
  synthetic `EventOwner`, and no reflection discovers the host or registration
  services; type resolution in the test image is the ordinary loader path. The
  static evidence gap in F-7 is resolved. These tests have not been run, so no
  runtime evidence exists.
- **S4-03 native witness and verifier.** The witness obtains the registration
  service from context, requires both NextGen routes, registers through it and
  emits the `registration` marker before `ready`; no reflection is used. The
  verifier requires the registration marker and five phases, pins the shared
  NextGen runtime/contracts, and rejects the old reflection witness. The
  Stage 3 scenario remains retained; the Stage 4 scenario is prepared and
  `NOT RUN`. No Stage 4 native evidence was produced. F-8 is corrected: the
  document now limits the single-plugin command to S4-01/S4-03 and reserves the
  two-owner scenario for S4-02.
- **S4-04 DX preparation.** The DX host witness loads, reloads and unloads a
  generated plugin through `GameHost`/`ManagedNotificationSession.Bind`; no
  reflection is used. `QDX07-PREPARATION.md` explicitly states that the witness
  does not use the NextGen registration service, does not invoke game callbacks
  and is source-only. The Linux gate script lists CLI, Inspector, DX check,
  analyzer, template and host-witness stages but has not been executed. Q-DX-07
  and Linux DX remain `NOT RUN`; no overclaim was found. See F-10.
- **S4-05 benchmark.** Four manifests contain 23 cases; every case is `NOT RUN`
  and `NOT COMPARABLE`, with zero `MEASURED` cases. The reporting tool guards
  against reporting non-`MEASURED` data and against `MEASURED` results marked
  `NOT COMPARABLE`. No measurement result, speedup or regression claim was
  found. The harnesses were not compiled or run. F-9 is corrected: both the
  benchmark README and the acceptance record now call the lifecycle manifest a
  7-case manifest.
- **Preservation and non-claims.** Stage 1/2/3 and PB1 checkpoints still peel to
  the expected commits; the four local commits remain on their branches; there
  are no remotes or upstreams, no merges and no push, release or
  full-production claim. The acceptance archive still has only the `dx` and
  `stage3-windows` roots; the newest file under the Stage 3 root is dated
  2026-12-23 22:36:35 local time, before the Stage 4 plan commit at 22:41:18.
  No Stage 3 accepted evidence or Sem tree was modified by this pass; I wrote
  only under `docs/nextgen/`.

## Post-acceptance state audit

| Check | Result | Evidence |
|---|---|---|
| Stage 1 checkpoint preserved | **PASS** | Tag `stage1-checkpoint-f826636f` peels to `f826636f2fafcb237035905b9840e8243fa89d52`. |
| Stage 2 checkpoint preserved | **PASS** | Tag `stage2-checkpoint-74de9019` peels to `74de9019a525ac3105ad42806b54e19f91921340`. |
| Stage 3 checkpoint preserved | **PASS** | Tag `stage3-checkpoint-27a03f93` peels to `27a03f9344a3e44c0af7ec8b900eff2ea3d4777e`. |
| PB1 checkpoint preserved | **PASS** | Branch `checkpoint/pb1-physics-4068d9c4` resolves to `4068d9c42ca4d4aae4219bc73007d18a9b3327c6`. |
| Stage 3 acceptance commit is local | **PASS** | `6a608dae` (parent `27a03f93`) is on `feature/slforge-nextgen`. |
| Stage 4 plan commit is local | **PASS** | `e630e41e` (parent `6a608dae`) is the current `feature/slforge-nextgen` HEAD. |
| DX acceptance implementation commit is local | **PASS** | `364160d1` (parent `b9e60ccf`) is on `feature/slforge-dx`. |
| DX acceptance/handoff record is local | **PASS** | `86019867` (parent `364160d1`) is the current `feature/slforge-dx` HEAD. |
| No merge in the reviewed chain | **PASS** | `git log --merges 27a03f93..e630e41e` is empty; all four Stage 3/DX/Stage 4 commits are single-parent. The branches remain separate. |
| No push evidence | **PASS (local scope)** | No remote is configured, there is no upstream for `feature/slforge-nextgen`, and `refs/remotes` is empty. Remote-side absence cannot be independently queried from this repository. |
| No release or tag replacement on the new commits | **PASS** | No tag points at `6a608dae`, `364160d1`, `e630e41e` or `86019867`; the older checkpoint tags remain present. |
| No full-production claim | **PASS** | The acceptance records explicitly limit Stage 3 and DX to their recorded scopes; `STAGE4-PLAN.md` lists production/public activation as out of scope. A keyword scan found only the bounded/negated statements. |
| Heavy slot released | **PASS (recorded policy)** | `STAGE4-PLAN.md` records release to Sem for Linux Full10; `PROGRESS.md` and `PROJECT-STATE.md` repeat that the Stage 4 gates remain unrun. No Stage 4 runtime logs were present. This is a documented policy state, not an independently observable scheduler fact. |
| Stage 4 implementation not yet landed | **PASS / baseline** | At `e630e41e` no Stage 4 implementation exists; S4-01..S4-05 are not started. Unlanded work is excluded from acceptance. |
| Evidence root not replaced by Stage 4 | **PASS (observed)** | The acceptance archive contains only the `dx` and `stage3-windows` roots; no Stage 4 evidence directory exists. |

Git is local to three linked worktrees (`SLForge-NextGen`, `SLForge-DX`,
`SLForge-Bench`) without remotes. The four commits named in the Stage 4 handoff
are all present with the expected parent relationships and are reachable from
their local branches.

## Stage 4 gate position — initial baseline (`e630e41e`)

| Gate | Implementation | Static | Runtime | Acceptance |
|---|---|---|---|---|
| S4-01 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-02 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-03 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-04 | NOT STARTED | NOT RUN | NOT RUN | NOT ACCEPTED |
| S4-05 | NOT STARTED | NOT RUN | NOT READY | NOT ACCEPTED |
| S4-06 | Initial baseline deliverable only | This matrix/review | Final audit NOT RUN | NOT ACCEPTED |

The initial baseline is not a waiver of any runtime requirement. No compile,
static check or Stage 3 witness result may be promoted to a Stage 4 runtime
pass. Linux Q-05, supported production registration, multi-owner dispatch, DX
Q-DX-07 at host level and all benchmark measurements remain open.

## Findings

| ID | Severity | Status | Finding and required action |
|---|---|---|---|
| F-1 | **MEDIUM** | **RESOLVED** | The Lead amended `STAGE4-PLAN.md`: reflection-driven evidence cannot satisfy S4-01, S4-02 or S4-03; S4-01 and S4-03 may use one real plugin through the supported production registration path; S4-02 requires at least two distinct real plugin owners through that path. The matrix now records this rule. |
| F-2 | **LOW** | **RESOLVED** | `PROGRESS.md` now records local commit `6a608dae` at line 11 and in its acceptance position, and `AGENT-STATUS.md` records the commit in the Lead row. The Lead directed this finding to be closed. A residual non-blocking wording remains in the out-of-scope bullet at `PROGRESS.md` lines 137–138 (“remain in the working tree”); it does not change the recorded commit status. |
| F-3 | **LOW** | **RESOLVED** | The Lead amended `STAGE4-PLAN.md` so S4-04 requires Q-DX-07 host/loader execution on Windows and Linux plus Linux DX evidence (CLI, Inspector, analyzer and template checks in their applicable scope). The matrix now requires both platforms and the added Linux evidence; a Windows-only result is insufficient. |
| F-4 | **INFO** | NOTE | Push exclusion is verified only at the local level: no remote or upstream exists. If the final report claims global absence of a push, that claim needs a remote-side check; no such check was possible or attempted here. |
| F-5 | **INFO** | NOTE | The heavy-slot release is a written policy; the scheduler state is external and was not independently inspected. No Stage 4 runtime evidence exists, which is consistent with the static phase. |
| F-6 | **HIGH** | **RESOLVED** | Task-56 verification: all four references at `NextGenPluginRegistration.cs` lines 36, 45, 91 and 107 are now fully qualified as `SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs>` / `...<AfterDamageArgs>`. The source-level name ambiguity is removed. No build was permitted or run, so the fix is verified statically, not by compiler output. |
| F-7 | **HIGH** | **RESOLVED** | Task-56 verification: `TwoRealPluginRegistrationTests.cs` adds five scenarios. Each loads two distinct real SDK plugin classes through `GameHost` and registers every NextGen handler only through `Context.Services.Get<INextGenPluginRegistration>()`. Coverage includes ordering, veto, fault rollback/isolation, unload/reload and post-route fault/isolation. It creates no synthetic `EventOwner` and no reflection discovers the host, bridge or owner map. The static S4-02 evidence gap is closed; execution is still required for runtime evidence. |
| F-8 | **LOW** | **RESOLVED** | Task-56 verification: `S4-03-NATIVE-WITNESS.md` lines 144–147 now limit the single-plugin supported-registration command to S4-01/S4-03 and assign the two-owner scenario to S4-02. |
| F-9 | **LOW** | **RESOLVED** | Task-56 verification: `benchmarks/README.md:22` and `docs/bench/ACCEPTANCE.md:28` now state a 7-case lifecycle manifest; the total 23 cases remain correct. |
| F-10 | **INFO** | NOTE | The NextGen registration seam for Q-DX-07 is real but disclosed: `QDX07-PREPARATION.md:71–80` states the DX witness exercises only the loader/session and explicitly bars reflection or an invented registration API. Q-DX-07 and the Linux gate are still `NOT RUN`. Any future S4-04 claim that uses the host witness must account for this missing supported-registration coverage instead of treating the loader/session result as broader evidence. |

F-1 and F-3 are resolved by the Lead's plan amendments, and F-2 is closed by the
updated status records with the non-blocking `PROGRESS.md` wording nit noted
under F-2. The task-56 delta resolves F-6..F-9. F-10 remains an INFO note (the
disclosed DX registration seam), and F-4/F-5 remain local-scope notes. No new
defect and no runtime or acceptance overclaim were found. None of these findings
authorizes acceptance or implementation.

## Independent-review requirements for the final audit

The final audit must:

- confirm that S4-01..S4-03 use the supported registration path, not reflection
  or test-only ownership; S4-01 and S4-03 may use one real plugin through that
  path, while S4-02 must use at least two distinct real owners;
- inspect both Windows and required Linux evidence with raw logs, counts,
  freshness and hashes, and verify that required tests were not skipped;
- verify S4-02's distinct owners and lifecycle/isolation cases, S4-03's Linux
  native manifest and Windows rerun, and S4-04's real generated-plugin
  instantiation, enable, reload and unload on Windows and Linux plus its Linux
  DX evidence, with no mock substitution;
- verify S4-05's raw-result provenance and that every unmeasured case remains
  `NOT RUN` / `NOT READY`;
- check the final diff and that legacy compatibility behavior was preserved;
- confirm all findings are closed or explicitly carried, and that the final
  acceptance claims only the recorded evidence scope.

## Next steps

1. Commit the Stage 4 implementations and static preparation locally, as a
   static-only preparation commit. Keep every gate `IMPLEMENTED` / `PREPARED`,
   `NOT RUN` and `NOT ACCEPTED`; do not push, merge or release.
2. After the owner permits heavy work, build, then run the Windows/Linux gates
   one at a time with raw logs and hashes. The build must confirm the F-6 fix;
   S4-02 must execute the two-real-plugin tests; S4-04 requires both platforms
   and Linux DX evidence.
3. Request the independent final audit only after those records exist; this
   baseline and pre-commit re-audit cannot and do not accept any Stage 4 gate.
