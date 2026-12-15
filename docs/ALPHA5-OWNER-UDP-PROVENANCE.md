# Alpha 5 owner UDP integration provenance

This local integration applies only the crate delta 0a555b02..5db2434c4404840a208b49fb27c8b34e6cbb3be6 over verified parity 80260e3a9911e62d6e82623a5d25c6e22c7b4a9c, descended from e2af5183610d52ca3a4276e11558b07c21c927bf. The equivalent prerequisite patches already in e2af5183 were not replayed. The applied main.rs hunks select bounded owner ingress for default gameplay and keep event credit through owner dispatch; the optional network worker branch is not made default.

Source-slice verification (not a combined RC run):
- 5db2434c, Linux: ordinary default game-owner constructor, real UDP in a loopback-only isolated namespace, 1/1; marker OWNER_UDP_GAME_DEFAULT_RELIABLE_OK. Test log SHA-256 D2C6CBBC4B3FEEEBA480CDF216E47A7CB7391C2E0DB9C3F771476902C02F9EE2.
- 44c484ca, Linux: isolated loopback with deliberately reduced ordinary budget for continuation and terminal cleanup, 1/1; marker OWNER_UDP_LOOPBACK_ORDINARY_OK. Test log SHA-256 2230E2E830D3D2D8377D8883390359E32C11D64771328D4454AE5C7C52F83977.
- 5db2434c, Windows x64: fresh compilation checks for default and optional network worker passed. This is not a Windows UDP runtime check.

No game/server/stock-client or Central Server execution is implied. The combined suite, Windows release artifact verification and original client acceptance are separate gates.
