# Semantic conflicts and decisions

- Dirty tracking assumes all relevant door and Tesla writes pass through its
  cache-aware APIs. `World` also allows direct SyncVar mutations; no mechanism
  guarantees these wake sleeping objects. The branch's gameplay files were
  restored to their pre-merge versions pending a tested invalidation mechanism.
- The SLForge safety branch changes context ownership and callback gating, but
  unresolved overlapping server references, repeated start, pointer contracts,
  buffer validation and handle lifecycle prevent a safety acceptance. Its code
  was restored to the pre-merge version. This is a deferral, not a certification
  of the older implementation.
- The replication benchmark's missing player registration invalidates the
  claimed observer-fan-out comparison on both baseline and optimized trees.
- Feature unification makes an experimental Rapier build different even in its
  sequential runtime mode. Default production has no `rapier-parallel` feature;
  it must not be compared as if the two binaries had identical compiled code.
- Profiling feature output is not a complete allocation or copying census;
  collection currently has no memory bound and the external process wait field
  is invalid for multithreaded workloads.
- Config polling delays observation of file changes; an edit between the last
  gated mtime check and reload is not necessarily detected before that reload.

See `source-review.md` and `round-1-5-backlog.md` for details and follow-up.
