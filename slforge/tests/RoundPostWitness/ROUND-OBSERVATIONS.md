# Private round observations: 480-prefix compatible, full 504

The private cold flag `SLFORGE_PRIVATE_ROUND_OBSERVATIONS=1` offers
three typed owner callbacks together. One existing producer per event;
no changes to Session/Mirror/Named, public SDK, or legacy bindings.

- #31 consumes the existing synchronous committed-wave fact. Wave 0..3,
  nonnegative count; zero is a genuine execution. The ordinary local
  console fixture verifies committed NTF 1 and Chaos 0, real activation,
  actual role callback before wave, and zero extra typed delivery after
  stop while a real native wave still executes. Source ordering places the
  fact after role commits/announcement scheduling and before accounting
  the remaining spectators and wave timers. The test checks final timer
  values, not the time of those timer mutations inside the callback.
- #62 is the already admitted immutable request in the old round's FIFO,
  before the committed replacement #63. Scope does not assert request
  relative to visual destruction. Test uses local server CLI + existing
  ordinary offline peer on two scenes; genuine automatic 1 and admin 0,
  no veto, and witness checks one cost while active and zero when quiet.
- Lobby uses the existing optional WaitingForPlayersEntered API (no new
  public ID): nonzero process-local scene ID. The real stock map build
  returns collision data, then local host Start/collisions are completed
  in both orders. Direct Rust observer and typed witness see new #63 then
  lobby once, before a manual drain; repeated ticks and retired owner do
  not replay. Test asserts local stock readiness, not client or auth.

Future exact custody: explicit guarded one Windows Rust graph producing
both bin libtest and smoke libtest plus its baked slrusted CLI; the no-socket
cases don't exercise ordinary CLI. Separate current exact SDK2 and
pre-504 exact Host.Game closures, pin PB1 and local nethost. Build wave
witness with WaveSpawnedNamedSdkAssembly, lobby and restart with
SLForgeSdkPath, point both at the same exact current SDK binary.

- Wave libtest `slforge::tests::public_api::wave_spawned_named_fixture::installed_named_wave_counts_only_committed_roles`.
  Five fresh cases via `SLFORGE_WAVE_SPAWNED_CASE=active|idle|green|green-idle|green-off`
  and absolute fresh `SLFORGE_WAVE_SPAWNED_LOG`. For green arms require
  `SLFORGE_PRIVATE_PLAYER_OUTCOME_POST=1` independently to pair role
  order; idle uses plugin-idle.json.
- Lobby libtest `slforge::tests::public_api::waiting_for_players_fixture::waiting_for_players_stock_named_synchronous_start_and_replacement`.
  Same five cases via `SLFORGE_STOCK_LOBBY_CASE`, using independent
  `SLFORGE_PRIVATE_ROUND_COHORT=1` for Greenfield to check old #63.
  Idle uses plugin-idle.json. A fresh scoped package directory retains
  `data/stock-waiting-for-players-probe/sync.tsv`.
- Ordinary `installed_round_post_events_keep_successful_rebuild_order`
  in smoke libtest: named-request-auto/admin/idle, green-request-auto/admin/idle/off.
  request-plugin.json is active/off; plugin.json is idle. Set round cohort
  for Greenfield and round observations only for green-request-auto/admin/idle.
  The two rounds use the same local registered connection; do not infer
  cross-platform or original-client proof. Keep lifecycle and cost logs.
- Old refusal `slforge::tests::public_api::round_observations_boot::old_round_observations_offer_is_refused`
  uses wave witness with exact pre-504 SDK2 closure, new flag only and
  fresh log; check exact unsupported diagnostic plus shutdown ACK.
- Managed `Host.GameContracts --empty-roster <nonexistent absolute scope>`:
  480/488/496/503 preserve both old slots, 504 offers three valid callbacks;
  parse malformed fields and prove same valid inputs denied after retirement.

No tests in this plan have run: generator and static wiring are not runtime
proof. A driver requires separate artifact/resource admission.
