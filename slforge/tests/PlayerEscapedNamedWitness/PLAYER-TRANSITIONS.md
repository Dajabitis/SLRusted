# PlayerTransitions private paired cohort

One all-or-none flag: SLFORGE_PRIVATE_PLAYER_TRANSITIONS=1, with ABI table
slots +464 and +472, full 480. Never exercise both transitions in one
fixture just to get a combined count. #39 is one ordinary escaped inmate,
independently proving actual RoleChangeCompleted before a committed
escape and a current identity. #40 uses only normal FPC in-game pose
override, asserts the pose commits before callback, bit-exact coordinates
and no extra callbacks on rejected/follow-up steps. Each independently
checks one real native transition after the managed host has stopped.
This is no-socket Session validation, not original-client coverage.

Use the exact native slrusted libtest and exact current SDK 2 Named and
Greenfield managed outputs, nethost and PB1 inventory, in one guarded
sequential offline build/run. Reuse the exact selectors, env and fixture
manifests in each README. In addition to Named active and idle, select
green (active manifest and flag 1), green-idle (idle manifest and flag 1)
and green-off (active manifest, flag absent); these three use exact current
Greenfield. Use a fresh process and independent logs for every arm.
An idle/off arm must not report a managed callback or charge; no statement
is made about absence of FFI when enabled with no subscribers.

Separate exact old control:
slforge::tests::public_api::player_transitions_boot::old_player_transitions_offer_is_refused
uses a separately pinned pre-480 SDK 2 Host.Game closure, the active
PlayerEscapedNamedWitness and its SLFORGE_PLAYER_ESCAPED_NAMED_LOG; same
SLFORGE_PUBLIC_API_FIXTURE, SLFORGE_GAMEPLAY_HOST and SLFORGE_NETHOST variable
roles. Set only PLAYER_TRANSITIONS flag (full name above). Require the
exact unsupported diagnostic, witness enable then disable and owner
shutdown acknowledgement. Treat CLR/package/assembly load errors as
failures instead of old-capability refusal. This control does not generate
a simulated gameplay event.

After the guarded execution, apply score_transitions.py separately with
--event 39 or 40, --case, --exit, --stdout and --witness, only on exact
artifacts and matching case receipts. Old-requested uses --event 39.
The scorer checks the terminal receipt and trace shape; native ordering,
payload and per-phase cost are assertions inside the exact Rust selector.
Preserve the verified compiler/source/asset/managed closure pins
independently. This file is not an executable authorization.

Separately run exact Host.GameContracts --empty-roster: capacity 464,
472 and 479 preserve 464 without either appended slot, 480 offers both;
malformed inbound rows reject and the same valid rows deny after Stop.
No new game authority or public SDK capabilities; no live/stale resolver
proof, and no claim covering alternate in-game car/ability paths.
