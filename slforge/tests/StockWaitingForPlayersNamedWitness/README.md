# Named stock lobby entry witness (SDK 2)

Compile `StockWaitingForPlayersNamedWitness.csproj` with the exact Named host's
SDK via `/p:SLForgeSdkPath=<dll>`. Stage only the fixture DLL and `plugin.json`
in an isolated plugin-root direct child. Pin PB1 schema, templates, mapgen,
assets and real colliders; set `SLRUSTED_TEST_DATA`, `SLFORGE_PUBLIC_API_FIXTURE`,
`SLFORGE_GAMEPLAY_HOST` and `SLFORGE_NETHOST`. Use fresh scoped data and an isolated
temporary directory. The old `SceneProbe` runner is not required.

    slforge::tests::public_api::waiting_for_players_fixture::waiting_for_players_stock_named_synchronous_start_and_replacement --exact --ignored --nocapture --test-threads=1

The no-socket Harness runs the stock scene builder and collision worker. It
tests collisions-before-Start and Start-before-collisions, withholds delivery
until both prerequisites, and compares native and typed scene IDs and restart
order. Repeated ticks and drains must not duplicate callbacks. After unload,
native delivery continues and managed rows/costs remain unchanged. This is
not a Greenfield or original-client run. Keep output, receipts and hashes
separate from the older lightweight lobby lifetime case.
