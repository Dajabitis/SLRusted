# Merge report

All nine branches had the common merge base
`7956bc30a3e548d09522faf6d81c502e75ddd92b`; their worktrees were clean before
integration. The local and remote audit branch both pointed to that commit.

| Branch | Original full HEAD | Merge commit | Current disposition |
|---|---|---|---|
| 01 profiling | `586bf6c4269e0ad50c2ee9e6a27ecb76bda7bd11` | `e37be0b38b3cc7b17d91aa6a6c76d4638aa7e21f` | NEEDS_FIX: optional tool; outstanding measurement defects |
| 03 infrastructure | `67e9aba2334548c02e4c0f963fb6013c0fb0866b` | `d0d7a61a694f294039b0967e058ead5ed39388c8` | ACCEPTED_WITH_LIMITATIONS |
| 08 gameplay allocations | `563a44a1d8ef49c2d3d13f27061dce2393a5c34c` | `3b1f05d6ce706d78f16dd6e8acaf5aa506dbd88f` | ACCEPTED_WITH_LIMITATIONS |
| 04 replication | `c38cc071b7ba1b335e2cfafbb38a04087dc8e93f` | `607722b49c818552e57f4e1bfdd72bba6afe474d` | NEEDS_FIX: additional invalidation and benchmark verification |
| 06 physics queries | `337cfc3668734a431276a57884cd7ffd063c3415` | `96b3939a6b5e76442eea534866b0f6fc06213197` | NEEDS_REAL_CLIENT_QA: boundary comparisons outstanding |
| 09 dirty tracking | `16f382c45d3f54927aa9be60d6ae6c051e704503` | `21a38831133e8404530960f31711b9d45d644410` | DEFERRED: source restored by `82076b90b6d3354a35202efa215e1db6fcb44d5f` |
| 05 transport | `a50040bd106cfea0452cb387f8de4c7a92af5024` | `bcd96c6dab24856f16039bd6211a3c3a9be526fb` | ACCEPTED_WITH_LIMITATIONS |
| 02 SLForge safety | `c0a501934b68947a8dfc279150d45214f5c5c718` | `5afb2c3dbcc73003d335bd290def0f706b16da84` | DEFERRED: source restored by `47d0a816211e266a15e398ee0df8357056c4b45a` |
| 07 Rapier parallel | `5e0f8fa77f53236808c539841b04d05e71173e5f` | `defbd801f2538817b83428dadc619cb123fc303f` | ACCEPTED_EXPERIMENTAL |

The only textual conflict occurred in `crates/slrusted/Cargo.toml`: profiling
features and the SLForge test dependency both appended sections. Both were
preserved in the merge, then the deferred SLForge change was restored to the
pre-merge state, retaining profiling. Other shared files merged automatically;
automatic textual merging is not evidence that semantic checks are complete.

Agent 05's report identifies `05992ca` as its code commit; its additional HEAD
commit updates documentation only. The original worktrees and branches were not
deleted. For changed files see `git diff --stat 7956bc3 <branch>`; source review,
test evidence and measurement limitations are documented separately.

The complete branch-only commit lists, newest first, are:

- 01: `586bf6c4269e0ad50c2ee9e6a27ecb76bda7bd11`, `c1bd3e13fbe292568bce8de8066dfa60178cf277`.
- 02: `c0a501934b68947a8dfc279150d45214f5c5c718`, `0c63bf870f4e519cd9170c310587b4b6f859203b`.
- 03: `67e9aba2334548c02e4c0f963fb6013c0fb0866b`.
- 04: `c38cc071b7ba1b335e2cfafbb38a04087dc8e93f`.
- 05: `a50040bd106cfea0452cb387f8de4c7a92af5024`, `05992ca10092d1016ebe98b6f389867d43eff710`.
- 06: `337cfc3668734a431276a57884cd7ffd063c3415`.
- 07: `5e0f8fa77f53236808c539841b04d05e71173e5f`, `3351e86761300367cac1eb92af83ba0e2e6a59b6`.
- 08: `563a44a1d8ef49c2d3d13f27061dce2393a5c34c`, `8fefdfae2d7c2cd08c47bf883533f0d85ee380e2`.
- 09: `16f382c45d3f54927aa9be60d6ae6c051e704503`.

`git diff --check` against the common base flags Markdown hard breaks consisting
of two trailing spaces in the original agent reports. These are preserved as
authored rather than silently rewriting the original reports; no code whitespace
problems were reported by that check.

The measured synthetic comparisons are documented separately; no whole-server
performance or memory comparison has been established.

## Scope, checks and attribution

The combined workload measurements in `benchmark-comparison.md` and
`physics-comparison.md` compare revisions containing several changes at once.
They cannot attribute a speedup, CPU delta or RAM delta to an individual branch;
those per-branch values remain **NOT_MEASURED**. The original branch reports list
their complete changed files and standalone results, whose limitations are noted
in this integration review.

| Direction | Main changed files or areas | Integration check and remaining risk |
|---|---|---|
| 01 profiling | `crates/sl-profiling/`, server feature and spans | Feature tests and Clippy pass; CPU-unit and thread-exit fixes added. Unbounded samples and misleading allocator/process-wait fields require fixes. |
| 02 SLForge safety | `slforge-inprocess/src/production.rs`, `slrusted/src/slforge.rs`, dependency | Source changes deferred; actual CLR and release lifecycle fixtures passed on the prior implementation, which still has unproven ownership and handle safety. |
| 03 infrastructure | `sl-config/src/reload.rs`, `session/movement.rs`, server loop, config example | Config and movement tests pass; initial poll spacing fixed. Same-size edit near reload remains a timing risk. |
| 04 replication | `mirror-proto/messages.rs`, `sl-net/{driver,server,world}.rs`, benchmark and server call site | Unit and common-workload checks pass; disconnect cache retention fixed. Full lifecycle and baseline-to-packed byte identity remain unproven. |
| 05 transport | `litenet/{host,udp}.rs`, `litenet/tests/limits.rs` | Limits suite and burst regression pass; resets count against the cap, but deterministic error injection and full burst/reliable coverage remain. |
| 06 physics queries | `sl-physics/{lib,bvh,math}.rs` | Physics unit suites pass; early-stop regression fixed. Boundary differential and official-client checks remain. |
| 07 Rapier parallel | `sl-physics/{Cargo.toml,dynamics.rs,dynamics/parallel.rs}`, physics example | Feature tests and same-binary mode measurements pass; zero-worker validation fixed. Experimental, disabled by default; CPU cost rises with workers. |
| 08 gameplay allocations | `sl-game/{effects,inventory,session}.rs`, `session/firearms.rs` | 462 library tests passed after merge and full workspace passed later. Scratch capacity after peak and lifecycle edge cases remain to be profiled. |
| 09 dirty tracking | `sl-game/{doors,generators,tesla}.rs` | Source changes deferred due to external mutation invalidation; original report and merge history are retained. |
