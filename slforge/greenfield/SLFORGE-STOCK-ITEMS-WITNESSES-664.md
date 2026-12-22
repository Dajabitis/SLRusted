# Stock items witness queue on the unified 664 candidate

Source-only transfer of ten exact test blobs from donor a2ae7b455ee504d4de44b2ca7f0b584546b9d45d /
tree 53f9d87faee8f300ae7c94148032f14592923f7b. Only two new registrations in the existing
Rust test hub. VerifyStockItemPostOffer was already registered; no managed hub change.
The stock cohort remains full 616 on the same candidate libtest; no ABI or route/SDK logic change.

| Routes | Exact test selector | Active SDK2 package | Idle SDK2 package |
| --- | --- | --- | --- |
| #66 JailbirdAttacked, #67 JailbirdExploded | slforge::tests::public_api::jailbird_named_fixture::installed_named_jailbird_delivers_attacks_and_broken_charge_explosion | witness.local.jailbird-named / JailbirdNamedWitness.dll / jailbird-active.json -> plugin.json / JailbirdActiveProbe | jailbird-idle.json -> plugin.json / JailbirdIdleProbe |
| #72 MicroHidExploded, #73 MicroHidWindDown | slforge::tests::public_api::microhid_named_fixture::installed_named_microhid_explosion_and_winddown_are_distinct | witness.local.microhid-named / MicroHidNamedWitness.dll / plugin.json / MicroHidNamedProbe | plugin-idle.json -> plugin.json / MicroHidNamedIdleProbe |

Each selector uses --exact --ignored --nocapture --test-threads=1 in its own
fresh guarded process and scope from the same pinned candidate libtest. Use
SLFORGE_JAILBIRD_CASE / SLFORGE_JAILBIRD_LOG or
SLFORGE_MICROHID_NAMED_CASE / SLFORGE_MICROHID_NAMED_LOG respectively.
Set SLFORGE_PRIVATE_STOCK_ITEM_POST=1 only for green and green-idle.

- Jailbird cases active, idle, off, green, green-idle, green-off. Named off is
  native-only (no installed CLR witness/trace); green-off is live Greenfield
  with the active manifest and no option. 17 native facts in every case;
  10 typed in active/green (9 attacks, 1 explosion), 0 typed/cost otherwise.
  Exact JAILBIRD_NAMED_POST_PASS; only Named active tests the real console reload.
- Micro-HID cases active, idle, green, green-idle, green-off. Greenfield OFF
  uses the active manifest, no option. 7 native facts in every case; 5 typed
  in active/green (2 explosions, 3 wind-downs), 0 typed/cost otherwise.
  Exact MICROHID_616_POST_PASS.
- Both keep native-positive after retirement, without claiming zero crossings
  in enabled idle. Pin the exact binary and host/SDK2/witness closure, active
  or idle manifest, approved PB1, case and guard/argv/exit/timeout/raw. No
  runtime, client, performance, Windows/Linux pass or promotion credit here.
