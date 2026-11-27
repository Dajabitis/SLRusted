# Full integration report

Snapshot: 2026-11-28. The integration starts at `integration/slrusted-final` (`0d443df`) and
preserves the histories of the four independent branches listed below. Counts are commits
reachable from each branch and not from that base; they are not counts of files or features.
The official graphical client was not run as part of this integration.

## Branch inventory

| Branch | HEAD | Commits beyond base | Worktree dirty | Decision | Reason |
|---|---|---:|---|---|---|
| `integration/slrusted-final` | `0d443df` | 0 | Untracked archive | Base | Integration starting point. |
| `main` | `152e9a8` | 0 | Two untracked paths | Already included | Ancestor of the base; untouched. |
| `fix/appdata-item-animations` | `0d443df` | 0 | No | Already included | Same commit as the base. |
| `fix/surface-elevator-passenger-collision` | `25a2673` | 0 | No | Already included | Ancestor of the base. |
| `fix/firearms-shot-rejection` | `6e8e5d2` | 0 | No | Already included | Ancestor of the base. |
| `fix/items-complete-parity` | `47b076c` | 0 | No worktree | Already included | Ancestor of the base. |
| `fix/all-door-colliders-warhead` | `65d67b3` | 0 | No worktree | Already included | Ancestor of the base. |
| `fix/door-collision-stability` | `e1a432f` | 0 | No worktree | Already included | Ancestor of the base. |
| `fix/locker-containment-interactions` | `4db8ac4` | 8 | No | Merged | Physics, animated lockers, interaction routing and FPC timing. |
| `fix/firearms-items-parity` | `6e2721a` | 34 | No | Merged | Firearms, item lifecycles and associated gameplay/tests. |
| `fix/admin-command-parity` | `5f3c73b` | 12 | No | Merged | Commands, Query, waves and networked dummies. |
| `fix/verification-infrastructure` | `c706641` | 21 | No | Merged | Transport, bot, fuzz, replay, oracle and CI tooling. |
| `codex/facility-events` | `991a85e` | 1 | No worktree | Not merged | Its only patch is byte-for-byte identical to already included `19c7a45`; stable patch IDs match. |
| `codex/implementation-status` | `1dfe4da` | 0 | No worktree | Already included | Ancestor of the base. |
| `codex/local-rust-workflow` | `625fe77` | 0 | No worktree | Already included | Ancestor of the base. |
| `codex/restrained-escape` | `f311ae4` | 0 | No worktree | Already included | Ancestor of the base. |
| `codex/role-switching` | `09f0d0f` | 0 | No worktree | Already included | Ancestor of the base. |
| `codex/round-lifecycle` | `23b99eb` | 0 | No worktree | Already included | Ancestor of the base. |
| `origin/main` | `152e9a8` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/integration/slrusted-final` | `408b9f9` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/codex/facility-events` | `769f46d` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/codex/local-rust-workflow` | `b6b3ad3` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/codex/restrained-escape` | `5d04b89` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/codex/role-switching` | `09f0d0f` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/codex/round-lifecycle` | `23b99eb` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/movement-physics` | `4f39725` | 0 | N/A | Already included | Ancestor of the base. |
| `origin/movement-physics-2` | `e58856f` | 0 | N/A | Already included | Ancestor of the base. |

All nine original SLRusted worktrees shared `D:/SLRusted/.git` as their common directory:
`SLRusted`, `SLRusted-appdata-item-animations`, `SLRusted-commands`, `SLRusted-elevator`,
`SLRusted-final`, `SLRusted-firearms`, `SLRusted-firearms-items`, `SLRusted-lockers` and
`SLRusted-verification`. Their existing untracked files were left in place. The PlusVibe
directory was an agent launcher rather than a repository; its recorded `076b9fb` commit is
already an ancestor of the base. The asset extraction staging directories and world backup were
not source repositories and were not merged. The integration checkout is `D:/SLRusted-integration`.
Codex also created an unchanged detached auxiliary checkout while attempting to create the exact
requested path; its managed checkout could not be archived because the app protects it as the
task's primary checkout.

## Conflict resolution and regression

The command merge conflicted in `Session` and the three-restart smoke test. Both diagnostic fields
were preserved in the smoke test. In `Session`, dummy following runs before motor updates and both
use scaled simulation time. The installed 14.2.9 server's `PlayerFollower.Update` and `IdleMode`
confirm that choice. A regression test demonstrated that passing wall time moved a dummy 30 m
instead of about 0.3 m during a 0.01-second simulation step; the fixed test passes. The other
three merges had no textual conflicts. Auto-merged item/physics paths and dummy/item paths were
exercised by the profile suites.

## Local assets and limitations

The integration checkout uses private copies of the local schema and world data. The original
worktrees' assets were not changed. `locker_anim.json` was regenerated separately and matched the
copied version; `items.json` was regenerated separately with the integrated extractor and used in
tests. Regenerate both files from an owned 14.2.9 installation when updating an existing checkout;
the full extraction also generates `items.json`, while `lockers` and `seasonal` are separate
targets. In a fresh extraction, TypeTreeGenerator reported 31 `KeycardWordsCollection` failures;
the item extractor uses its existing raw-data fallback for those collections. Game data,
oracle captures, local logs, binaries and credentials are not intended for Git.

Locker animation still approximates compressed clip curves and does not animate collider size.
Some elevator inner doors, Pocket Dimension exit triggers and item return, remaining item/effect
mechanics, and full official-client acceptance remain open. The bot exercises the protocol; it
does not emulate Unity rendering, animation or the graphical client's physics. See the linked
subsystem audits and [STATUS.md](../STATUS.md) for their individual limits.

## Validation

- `cargo fmt --all` and `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed without warnings.
- `cargo test --workspace --no-fail-fast`: 1,238 passed, 0 failed, 1 ignored in 164
  test binaries/doc-test groups. The ignored test contacts the real Central Server. Some
  asset-dependent tests return early when their particular oracle capture is absent; the local
  schema, world data and hitbox capture were available. The two- and five-bot load tests ran
  against the freshly built private server, including reconnect churn.
