# SLForge API-first contract ledger

Wave 0, 15 Dec 2026. All owners start from acc08413cff768385b987f96c43b4a89a75ab591 (clean methods-only trial, NOT a promoted release). This is one integration register; a proposal is not an implemented capability.

## Provenance and evidence

- The common SHA includes 50b35c51 (accepted host repair), dad290a8 (embedded fixture), 1aab4674 (World), ddcf4352 (control) and b5f232cc (SDK). No reapplication. Control's unrelated untracked archive is excluded. No update to original branches.
- Local SHA-256 and length match the existing 5/5 pre-V1 and 7/7 trial manifest entries. The baseline EXE is 73ed30d2, its managed host and SDK are 50b35c51. The trial EXE, managed host, SDK and strict fixture are acc08413; its deliberately unrebuilt WireShapes consumer is 73ed30d2 (079F2292C7355CA04030C2EB0ABD14DA4EA171D65BFCBA3387FA324A5A2F2119). Keep these artifacts separate. See STATIC-PROVENANCE.md and V1-RELEASE-EXPERIMENT.md in their original local build receipt directories.
- Existing results.log at acc08413 records exit 0 for fmt, host-build, sdk, abi, v1-embedded and fog. Wave 0 ran no builds or tests. No result is carried forward as a PASS for changed code. No network process, client, full production datapack or deployment acceptance.

## Contract freeze

Host ABI 22 (Rust MANAGED_ABI_VERSION, managed EntryPoint.AbiVersion), generated fingerprint fnv1a64:7e64d02e966f7de4 on both sides, x86-64 C calling convention. GameTables.g.cs records 19 layouts and three tables: PlayerApiV1 7 slots/56 bytes, GameplayApiV1 75/600, WorldApiV1 15/120. EventKind 1..77, including BeforeDamage=5. Legacy u64 and extended interest512 paths remain unchanged. No new required slot, layout, ID, bit or fingerprint is allocated. Only owner 1 accepts ABI changes; regenerate and compare, never edit generated files by hand. Optional extensions must separately negotiate version, size and availability and explicitly reject unsupported consumers. Service schema hashes are independent of host ABI.

| Owner / worktree suffix / local branch | Contract boundary at Wave 0 | Required evidence before acceptance |
|---|---|---|
| 1 unified / integration/slforge-next-unified | Only integration writer. ABI freeze, optional extension review, artifact provenance. | Gate A existing methods-only V1; per-group review and controlled merges; Gate C demo; Gate D one-SHA release. |
| 2 public-sdk / feature/slforge-public-api-parity | Public C# and Rust facades, capability matrix with 5. Proposed sender-bound deferred commands via existing incarnation. Own Command and command initializer, not shared dispatch. | Real authoring example, no raw FFI, stale/absent sender and reload, no privilege changes. |
| 3 components / feature/slforge-unity-style-components | Typed server scene/Transform lifecycle. Own scene module and declaration. Registration with 7; no second authoritative world. No change to negotiated method lane. | Component disposal, stale generation, owner thread, cleanup with 6/7. |
| 4 patches / feature/slforge-native-patch | PatchRegistry is currently declarations only. Proposal: optional SetDamagePatchBridgeV1, ordinary standard game damage after BeforeDamage, before single authoritative commit. Isolate hooks from 7. | Deterministic order, opt-in and explicit failure, inactive baseline, unpatch, epoch retirement, invalid staged value cannot corrupt state. No security targets. |
| 5 compatibility / feature/slforge-compatibility-ir | Approved sample migration and adapters only. Use 2's matrix and 4's contract, not a second patch runtime. | Evidence for supported and unsupported semantics. ForgeIR is a separate deferred gate. |
| 6 world-runtime / feature/slforge-world-runtime | One physics/visual backend; single lifecycle shared with 3. No new WorldApiV1 slots. | Real batch, queries and cleanup; visual-only creates no bodies. Distinguish serialization from client evidence. |
| 7 native-runtime / feature/slforge-native-runtime-events | Native-only production lifecycle and registration. Existing optional SetNegotiatedServiceDispatchV1 is methods only; no strict event fallback. | No CoreCLR for Rust-only path, teardown and stale bindings; external loader and strict events separate gates. |

Worktree prefix D:\SLRusted-next-. Owners 1–6 observed clean at common SHA before edits; 7 pending assignment. All feature results NOT TESTED in this wave. Owner 1 coordinates shared files; use additive, named hooks only by agreement. Before accepting each group record SHA, diff status, ABI diff, actual test exits, missing/ignored counts, review and next blocker here.

## Queue and stopping conditions

Root allocates the single heavy Cargo slot, prioritizing 2–4. Shared D:\SLRusted-build-cache\target only; locked/offline, --jobs 2, no clean. C: 104.4 GiB, D: 83.2 GiB at preflight; recheck floors 25/50 GiB before builds.

Gate A: preserve old consumer; verify strict mismatch before mutation, no fallback, stale epoch before OnDisabled, 5004-byte retry exactly once and current binding/owner checks if affected. Gate B: accept only reviewed, scoped, locally committed groups. Gate C: public C#/Rust demo with explicit omissions, reload/unload and disabled baseline. Gate D: one clean source, actual Host/SDK/EXE, wrapper and data provenance, checksums, one strict workspace with skips accounted. Without positively verified loopback-only process isolation, STOP at static and embedded validation. Vanilla/custom x off/on, quit=0, client QA pending. No main, tags, push or external server.
