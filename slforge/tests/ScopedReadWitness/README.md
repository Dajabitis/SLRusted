# Private Greenfield scoped roster and Map witness

Install exactly one package with the checked-in manifest, freshly built
`ScopedReadWitness.dll`, and no private SDK copy. Set
`-p:ScopedReadsSdkAssembly=<exact candidate SDK DLL>` to the same image
shipped with the exact candidate Greenfield host. Build the fixture and
candidate off-line and pin every input and output before running.

This private candidate appends Services prefix:
24 = original only; 32 = optional roster; 40/48 = still no Map;
56 = Map only if all three pointers are present; roster itself is optional.
Fields and offsets come from the single existing wire generator. The SDK
interface exposes `Plugin.Context.GameReads`, with explicit capabilities
and unsupported errors rather than an empty success for missing data.
Only the actual automatic owner-work phase can execute reads; OnEnabled
and wrong generation are denied, not redirected to Named.

Recommended acceptance sequence (not yet executed):

1. Exact generator previous-prefix and regenerated-source check.
2. Host.GameContracts `--scoped-native-list-copy`, `--feature-read-prefixes`,
   plus prior `--scoped-native-read-semantics`/Healed/startup. Old paired
   position/interest fixtures never offer a real list (explicit unavailable).
3. Cfg-enabled Rust test executable, pinned data and exact candidate DLLs:
   the normal null-context test, exact ignored
   `slforge::tests::public_api::map_reads_fixture::native_map_readers_use_real_greenfield_owner_scope`
   and then exact ignored
   `slforge::tests::public_api::scoped_game_reads_fixture::greenfield_scoped_game_reads_real_owner_work`.
   Use `--exact --ignored --nocapture --test-threads=1` for ignored tests;
   the positive installed witness requires a freshly staged manifest and
   the fixture above. Data inputs are schema, identities, mapgen, roles
   and items, same as the existing detached no-socket Harness. Set
   SLRUSTED_TEST_DATA, SLFORGE_PUBLIC_API_FIXTURE (plugins/configs/data),
   SLFORGE_GAMEPLAY_HOST and SLFORGE_NETHOST with existing pinned procedure.
4. Require the exact real owner-work receipt and marker: native seeded
   World host plus one joined player with exact native roster identities,
   native facility room epoch and door component, and actual seeded Medkit
   pickup identity. OnEnabled direct read denied; automatic owner-work
   executes and charges once; startup and stop clean. No ports/sockets,
   fallback or manual drain needed. Installed Named Map+restart comparison
   remains independent. No actual server restart, gameplay client,
   performance, release or default switch claimed.

No Cargo/.NET or runtime fixture has been run for this private Services
candidate at source preparation.