- `cargo build --release -p slrusted`: passed. The three-Facility-restart smoke test passed
  both separately and in the full workspace run.
- Python protocol-audit, version-diff, CLI and packaging suites: 79 tests passed. Synthetic
  coverage scan/report/check passed. A local 14.2.9 scan found no dirty-bit mismatches; its
  classifications are heuristic and do not establish complete implementation. A complete
  export compared against itself produced no version differences.
- All nine bundled `sl-bot run` scenarios passed against a private offline release server,
  including ten simultaneous clients, late join/reconnect, three restarts, inventory and the
  bounded TargetRPC recipient check. This is protocol-level evidence, not graphical-client QA.
- The bounded ten-bot stress profile completed with five reconnects, three restarts, no failures
  and no poll errors. For 1,991 game ticks, the p50/p95/p99 histogram bucket upper bounds were
  2.048/5.792/5.792 ms. This short local run does not establish production performance or rule
  out memory leaks.
- A fresh schema and world extraction, followed by the `lockers` and `seasonal` targets, produced
  the same hashes as the test data for schema, identities, items, mapgen, colliders, locker
  animation, seasonal objects, roles and elevators. A private release server started with this
  fresh data and passed the join-and-role bot scenario.
- All four feature heads, the elevator and firearm-fix heads, and `main` passed Git ancestry
  checks. No files were deleted relative to the integration base. A path audit across the
  outgoing commits found no game data, DLLs, executables or archives; a targeted scan of added
  lines found no common credential patterns. These checks do not replace a full security audit.
- Merge commits: `b62568e` (physics), `82fff34` (items), `d6d188d` (commands and regression),
  and `77e0ffb` (verification).

## Official-client QA checklist

1. Build this checkout, generate the schema and world data including the `lockers` and `seasonal`
   targets, and connect two 14.2.9 clients to a private server. Observe joins and role assignment.
2. Walk and turn around walls and closed doors, test position corrections and idle-mode recovery;
   check that neither player clips through animated door or locker panels.
3. Open repeated lockers and pedestals independently, interact with SCP-330 and collect SCP-268;
   observe panel animation and collision for both clients.
4. Drop, throw, collect and re-drop items near doors and moving elevators; check pickup movement,
   sleeping/waking and visibility for an already connected and a late-joining client.
5. Exercise SCP-018, SCP-2176, seasonal throws and SCP-244 near doors; compare collisions, fog,
   sounds and visible effects with the official server where practical.
6. Test Revolver, Shotgun, Logicer and automatic firearms through shooting, reload, holster,
   drop and pickup; test Micro H.I.D. against players and breakable glass, including hitmarkers.
7. Spawn a dummy through Remote Admin, change its role, give/select/drop an item and ammunition,
   test follow and teleport, and observe its network identity from both clients. Check Query and
   live log subscriptions with authorized tools.
8. Ride surface and facility elevators with both clients and a pickup; check cabin/floor doors,
   passenger position and arrival on repeated trips.
