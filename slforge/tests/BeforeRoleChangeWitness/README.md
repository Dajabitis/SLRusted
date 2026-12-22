# #6 role-decision acceptance (source only)

Use the actual current Rust libtest, matching managed Host closure and the SDK2 witness
built with `-p:BeforeRoleChangeSdkAssembly=<exact SDK2 DLL>`. Keep the old 576 and
new 584 Host closures distinct; pin the actual PE/managed DLLs, SDK, nethost/runtime,
witness PE, source commit/tree, and fixture data in the guarded runner before launching.
Independently read the exact witness PE's Module MVID with a metadata-only PE reader,
not from its runtime output; set `SLFORGE_BEFORE_ROLE_CHANGE_WITNESS_MVID` to that lowercase
GUID. The actual loaded assembly reports its entry/MVID/SDK version in both lifecycle
rows. This reinforces the external byte pins; MVID does not replace SHA-256 custody.

## Four installed gameplay arms

Selector `slforge::tests::public_api::before_role_change_boot::installed_before_role_change_preserves_real_veto_flags_and_death`.
One fresh process and fixture root per arm, `--exact --ignored --nocapture --test-threads=1`.
Strip inherited private SLForge switches. Use the existing offline fixture inputs
`SLFORGE_PUBLIC_API_FIXTURE`, `SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`,
`SLRUSTED_STRICT_FIXTURES=1`, pinned `SLRUSTED_TEST_DATA`, role case and one absolute
nonexistent `SLFORGE_BEFORE_ROLE_CHANGE_LOG` per process. Stage exactly one directory
`plugins/witness.local.before-role-change` with the exact witness DLL and the selected
tracked sidecar as `plugin.json`. Check the sidecar and PE independently before starting.

| Case | Backend/role flag | Entry |
|---|---|---|
| `named` | Named / unset | active |
| `green` | 584 / role flag 1 | active |
| `idle` | 584 / role flag 1 | idle |
| `off` | 584 / role flag unset | active, never idle |

Check one true test PASS, exit 0, not timed out, guard clean, exact role marker, and raw
witness rows with matching actual entry/MVID/SDK. OFF means the active subscriber really
loaded but did not receive any handler or attributed cost. Idle does not imply zero CLR
crossings. Core direct managed and native binder tests remain separate.

## Real older-provider control

Selector `slforge::tests::public_api::before_role_change_boot::installed_old_576_before_role_change_gate`.
Use the same new 584 native test executable with the genuinely exact older
`ec496bf2678b6ce73ef2fd54a83fbb54fb13a8c6` compiled full-576 GameHost closure, paired SDK2,
and the exact active role witness. Both cases set
`SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST=1`; only `old-on` sets
`SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE=1`; `old-off` leaves it unset. No reuse of current
584 with flags off or a shorter 560 Host for this evidence. Use separate fresh processes.
Both must produce exactly one witnessed actual enable/disable pair and the matching
`BEFORE_ROLE_CHANGE_OLD_576_PASS case=...` plus clean completion/guard.

Raw runner scoring is required: the native test can see Runtime None, but cannot prove
its cause from that value. Capture complete stdout/stderr separately, preserve actual
argv/chain/pins/exit/guard, and require these unique ordered lines on stdout after the
matching `BEFORE_ROLE_CHANGE_OLD_576_ATTEMPT`:

- `old-on`: `SLForge: started: 1 active, 0 refused.` → `SLForge disabled: explicit Greenfield BeforeRoleChange unsupported: expected negotiated >=584 and non-null +576` → `SLForge: greenfield shutdown acknowledged` → terminal PASS. No Greenfield startup-complete line, no Named fallback, no old-bound marker.
- `old-off`: same managed started line → one `SLForge: greenfield startup complete; managed routes: ...` → `BEFORE_ROLE_CHANGE_OLD_576_BOUND bytes=576 decision=false` → same native shutdown acknowledgement → terminal PASS. No unsupported diagnostic.

For both arms reject an extra Start/Stop/PASS, any incomplete/unacknowledged retirement,
missing/failed/fallback runtime, or a marker outside this process's captured output.
Hash all raw files and verify the same old closure and witness pins for both arms. Clean
startup refusal and exact Stop acknowledgement do not prove ALC collection, current
route handling, Named fallback compatibility, or original-client behavior.
