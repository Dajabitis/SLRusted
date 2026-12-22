# #77 Named stock-trigger oracle only (not run)

Fixture entry `custom_effect_tick_named_oracle` is an isolated source leaf; the
owner of the future combined test hub can register it under the same cfg as
the staged SDK2 test fixtures. Reuses exact Named `3d7a24f1` witness and
production Session update; fixture changes add strict manifest/backend and an
actual fractional expiry control. No #77 Greenfield registration or new ABI.

Use the future common approved no-network libtest product, not a separate
native compilation. On each OS, run three isolated cases with the exact Named
Host/SDK/nethost, approved PB1 files and a fresh witness directory and raw log:

  <candidate-libtest> --exact --ignored --nocapture --test-threads=1 slforge::tests::public_api::custom_effect_tick_named_oracle::installed_named_tick_interest_changes_during_real_heal

Use direct standard fixture variables `SLFORGE_PUBLIC_API_FIXTURE`,
`SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`, `SLRUSTED_TEST_DATA`, case
`SLFORGE_CUSTOM_EFFECT_TICK_NAMED_CASE` (add, dispose, idle), and
`SLFORGE_CUSTOM_EFFECT_TICK_NAMED_LOG` (fresh absolute path with existing
parent). Use the active SDK2 manifest for add/dispose and the SDK2 idle
manifest for idle. Reuse the current common SDK assembly:
`dotnet build <witness project> /p:SLForgeSdkPath=<exact built SDK DLL>`
only during the coordinated managed build pass.

Observes the real native apply/advance sequence, never a hand-emitted
callback. The Session's isolated authoritative periodic effect heals 20→24,
then 24→28 and expires after native heal→tick(remaining +0)→remove.
Duration .25 below the .5 cadence independently produces 28→30 and expiry
without a tick; duplicate/early advances are quiet. A later genuine effect
proves native delivery after managed retirement (30→34).
The active managed witness either adds a typed subscription synchronously
inside the first actual Heal and receives the same #77, or disposes its initial
token in that handler and does not receive the same #77. No initial Heal
listener in idle; independent native listener and normal stock state remain.
Exact native tick count 3, managed tick cost add=2/dispose=0/idle=0. Require
whole terminal CUSTOM_EFFECT_TICK_NAMED_PASS and one passing test, plus raw
receipt, branch/executable/closures and assets. FFI and allocations are not
measured here; an independently subscribed native observer requires ordinary
value construction, even when managed is idle.


## Experimental 672 dual-Host reference

This source daughter adds an installable comparison, but has not been built
or run. Register `custom_effect_tick_named_oracle` in the later combined Rust
test hub (same feature/architecture cfg as the other installed cases);
register `VerifyCustomEffectTickOffer()` in the managed cold test hub.
Use the common candidate libtest; do not make a per-route native build.

Current exact selector (supersedes the historical Named-only selector above):

  <candidate-libtest> --exact --ignored --nocapture --test-threads=1 slforge::tests::public_api::custom_effect_tick_named_oracle::installed_tick_interest_changes_during_real_heal

One process, fresh isolated scope and raw witness log for each row and OS.
Existing Named cases keep both private flags absent. For all Greenfield rows
the previously independent `SLFORGE_PRIVATE_CUSTOM_EFFECT_POST` must be `1`
to observe existing Removed. Only the new `SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK`
flag differs below.

| Case | Manifest | New flag | Native ticks | Managed tick costs |
|---|---|---|---:|---:|
| add | active | absent | 3 | 2 |
| dispose | active | absent | 3 | 0 |
| idle | idle | absent | 3 | 0 |
| green-add | active | 1 | 3 | 2 |
| green-dispose | active | 1 | 3 | 0 |
| green-idle | idle | 1 | 3 | 0 |
| green-off | active | absent | 3 | 0 |

The exact pass marker is CUSTOM_EFFECT_TICK_INSTALLED_PASS. Greenfield OFF
keeps a true active subscriber (added inside Heal) and the existing Removed
route while withholding only #77. Two full due intervals bracket the
same-tick subscription change; fractional expiry and an undrained/no-change
advance may not create extra callbacks. Native events continue after a real
owned Stop. The fresh fixture tests strict cold envelope/retirement too,
including malformed UTF-8 while live-but-idle; no original-client,
allocation or FFI counts are asserted.