9. Test reconnect, late join and three Facility restarts on a persistent connection; watch for
   duplicate or stale objects and compare inventory and door state across clients.

## Integrated commits


### Physics and movement (8)

- cc81611 Resolve interact colliders through the door they target
- 4ec0033 Index clip curve values by binding, not by three per binding
- 2fa4371 Document the interaction collider routing and the remaining container gap
- 99254e4 Let the pickup gate accept every SCP pedestal item
- 0c2bddd feat(asset-extract): extract locker chamber animations
- 0100f06 feat(game): swing container flaps in both collision worlds
- 0ca287f docs: describe animated locker flaps and instance identity
- 4db8ac4 fix(game): scale FPC motor time with IdleMode

### Firearms and items (34)

- a6a20d8 Fix the revolver cylinder resync and cocking busy state
- a402b23 Broadcast clip audio and fix the shotgun ADS gate
- f0cafbc Match the reserve ammo drop lifecycle
- 782b359 Document the item and ammo lifecycle audits
- 613bb00 Match the debug ragdoll mover drop lifecycle
- 473cfe5 Match SCP-244 exposure immunity and door audit
- 3944b9c Generate serials for dropped reserve ammo
- 4eba305 Match the Micro-HID controller and reward edge cases
- bc2d829 Match medicine effect edge cases with 14.2.9
- 8409ea1 Match Disruptor firing audio and holster rules
- f57c814 Sync the SCP-268 hat wearable bit
- 0f0d7fd Send SCP-1576 spectator warnings
- 4993981 Match Surface Access Pass one-use rules
- 6fde150 Match radio SCP-914 battery upgrades
- 219e304 Port SCP-018 client physics RPCs
- cc942cd Correct SCP-244 drop rotation note
- 45d1f76 Export seasonal projectile prefab data
- c0cf55f Serialize UDP smoke tests
- 45262a4 Match SCP-021-J effect and evil RPC behavior
- f92c329 Match CandyBag gift two-roll odds
- 334137a Port Micro-HID backtracked beam
- 9e23522 Send Micro-HID player hitmarker
- 2a72db3 Keep Micro-HID beam handler non-disintegrating
- 354c690 Damage Micro-HID beam destructibles
- 3ef0df5 Send Micro-HID destructible hitmarker
- c691795 Register Micro-HID pedestal pickup serial
- 84362d3 Parse Micro-HID sound emission ranges
- 35d1428 Port Marshmallow Man swing and damage core
- e879fdf Port Marshmallow SCP termination CASSIE
- 42d7b9c Port evil Marshmallow cackle
- 4f75769 Make SCP-079 integration tests deterministic
- 9f188e7 Port evil Marshmallow AHP on kill and healing
- 2de6072 Port Marshmallow holster and interaction parity
- 6e2721a Port MarshmallowEffect server modifiers

### Commands and dummies (12)

- cc46098 Fix Query live log delivery
- 92f4f3a Implement wave listing and forced pauses
- f4061a3 Implement networked dummy control
- 6cc5bae Implement wave debug and set subcommands
- 1e1f898 Add SCP-330 candy actions and dummy regression coverage
- d7979d1 Document dummy actions and wave command parity
- b338067 Port live feeds and forced wave spawn
- 3baf135 Cache round assets across fast restarts
- 2ac12ad Refresh Remote Admin audit statuses
- 8e4edc9 Match the original dummy action catalogue
- c1d7689 Port dummy key emulation
- 5f3c73b Correct final dummy status record

### Verification infrastructure (21)

- 0f8d34f Make protocol coverage evidence explicit
- e4942d0 Exercise multi-client bot scenarios safely
- 41156cd Compare oracle captures without hiding differences
- b2e8ccc Strengthen reproducible decoder properties
- 5837ef4 Bound receive-generated transport replies
- 1b005cb Replay sanitized traces with seeded network effects
- 1981cce Measure bounded bot load profiles
- e2d75ad Compare versioned serialization and world data
- c6538f0 Extend CI and expose connection metrics
- 2e880cc Check a target RPC across two bots
- 632cbec Leave the historical coverage report untouched
- 191571e Update verification checklist status
- 177275c Measure retained fragment assemblies
- ff7b3cd Keep bots connected during scenario waits
- d93c580 Make release packaging reproducible and honest
- 1152379 Record local soak and archive checks
- 16dee23 Store received fragments without eager allocation
- d2b351a Add cancellable Rust connection events
- af89616 Exercise fragmented transport under seeded loss
- 53c2cee Revert "Add cancellable Rust connection events"
- c706641 Reapply "Add cancellable Rust connection events"
