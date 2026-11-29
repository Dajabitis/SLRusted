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

No reliable integrated performance or RAM comparison has yet been established.
