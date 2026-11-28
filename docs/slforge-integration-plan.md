# Porting SLForge to the new SLRusted main

The SLForge branch and `D:/SLRusted-new-main` have unrelated Git histories. The inspected new
main was `2b0d15adb3f6d139703e8e20e2350825ca0fcbf5`. The root Cargo manifest matched the old
base, while `sl-net/src/server.rs`, `sl-game/src/session.rs` and `slrusted/src/main.rs` differed;
the session changes are substantial. A successful build on this branch does not prove that the
new server has the same integration points.

1. Preserve this branch and create an isolated checkout from the new main, without merging the
   old history or modifying that main checkout.
2. Port the SDK, host, bridge and tests as source changes in small reviewable groups. Reapply
   server event hooks against the new network and session code after inspecting their semantics.
3. Port module registration and service polling at safe points in the new server loop. Keep
   authoritative state in the new server's existing world and gameplay systems.
4. Run formatting, workspace checks, bridge and generated SDK tests, then an offline server and
   bot smoke test with locally supplied data. Document missing hooks and behavioral differences.
5. Review the resulting diff without adding extracted game assets, and leave merge or push to
   a separately authorized workflow.
