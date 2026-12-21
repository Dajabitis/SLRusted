# SCP outcome installed checks (test source, not a result)

The shared load-bearing assertions come from reviewed local Named references:
SCP-049 `4c785d8bf4fd5e2516146f402c105632a898e3ec`, SCP-914
`7e7de66241c2a0faf21411a7f17563288399ed0d`. Rebuild or byte-pin the exact SDK2
witnesses against the single current SDK; the historical `NamedWitness` name
for SCP-049 does not select a Host. Use the same approved combined candidate
native test binary, not a separate Rust compile per group.

The integration owner registers the two Rust modules under the same cfg as
the 632 fixtures: `scp049_resurrection_named_fixture` and
`scp914_outcome_named_boot`. `VerifyScpOutcomeOffers()` is the separate
GameContracts empty-roster check. It includes both pre-existing value suites,
but does not by itself prove installed game delivery.

## Run one isolated case per invocation

Set the ordinary offline fixture inputs `SLFORGE_PUBLIC_API_FIXTURE`,
`SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`, `SLRUSTED_TEST_DATA`, plus one
fresh absolute witness log in an existing directory and one staged witness
with its matching exact manifest. Do not mix the products across attempts.
The fixture itself verifies the live backend; Greenfield absence does not
fall back to Named or earn a PASS.

Invoke the exact existing approved libtest executable as:

  <candidate-libtest> --exact --ignored --nocapture --test-threads=1 slforge::tests::public_api::scp049_resurrection_named_fixture::installed_scp049_resurrection_controls
  <candidate-libtest> --exact --ignored --nocapture --test-threads=1 slforge::tests::public_api::scp914_outcome_named_boot::installed_scp914_item_outcome_controls

| Route | Case/log environment | Active/idle/off (Named) | Greenfield cases | Private flag |
|---|---|---|---|---|
| SCP-049 resurrection | SLFORGE_SCP049_RESURRECTION_CASE / SLFORGE_SCP049_RESURRECTION_LOG | active / idle / off | green / green-idle / green-off | SLFORGE_PRIVATE_SCP049_RESURRECTION_POST |
| SCP-914 item outcomes | SLFORGE_SCP914_OUTCOME_CASE / SLFORGE_SCP914_OUTCOME_LOG | named / named-idle / named-off | green / green-idle / green-off | SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME |

Set only the selected route flag to `1` for `green` and `green-idle`; absent
in the other cases. Active uses the active manifest `plugin.json`, idle uses
`plugin-idle.json`. Named off uses the disposed-subscription `plugin-off.json`.
**Greenfield off uses the active `plugin.json`** with the real live backend
and no flag. Existing Named reload/unload is not represented as a successful
Greenfield command. Both run a real positive native control after full Stop.

SCP-049 checks the stock packet/RPC subroutine, actual eligible spectator,
distinct captured doctor and newly materialized SCP-049-2 life, pre-commit
veto/corpse retention, callback order, no duplicate gameplay delivery and
normal consumed corpse. Terminal `SCP049_RESURRECTION_INSTALLED_PASS` requires
3 native, 2 managed in active and 0 in inactive; lifecycle rows differ:
Named active/idle 4, disposed 6, Greenfield all 2.

SCP-914 checks real machine world/held/inventory conversion, exact ordered
result variants, retained ID, ammo conservation and spill, no empty-cycle
callback and consumed input with zero outputs, native item facts before cycle
completion, copied event observed from the actual owner queue **after native
return**, and no replay. Greenfield uses the real command-phase pump, not the
unsupported Named text drain/reload/unload. Its active case exercises a real
second pending item outcome which is charged but must not run after shutdown.
Terminal `SCP914_OUTCOME_INSTALLED` and detailed `SCP914_OUTCOME_COSTS` require
Native/typed/handler charges Named active 10/7/8, Greenfield active 8/6/7,
all inactive 7/0/0. Active and idle counts are intentionally not pooled.

Collect exact native executable, host/.NET closure, SDK/witness/manifest and
PB1 leaf SHA256; exact argv, stdout/stderr, exit, timeout and guarded resource
receipt from the common test owner. Require two complete operating-system
receipts before claiming acceptance; no original-client or performance
claims from these offline functional tests.
