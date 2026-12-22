# Installed Named command phase fixture (unbuilt)

Compile CommandPhaseWitness.csproj against the exact integrated candidate SDK DLL
using `/p:SLForgeSdkPath=<dll>`, not against a donor or pinned old release. Build
with SDK 8.0.419, clear package sources and an isolated artifact directory. Build
and pin the matching exact Named Host runtime configuration, deps and SDK as
well. No Greenfield arm: it does not yet expose the command ingress.

Fixture root for `SLFORGE_PUBLIC_API_FIXTURE`: fresh empty plugins/, configs/,
data/, and manual/first plus manual/second each containing the same pinned
CommandPhaseWitness.dll and its matching tracked plugin.json (only the DLL and
package manifest). `SLFORGE_COMMAND_PHASE_LOG`: absolute nonexistent file inside
the fresh root. Set `SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`,
`SLRUSTED_TEST_DATA` to pinned local paths. Existing public-api fixture also
needs schema/schema.json, world/{identities,mapgen,roles,items}.json. Ensure no
unrelated plugin in auto scope and no competing test processes.

```
cargo test --locked --offline -p slrusted --bin slrusted slforge::tests::public_api::command_queue_fixture::installed_named_queued_command_admission_and_retirement -- --exact --ignored --nocapture
```

Actual native admin entry point calls both permission query and dispatch; no
hand-built PluginCommandAttempt. The test reuses the existing Named real CLR,
connected local player handle, scope publication and owner-drain helper. It
forces a first-loaded claimant with a lexically later plugin ID, checks that
built-in tps shadows a plugin and permission refusal does not fall through,
and compares ordered callback markers, live owner sender resolution,
one owner_work cost per delivered item, discarded pending work on unload and
later claim by the remaining public plugin. This calls the existing production
drain command from the headless harness, not a continuous server-tick test.
No assertion of Greenfield parity or deployment readiness.
