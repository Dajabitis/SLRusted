# Player review for build 27538155

Use the pinned PB2 reference, private receipts and an isolated Python environment.
The snippets below assume the current folder is tools/pb2-world-target8. The earlier
catalog and resource order inputs are documented in AUTHORED-MIRROR-FIVE.md.
Run each producer only for missing evidence. Outputs require fresh paths.

    ./player_slots.ps1 MANAGED CECIL_DLL scene-resources01.json WINDOWS_WAVE14_JSON player-slots14.json
    python -I -B player_values.py REFERENCE catalog02.json player-slots14.json WINDOWS_WAVE14_JSON player-gameplay14.json
    python -I -B player_effects.py REFERENCE catalog02.json player-gameplay14.json scene-resources01.json FRAGMENT_V2 player-effects14.json
    python -I -B player_prefix.py REFERENCE catalog02.json player-gameplay14.json player-mirror14.json
    python -I -B join_ordinary.py COORDINATION_ROOT ordinary-joined15.json
    python -I -B test_player_review.py ordinary-joined15.json
    ./review_slots.ps1 ordinary-joined15.json FRESH_PRIVATE_DIRECTORY

The join expects the original private receipt directory names and checks Wave 15
against both platforms. It preserves all 24 indices in all_slots. known_slots is
only a gameplay projection. Never use that projection as a spawn order. The
diagnostic checks the unchanged Rust encoder, then exercises the real Templates
loader with eight scene envelopes, 167 resource roots and 404 nested entries.
The separate all-owner check adds Player with all 24 original slots. Its expected result
is an UnknownBehaviour error at slot 7. A successful diagnostic does not establish
a successful server launch.

## Evidence and remaining inputs

The native Player owner and all common Mirror headers are known. Only slot 17
uses owner-only synchronization. Only slot 2 has zero interval. All components
are enabled and all directions are server to client.

| Index | Role | Evidence |
| --- | --- | --- |
| 1–6, 10, 14, 16–20, 22–23 | Gameplay | 15 types, 17 SyncVars. Seven authored values and ten absent fields. All 17 encode with the existing schema defaults and initializer handling. |
| 0, 9 | ServerRoles, RemoteAdmin.QueryProcessor | Declarations only. Five role fields and one operator toggle. Preserve the difference between absent data and unverified initial state. |
| 11, 12, 13, 21 | GameConsoleTransmission, CheaterReport, VersionCheck, PlayerIpOverride | No declared SyncVars or sync collections. Respectively zero, one, two and zero remote calls. |
| 7 | CentralAuth.PlayerAuthenticationManager | Common Mirror header only. PlayerFactory and offline identity synchronization require SyncedUserId. |
| 8 | EncryptedChannelManager | Common Mirror header only. Host startup writes ServerRandom through PlayerFactory. |
| 15 | Security.PlayerRateLimitHandler | Common Mirror header only. No assumption of empty state. |

For each missing declaration the input needs a matching PB2 type hierarchy,
serialization overrides, ordered SyncVars with types, dirty bits and initializers,
sync collections and registered remote calls. Required writer mappings and authored
values must agree with the same build. No secrets or live operator values belong
in these receipts. The six service declarations do not certify constructor state.
The search coordinator and four effects have trailing managed-reference registries
outside the selected read. No legacy fallback values are used.

## Existing interface boundary

- crates/slrusted/src/main.rs loads Schema and Templates before checking online mode
  for the Central key. PlayerFactory::new and Players::spawn_host still run offline.
- crates/sl-proto/src/templates.rs resolves each behaviour through Schema::hierarchy
  in declared order. An unknown type stops loading. The map layer uses nested_by_source
  and assigns the generated identity asset ID at spawn.
- crates/sl-game/src/player.rs requires the effects controller, ReferenceHub, inventory,
  class manager, nickname, authentication manager, channel and server clock.
  PlayerFactory::start also writes QueryProcessor.OverridePasswordEnabled.
- crates/sl-game/src/auth.rs provides Authentication::sync_offline_identity. It writes
  replicated state through the existing factory. It does not supply missing schema types.
- crates/sl-game/src/damage.rs constructs RagdollData during spawn and sets Info before
  world.spawn. The generic template encoder defers this writer. Live parity is untested.

The joined report is partial. Other open checks include template-specific settings,
custom payloads, nested identity ownership and active prefab selection. Keep the report
outside production data and leave admission checks intact.
