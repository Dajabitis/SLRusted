# Fuzz and property-test results

The `sl-fuzz` crate runs reproducible stable-Rust property tests and a synthetic corpus. Its
commands, seed controls, persistence and limitations are in [fuzz/README.md](../fuzz/README.md).

On 2026-11-27 in the verification worktree:

| Check | Result |
|---|---|
| 21 decoder properties | Passed with the default fixed seed and 2048 successful cases per property |
| Schema-aware identity decoder | Passed 128 generated inputs against the local extracted schema and both required prefabs |
| Schema-dependent regression case | Passed against the local extraction |
| Fragmented reliable transport | 512 cases passed with two synthetic peers, 0–25% simulated loss, jitter and duplicates in both directions |

The property run includes malformed/unknown Mirror messages, truncated strings and batches,
Command envelope round trips and a sequence of LiteNetLib datagrams. A failure should be
minimized by proptest and persisted beside the test; only synthetic, non-sensitive regressions
may be committed. The run found no new server protocol defect; the corrected fuzz harness
itself now starts each decoder at the beginning of the input and honors case-count overrides.

These results do not establish an absence of hangs or unbounded allocation. They do not cover
all gameplay Commands, every multi-fragment session, production authentication, RPC recipients,
large arbitrary payloads or all extracted schemas. No cargo-fuzz/libFuzzer target or sanitizer
run is currently provided. Asset-dependent tests skip when the default extraction is absent.
