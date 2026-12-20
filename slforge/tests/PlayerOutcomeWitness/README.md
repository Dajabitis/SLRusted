# Actual installed RoleChanged/PlayerDied post-fact witness (unrun)

Build exact Named and Game against the same candidate SDK in one offline graph.
Build this fixture /p:PlayerOutcomeSdkAssembly=<exact SDK DLL>; fresh plugin
scope with manifest, new empty configs/data, pinned nethost and PB1 data.
Set usual SLFORGE_PUBLIC_API_FIXTURE/SLFORGE_GAMEPLAY_HOST/SLFORGE_NETHOST/
SLRUSTED_TEST_DATA and absolute new SLFORGE_PLAYER_OUTCOME_LOG file. Select
SLFORGE_PLAYER_OUTCOME_CASE and the exact native test:

    cargo +1.99.1 test --locked --offline --no-run --message-format=json -p slrusted --bin slrusted --features greenfield-game-interop
    <test EXE> slforge::tests::public_api::player_outcome_post_boot::installed_player_outcomes_keep_native_order --ignored --exact --nocapture --test-threads=1

Arms named/current Greenfield green/green-idle/green-off and pinned independent
old Greenfield old-off/old-requested (pre-392). Clear all opt-ins; set
SLFORGE_PRIVATE_PLAYER_OUTCOME_POST=1 only on green, green-idle, old-requested.
Idle uses plugin-idle.json renamed plugin.json. Require fresh exact raw stages
and one exit-0 selected test. Refusal arm separately needs the precise
"private Greenfield player outcome post cohort requested but its full event prefix is unsupported"
diagnostic, not merely the fixture marker. This has stock role change, same-role,
two actual real damage deaths (one connected attacker, one absent), role following
death and then a provisional handle-less Session role. There is no live SDK
lookup proof; shape rules for an incomplete *present* attacker and older capacity
profiles are structural here, not a second gameplay producer or live client.
