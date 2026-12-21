# SLForge: rollout and comparison gates

This plan describes work before the Greenfield backend can replace the default
Named backend. It does not record a new functional run or timing result.
The current candidate uses the [typed-only alpha contract](SLFORGE-CURRENT.md).
The pinned Embedded candidate `17fb1ea4` and previous releases are not changed.

## Event matrix

See the [current route matrix](slforge-event-current.csv), independently audited
at `fdcc8f7b` (tested production-equivalent source `d7546cf5`). It has 82
public route identities, including 77 stable numeric IDs. Greenfield implements
58, of which 28 have scoped runtime proof with the typed-only contract and 29
have historical-only proof. Exact `e7795e1b` provides paired Windows and Linux
evidence for seventeen routes, including three independently rechecked
inventory-state routes. Six further ItemLifecycle routes were independently
rechecked on Windows (SCP-914 flag co-admission only). Its Named and Greenfield hosts both restarted and
terminated cleanly on each operating system. Five more routes (#34, #37, #38,
#39, #40) passed 25 cases and three controls per operating system. The Linux
libtest is exact `83f67d94`; Windows used equivalent production sources
`e32ef5bb` and `83f67d94`, with two test fixtures corrected. This does not
qualify the original game client. ADS
remains unaccepted. No route has switched
by default or been removed from Named. The
[pre-migration lookup](slforge-event-migration.csv) is a historical `f93adcc4`
source map, not current evidence. Stable IDs are never reassigned.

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
