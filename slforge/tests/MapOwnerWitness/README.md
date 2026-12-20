# Installed Named Map capture witness (prepared, not executed)

Base portable SDK `3fc27aa768df3abc1311dddb92c5902f8348147d`. Only this
fixture directory is new. No Greenfield route, wire change or Native build.

## Admission

- Windows native ordinary `a35af50b662d713d1656742083360996de1adde1`,
  `D:\SLRusted-Alpha6-Pixel-Host-Loader-WorkerValidation-Acceptance\native\debug\slrusted.exe`,
  SHA `67ca925ace389f26f7cb6df89b290b26d93cbcb77add1820a3d6a9ed1446985a`.
  Same exact native passed ordinary Windows operation and scoped restart
  in `D:\SLRusted-Alpha6-Pixel-Loader-Packages-Combined-Evidence\restart-win-idle-02\success\receipt.json`.
  That prior run was **Greenfield lifecycle only**, not a Map witness.
- Named startup at a35 calls `set_gameplay_api(gameplay::table())`;
  its adapter resolves optional `SetGameplayApiV1`. The current portable
  candidate has no delta vs a35 in the Native gameplay implementation,
  Native managed-loader bridge or old Named implementation. The actual
  immutable Named input
  `D:\SLRusted-Alpha6-Pixel-Internal-Regression-Worker-ValidationPlan\managed\bin\SLForge.InProcess\release\SLForge.InProcess.dll`
  SHA `dc3744d1dce67a359bee15abbc88a13d4853d361c766467c35f569f1a6b88940`
  contains `SetGameplayApiV1` metadata. Exact managed source checks V1,
  aligned size and copies the table; symbol presence is **not** evidence
  of effective binding. The fixture checks actual positive GameplayApiV1
  under owner command execution.
- Once released to build, first run exact portable SDK unit pass (negative
  no-provider throws before FFI). Use its exact SDK DLL as the only switch
  in a private copy of the complete pinned Named product. Preserve/pin
  every unchanged Named DLL/deps/runtimeconfig; optionally switch SDK PDB
  only with the matching image. Check cached and loaded SDK path, SHA and
  managed ABI fingerprint before acceptance. No writing pinned products.
  The fixture project has no package dependency or project reference:
  offline .NET 8.0.419, .NET runtime 8.0.25, restore with clear-only feed,
  and set `-p:MapWitnessSdkAssembly=<exact SDK DLL path>`. Pin the obtained
  MapOwnerWitness.dll. Do not copy SDK into the package or shadow it.
- Reuse the tracked/proven Windows isolated restart supervisor pattern from
  `…restart-win-idle-02\combined-restart-adapted.py`, pin that source and
  record the precise adaptation (Named + one package + Map witness only).
  Existing Greenfield-specific roster/pin/scorer cannot be passed unmodified.
  New scratch appdata, pinned data (unchanged schema/world hashes), one
  isolated IPv4 loopback UDP listener, offline, listing/key refresh and
  metrics off; document exact config, nethost/runtime and process identity.
  Use `plugin.json` in one global directory:
  `{"id":"witness.local.map-owner","entryAssembly":"MapOwnerWitness.dll","entryType":"MapOwnerWitness","apiVersion":1}`.
  One native process, one package, no player, no live server/client, no
  Central, no second host, no writes beyond private scratch.

## Strict run and score

1. Wait ready plus exact positive Named roster (one witness) and the
   `before` line; record loopback-only process endpoints. If absent or
   blocked do not manually drain. The fixture enqueues once on enable, and
   the actual main loop drains within Named's published command GameApi.
2. Open one stdin `roundrestart` request, capture acknowledgement and a
   second real world readiness barrier. `RoundRestarted` is an after-only
   event; its handler enqueues, not directly reads the World. Require one
   `after` line following acknowledgement, with same PID, process creation
   identity, port and plugin generation. The old snapshot remains locally
   readable, but new capture rejects old room epoch and every old door
   (including reused ID/component if observed); do not require numeric ID
   reuse if the world happened not to reuse any door IDs. The fixture
   deliberately mutates no facility/build, and idle pickup count zero is
   authoritative, not a way to claim positive world pickup coverage.
3. Require serviced status on the same socket after restart; request
   `quit`, require disable once, exit 0, gone loopback listener/port reuse,
   pre/post hash and resource receipt. A limitation is not a pass: no
   `after`, failed stop, second launch, manual drain, stdout error,
   missing roster or pre/post ambiguity invalidates the run.
4. Save absolute argv, audited staged manifest, endpoint samples, PID
   create-time, ordering/commands/raw stdout/stderr, exits and resources.
   `score_witness.py <raw stdout> <staged SDK path> <lowercase SHA256>`
   validates phase identity/counts, resolved SDK bytes, adjacent worlds
   and positive capability. It does **not** replace the supervisor's PID/
   command/port/admission evidence. Full acceptance needs both. Actual
   per-call FFI counts and no-provider failure stay synthetic claims;
   this test proves real positive read/restart behavior, not Greenfield,
   performance, atomic world snapshot or gameplay client.

Footprint: one tiny managed library, one Named process, one controlled
round restart and two captures (three existing list protocols each).
Existing guard thresholds C≥25/D≥50 GiB, RAM≤90%; use fresh external
managed output with existing SDK and separate run scratch (data per exact
copy; no Cargo). This directory is source-only; no extraction, build,
launch or test has been done.
