# Q-DX-07 — host witness preparation

**Status: PREPARED, NOT RUN.** The sources below were added during Stage 4 while
the runtime slot was unavailable. No `.NET` build, test or harness run was
executed for this preparation, and no game or server was launched. Q-DX-07
remains **NOT RUN**; this note is not runtime evidence.

## What was prepared

A standalone witness under
[`slforge/tests/GeneratedPluginHostWitness`](../../../slforge/tests/GeneratedPluginHostWitness)
drives the existing host loader and managed plugin lifecycle with a generated
plugin:

1. read the manifest and pin `plugin.json` plus the entry DLL by SHA-256;
2. load the extracted sidecar package through the real
   `SidecarPackages.CaptureStandalone` + `PluginManager<Plugin>` path;
3. let the host instantiate and enable the generated entry type with
   `ManagedNotificationSession.Bind`, then check the active generation, ID,
   entry type, entry assembly and collectible load context;
4. reload the same ID through `PluginManager.Reload`, requiring a newer
   generation, a different instance, the old generation's lifetime cancelled and
   no retained retirement;
5. unload through `PluginManager.Unload`, requiring the reloaded lifetime to be
   cancelled, the active roster to be empty and no pending retirement.

The gate is reproducible from the ready `hello-world` template; it does not rely
on the old Q-DX-06 scratch directory.

| File | Purpose |
|---|---|
| [Program.cs](../../../slforge/tests/GeneratedPluginHostWitness/Program.cs) | Host witness and argument/identity guards. |
| [GeneratedPluginHostWitness.csproj](../../../slforge/tests/GeneratedPluginHostWitness/GeneratedPluginHostWitness.csproj) | References the host loader, managed host, package loader and SDK projects. |
| [run-sample.ps1](../../../slforge/tests/GeneratedPluginHostWitness/run-sample.ps1) | Future gate: generate a ready template, build it, extract the sidecar layout, pin both files, build the witness and run it. |

## Future runtime gate

Run from the `SLForge-DX` repository root, only when a runtime slot is approved.
Windows PowerShell 5.1 is sufficient and is the prepared Windows runner
(no PowerShell 7 install is required):

```powershell
powershell.exe -NoProfile -File slforge/tests/GeneratedPluginHostWitness/run-sample.ps1
```

The script generates `qdx07.hello` from the ready `hello-world` template into a
new temporary work directory, builds the generated plugin in Release, creates the
extracted `plugin.json` + entry DLL sidecar, computes both SHA-256 pins, builds
the witness and runs it. Use `-WorkDirectory <new-absolute-directory>` to choose
where the generated and built inputs are retained. Every native command is
checked; the gate fails on any non-zero exit. The witness prints
`QDX07_HOST_WITNESS_OK ...` only after load, managed reload and unload checks
pass.

To run the witness against an already generated, extracted and pinned package
(after the witness project has been built):

```powershell
dotnet run --project slforge/tests/GeneratedPluginHostWitness/GeneratedPluginHostWitness.csproj `
  -c Release -- --package <absolute-package-directory> `
  --manifest-sha256 <64-hex> --entry-sha256 <64-hex>
```

Only a recorded, successful execution of the approved gate may change Q-DX-07
from NOT RUN. The script itself performs heavy `.NET` work and must not be run
in a static-only phase.

A future Linux companion gate, including this host-witness path plus CLI,
Inspector, analyzer and ready-template checks, is prepared in
[LINUX-GATE-PREPARATION.md](LINUX-GATE-PREPARATION.md). It has not been executed;
Linux DX remains PENDING.

## NextGen registration integration point

Agent 1's supported registration API has not been ported to DX. The witness
currently exercises only the existing host loader, managed session lifecycle and
loader collectibility. The documented seam is at the `GameHost` construction in
[Program.cs](../../../slforge/tests/GeneratedPluginHostWitness/Program.cs): when
the supported registration route lands, compose it with
`ManagedNotificationSession.Bind` and assert the generated plugin's real
registration for the active generation. Do not add reflection or invent a
registration API to bridge the gap.

## Evidence limits and remaining Q-DX-07 work

- This preparation is **source-only**; it is not compiled or executed evidence.
- The witness uses no native game services table and invokes no game event
  callbacks. It does not demonstrate plugin behavior in a running game.
- It does not cover the native AfterDamage witness, NextGen registration,
  `.sfpkg` direct loading, custom roles or game/server startup.
- A green witness would prove only the recorded generated-package load and
  managed load/reload/unload path under the host loader. Q-DX-07 as a whole
  remains NOT RUN until the separately approved runtime evidence is recorded.
