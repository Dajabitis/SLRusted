# SLForge: rollout and comparison gates

This plan describes work before the Greenfield backend can replace the default
Named backend. It does not record a new functional run or timing result.
The current candidate uses the [typed-only alpha contract](../../SLFORGE-CURRENT.md).
The pinned Embedded candidate `17fb1ea4` and previous releases are not changed.

## Event matrix

See the [current route matrix](../../slforge-event-current.csv), independently audited
at `fdcc8f7b` (tested production-equivalent source `d7546cf5`). It has 82
public route identities, including 77 stable numeric IDs. Greenfield implements
64: 35 have scoped typed-only runtime proof on both Windows and Linux, 28 have
historical-only evidence, and one (ADS) has no accepted parity result. Eighteen
remain unported; zero have switched by default or been removed from Named.
Exact e7795e1b accounts for 24 of the paired routes, including BeforeDamage,
the three independent inventory-state routes and six ItemLifecycle routes
(SCP-914 flag co-admission only). Its Named and Greenfield hosts both restarted
and terminated cleanly on each operating system. Five more routes (#34, #37,
#38, #39, #40) passed 25 cases and three controls per operating system. The Linux
libtest is exact `83f67d94`; Windows used equivalent production sources
`e32ef5bb` and `83f67d94`, with two test fixtures corrected. This does not
qualify the original game client. The
[pre-migration lookup](../../slforge-event-migration.csv) is a historical `f93adcc4`
source map, not current evidence. Stable IDs are never reassigned.

### Voice observation evidence custody (IDs 60, 61, 70)

Exact source `029a4a503b7d84de88c88b5d37cd17a2fd6c5f37`, tree
`75df1e29a143818cfd7bf67fac91d9710cef8284`. Recorded on the composition
`d4ce1ae88bbd8e7b85527a58d2bb240df1afd0e4`, whose non-doc tracked tree is
identical to the tested source; preceding BeforeDamage and #63 evidence
is unchanged.

- Windows 9/9:
  `D:/SLRusted-Coordination/Voice-Observations-528-Windows-Run-029a4a50-01/receipt.json`,
  SHA-256 `79EE58CCB5B81B5558F7CD0D69405E85E028A1F8CE8FBB27FC70C360AADA3199`.
- Linux 9/9 (case group `voice-528-runtime-01`):
  `D:/SLRusted-Coordination/Voice-Observations-528-Linux-Plan-029a4a50/candidate-029a4a503b7d/runtime-528-01/summary.json`,
  SHA-256 `820A11F93FDD9134AC6B204481BFAD9C0FF3B2406C573F9ECE5E61EE456B331A`.
  The sibling runtime admission SHA-256 is
  `31507BBDD1A1882551EB5661ED6CC00954DE214FEB35144BAFB4CA5AC5584818`
  and the native build receipt SHA-256 is
  `A7A54AB7FEBC54C9CB45F622437F64BB64D0FC741FF8AE0BC6B56E880B99EF1F`.

The two independent local no-socket Rust/C# runs agree in native event order
and typed witness output. Each Host's active arm had 11 native and 8 typed
rows (IDs 60/61/70: 3/2/3 typed, with three native-only after retirement).
Idle and Greenfield flag-off had 11 native, zero typed. Each stale-actor arm
delivered only three replacement facts; old queued identities were silent.
The old 504 offer explicitly refused the opt-in and acknowledged retirement.
The separate managed pointer test checked the 504/527/528 boundary and
retired callbacks. The three routes remain under the all-or-none private
`SLFORGE_PRIVATE_VOICE_OBSERVATIONS` flag. No audible relay, original-client
or authentication/stock-server conformance, throughput or latency, default
switch, or Named retirement was established by these cases.

### BeforeDamage evidence custody (ID 5)

- Exact e7795e1b Windows five-case PASS:
  D:/SLRusted-Coordination/BeforeDamage-Typed-Refresh-e7795e1b-01/installed-02/summary.json,
  SHA-256 1A6A86F24CAB4970028A585F2E9EFE8646A7DA0C4C086E71B68706C48BF6DE10.
  The original Windows attempt had a successful Named libtest but a red scorer:
  libtest prepended its exact selector banner to the first callback marker.
  The original immutable stdout (SHA-256 D261CB27BE6CFDD51E1FF1E4F938754416B096F031A24B98B0773E5D05E4D5FB)
  is in the sibling installed-01/named scope. The corrected scorer removes
  only that exact leading banner and requires a unique exact marker order.
  Named was rescored without a rerun; the other four cases used the same
  SDK2 witness from the single offline managed compile.
- Exact e7795e1b Linux physical run-id7 five-case PASS:
  D:/SLRusted-Coordination/BeforeDamage-Typed-Linux-e7795e1b-07/replay-before-damage-7/summary.json,
  SHA-256 697D4F3AF9BD1A28C7CD94166A5D56372F9C108C5AA6467358C06FCA49DB7B03.
  The headless Linux libtest and scorer ran in isolated namespaces against
  the paired portable witness; every scored tuple equals its Windows peer.
- Actual committed outcome, managed mutation/rollback, sticky earlier native
  veto, and terminal native-only damage all matched. The fault arm injects
  two malformed responses in the Rust test adapter after genuine managed
  return; that is not a plugin fault or a general FFI measurement. Idle showed
  three local decision crossings with zero managed charge; reserved/off
  showed zero crossings and charge. This provides evidence for ID 5 only at
  the e779 binaries, not at f9e and not for default switching or removal.

### Round observations 504: exact Windows and Linux

Windows f9e06e2c raw cohort summary SHA-256
3FCCECED40C49EF2DACED44C0FA8A4B0E6ADE42C56E0C856BC440F7615ABB0D2:
19/19, comprising 17 gameplay cases (including seven local offline loopback
cases), one explicit refusal by the checked e32 provider, and one managed
boundary. Native is exact f9e06e2c; the exact matched managed product is 787fae26.
Their source difference is only the Rust Lobby test assertion.

Linux f9e06e2c combined raw cohort summary SHA-256
3CF6B11D9AA1323C0F27FE4DFB131658040290E3C5EED647AD8378772F62AB8E:
19/19, comprising 17 gameplay cases (including seven isolated local offline
loopbacks), one explicit refusal by the checked pre-504 SDK2 provider, and
one managed boundary. Eight completed guard shards link the exact f9e native
and unchanged 787fae26 managed product. The frozen original Linux first
shard, run-id11, stopped on the host clock guard (clock moved back 2.058 s);
it contributes no passes to the combined receipt. The entire affected shard
was replayed successfully as run-id19.

Both OS runs verify #31 WaveSpawned, #62 RoundRestartRequested and the
existing, unnumbered WaitingForPlayersEntered optional Lobby route. They do
not reverify earlier paired routes at this source. #63 RoundRestarted remains
its separate existing route; a supportive ordering observation is not a new
matrix admission for #63.

The immutable earlier 787fae26 Windows wrapper summary remains FAIL, SHA-256
0E348D94FB53A1BD000D2D76FFF7374A58EC476D5388FFA771638385B7C1A0EC.
Its five red Lobby scopes saw a real replacement #63 before the new Lobby
preconditions were met, not an early new Lobby callback. f9e06e2c distinguishes
these edges and the repaired receipts retain strict absence of new-scene Lobby
before both prerequisites. No original-client, standalone ordinary-server
lifecycle, cutover or retirement claim is made for this 504 campaign.

### ItemLifecycle evidence custody

- Exact e7795e1b, IDs 17/18/20/23/24/25: Windows five-case summary SHA-256
  CD4DA26994478C38C3A4F4396F5EC9CE8740D5F6023934301BDE8FCB1CF8EA01.
- Linux physical run-id6: all five isolated gameplay libtests produced their
  one-test PASS with the same typed SDK2 witness. The frozen original wrapper
  summary remains FAIL, SHA-256
  0419CB08F4EE29527777F867D46234D105B47F76D1E3A5A3B83DAD9DD9554A7D.
  The scorer call omitted the environment argument: work expects
  (q, tag, mode, exe, tail, e, timeout), but received (..., tail, 35), so Python
  treated 35 as e and raised a missing-timeout TypeError before any scorer ran.
- A separate, offline Windows custody pass rehashed the original Linux logs
  and used the exact tracked scorer and catalogs, with no Linux gameplay rerun
  and no build. Independent five-case PASS receipt SHA-256
  CA47F25FDDB4E9813E2D4FC955A789D1BA54E92D93C4586A500B9545335408A5.
  Active cases each matched 12 ordered typed callbacks and their scoped cost;
  idle/off kept 12 native facts with no managed callback or charge. All five
  also showed a real native-only #17 after managed stop. This is neither a
  zero-FFI claim nor a retirement/default-switch result.

For a new event or a route status change, update its row in the same source
commit. Keep the last actually executed result distinct from inspected source,
future test recipes and a fixture-only ABI slot. Audit command, service, policy
and native-only hooks separately; they are not extra public event IDs.

### Related routes that still block retiring the complete legacy Host

- PluginCommandAttempt and PluginCommandListRequest share Named's optional
  HostPluginCommand. A Greenfield SDK registration alone does not install
  production command delivery, permission/response handling or owner-thread
  queue drain.
- HostDamagePatchV1, HostMedkitActivationV1 and HostMedkitStartV1 are
  separately negotiated gameplay policies. Neither BeforeDamage nor the
  ItemUse notifications replaces those policies.
- Lifecycle exports, the negotiated service and read/write tables, diagnostics,
  cost and interest sinks are not SDK game notifications. Keep their separately
  required coverage visible; do not treat snapshot callbacks as proof that live
  world APIs or deferred commands work.
- Native Rust listeners are independent observers or participants in decisions;
  they are not duplicate managed registrations and must survive managed
  retirement.

## One owner, then removal

1. Migrate one route at a time. An installed backend takes exclusive ownership
   of its managed event admission; a native subscriber is not a second managed
   owner. Do not retry a rejected Greenfield dispatch on Named.
2. Deliver a game event once through its typed subscription channel. Legacy
   virtual hooks are not part of the current API. Require a clear, pre-activation
   refusal of incompatible plugins. Check registration failures and teardown
   before marking a route verified.
3. For a read-only event compare committed source phase, payload, ordered
   handler invocations, per-plugin counts, failures/retirement and diagnostic
   attribution. For ref/veto/state events also check invalid output, exceptions,
   native veto stickiness, mutation order and exact gameplay application.
4. After the new path passes runtime coverage and performance for the route,
   move its default owner in a releasable composition. Delete the old
   implementation only after no supported configuration, plugin compatibility
   requirement, export binding or release test depends on it. If an ABI name
   remains supported, use a thin compatibility entry rather than a second
   implementation. This is a gate, not permission to change frozen builds.
5. The migration is complete when normal startup uses one Host for package
   ownership, dispatch and teardown, and the old Host is no longer an alternate
   full implementation. Do not call parallel experimental and default support
   a finished replacement.

## Comparative benchmark plan

- First prove the same real native stimulus on each arm. Match ordered plugin
  observations and committed state across the Named reference and exact
  Greenfield revision, then measure. Use fresh private processes, identical
  optimized flags/toolchain, data, plugin binaries, manifests and actions.
  Keep the exact old and new binary hashes and disclose any diagnostic-only
  source overlay. Do not use prior managed boundary timings as native timings.
- Complete the ADS pilot before expanding: empty roster, one loaded but idle
  plugin, and one subscribed plugin. Compare Named, verified unoptimized
  Greenfield and the sealed-empty change as separable arms. Expected semantics:
  skipping a managed crossing is permitted only with the explicit proof; native
  gameplay and its observers still run. Do not extrapolate gains to live idle
  subscribers or other routes.
- Expand to 0, 1, 5, 10, 50 and 100 loaded plugins, including zero and all
  subscribers where distinct. Use matched/interleaved repeated runs with the
  same warmup, sample duration and workload. Measure throughput, p50, p95, p99,
  allocation bytes by measured domain, and event-level Rust/C# crossings.
  Count maintenance calls separately: PlayerHealed can avoid an event crossing
  while it still polls on a gameplay tick.
- Keep setup, logging and the semantic microscope outside the timed interval;
  measure both an idle owner tick and the actual request/tick with known event
  rate. Record timer floor, memory pressure, processes and raw samples. Use an
  exclusive quiet slot and preserve excluded trials with the exclusion reason.
- Treat old managed-only ADS regressions and allocation savings as historical
  observations, not speed or release claims about this candidate. No whole
  server, original-client or Linux inference from a no-socket game fixture.
