# Private source-only facility props cohort (664)
Exact prior 648 e22314e891c240cf39d69d8bffbaedc5b1a78a74; profile with all seven
old outputs reproduced byte-for-byte. Two independently named typed events,
all-or-none +648 AdminToyInteracted and +656 AudioLogPlaybackStarted under
SLFORGE_PRIVATE_FACILITY_PROPS_POST=1. Cold 664 offer; aligned 648/656 incomplete,
malformed native header 663 refused, near-capacity managed query remains legal.
No SDK API, game producers, other slots, Loader operator routes, defaults,
public listing or general prefab changes.

- #41 has 40-byte row (copied actor + toy id + signed collider + two independent
  canonical flags). Source pending fact emitted only at owner drain; accepted
  denied Remove is false/false, granted GlobalResults true/false, and actual
  Remove true/true after destruction. Sparse actor values remain passive and
  same-slot replacement drops pending old events before dispatch.
- AudioLog is one nonzero u32 facility-local id, synchronous after playback
  commit. No actor, re-resolution, late-join fact, client-audibility or global
  prefab assumption. The World transform matches the registered collider and
  two negatives run after the cooldown is open. Partial same-Session World
  rebuild still separates old-id own deadline and actual missing entity from
  valid fresh playback. A Greenfield runtime console command returning true
  does **not** reload its plugins; only Named's stock arm executes reload.
  The independent managed-only codec test uses real PluginGeneration.Number
  and PluginManager.Reload to prove that exact isolated CLR path only.
- Enabled/idle is zero typed deliveries/cost, not a promise of zero CLR crossings.
  Live Greenfield OFF uses the active manifest and keeps the host running
  (only true route flag absent). All arms have a real native post-retire fact.

## Same exact built libtest, fixed invocation per scenario
Build and pin one Windows PE and one Linux ELF per source candidate, not per
route/case. Every command uses the same admitted binary for its OS. Each
line is a separate process in its own previously prepared/guarded scope;
do not run this as one shared-root batch. Required common env:
SLFORGE_PUBLIC_API_FIXTURE, SLFORGE_GAMEPLAY_HOST, SLFORGE_NETHOST,
SLRUSTED_TEST_DATA, plus route log env and the explicit role below. The
current provider runtime depends on role; explicitly bind the genuine prior
648 managed provider only for the old cases. Assembly/report/log addresses
are already absolute and separately hash-pinned by the build/runtime owners.

Windows examples (Linux: same selector and literal four trailing switches,
via the admitted Linux guard; no alternate runtime):

    $x = @('--exact','--ignored','--nocapture','--test-threads=1')
    $toy = 'slforge::tests::public_api::admin_toy_interacted_named_fixture::installed_admin_toy_interaction_is_committed'
    $audio = 'slforge::tests::public_api::audio_log_named_fixture::installed_audio_log_playback_delivers_only_new_stock_playbacks'
    $old = 'slforge::tests::public_api::audio_log_named_fixture::installed_old_648_facility_props_gate'

    $env:SLFORGE_ADMIN_TOY_41_CASE='active'; & $Libtest $toy @x
    $env:SLFORGE_ADMIN_TOY_41_CASE='idle'; & $Libtest $toy @x
    $env:SLFORGE_ADMIN_TOY_41_CASE='off'; & $Libtest $toy @x
    $env:SLFORGE_ADMIN_TOY_41_CASE='green'; & $Libtest $toy @x
    $env:SLFORGE_ADMIN_TOY_41_CASE='green-idle'; & $Libtest $toy @x
    $env:SLFORGE_ADMIN_TOY_41_CASE='green-off'; & $Libtest $toy @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='active'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='idle'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='off'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='green'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='green-idle'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='green-off'; & $Libtest $audio @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='old-on'; & $Libtest $old @x
    $env:SLFORGE_AUDIO_LOG_NAMED_CASE='old-off'; & $Libtest $old @x

Set SLFORGE_ADMIN_TOY_41_LOG or SLFORGE_AUDIO_LOG_NAMED_LOG to the new role's
absolute log path. Per route, active and green use active manifest; idle and
green-idle use idle manifest; green-off uses actual active manifest.
Named off retires the active AdminToy witness before stimulus, and AudioLog
Named off selects its dedicated disposed witness. Enable new flag only in
green, green-idle and old-on. Old-on/off additionally enable
SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME=1 to request old width. Pin actual prior
648 offer and unsupported-664 raw diagnostic independently; our selector
checks startup outcome plus enable/disable, not the previous width itself.

Current markers ADMIN_TOY_41_664_PASS / AUDIO_LOG_664_PASS / FACILITY_PROPS_OLD_648_PASS.
#41 native 5 all arms, typed 4 in active/green, 0 otherwise. AudioLog native 4
for Named active and all three Greenfield roles (world rebuild), 3 for Named
idle/off; typed 3 in active/green, 0 otherwise. Named-only trace scorer cannot
verify Greenfield and is never the primary chain of process/peer/artifact custody.

Exact stock/source inputs and limitations preserved from f2d51eea and af21e4a8.
The approved PB1 world/identities.json hash is
2CE6546ACE20BCA2E183F24ECD4FAE0130AE9563D050DCD136E99BFD672DB9C5.
No builds, processes, compiled cold tests, benchmarks, original-client
verification or integration route credit were performed for this source leaf.
