# Installed stock EffectStateChanged controls

Build the exact source's Named Host, Greenfield Host, SDK, and x64 little-endian libtest with `greenfield-game-interop`. Build StockEffectWitness against the pinned SDK via `SLForgeSdkPath`. Use a separate fixture directory, manifest and fresh log per process. Pin exact native executable, host closure, SDK, nethost, witness, and local stock Session data. Use the customary guarded, offline, no-socket execution slot. Leave unrelated experimental flags unset.

Selector: `slforge::tests::public_api::stock_effect_named_boot::installed_stock_effect_changed_named_control` with `--exact --ignored --nocapture`. Required environment: `SLFORGE_PUBLIC_API_FIXTURE`, `SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`, `SLRUSTED_TEST_DATA`, `SLFORGE_STOCK_EFFECT_LOG`, `SLFORGE_STOCK_EFFECT_CASE`. Fixture has `plugins`, `configs`, `data`; install one witness with its selected manifest. Use pinned pre-416 Greenfield (exact 32985930) for old arms, not a provider inferred old from its reported byte count.

| case | host | SLFORGE_PRIVATE_STOCK_EFFECT_STATE | witness manifest | score |
|---|---|---|---|---|
| named | Named | unset | plugin.json | active |
| green | current Greenfield | 1 | plugin.json | active |
| idle | current Greenfield | 1 | plugin-idle.json | silent |
| off | current Greenfield | unset | plugin.json | silent |
| old-off | pre-416 | unset | plugin.json | silent |
| old-requested | pre-416 | 1 | plugin.json | old-requested |

Capture stdout, stderr, integer exit in independent files, then use `score_installed.py --stdout PATH --stderr PATH --witness PATH --exit PATH --expected SCORE --case CASE`. Active uses the same stock MovementBoost setter, ticks and expiry in both hosts. It requires five charged typed-then-virtual facts, retained managed payload at stop, and a sixth native-only event after stop. Idle/off keep real native phase checks; their zero managed callbacks/cost do not prove zero Rust-to-CLR crossings in idle. Do not equate this evidence with coverage of other stock effects, role/visual side effects, CustomEffect routes, transport clients, or performance.
