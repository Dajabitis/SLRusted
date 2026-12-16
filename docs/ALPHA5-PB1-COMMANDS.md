# PB1 command scope and first parity fix

Reference: installed SCP:SL Dedicated 15.0.0-public-beta-1-0b66881b,
Northwood.SCPSL.dll SHA-256
0A27E90CC12C3C1545EB43E5EAAA4FEA746791BB412C89290EBC88587247F3AA.
Compared LoadGeneratedCommands of the three CommandSystem handlers separately.
A registered type is not evidence that the game supports the same action on
both a dedicated server and a Unity client.

| Handler | Confirmed scope |
| --- | --- |
| Remote Admin | Round restart, lobby lock, elevator including send/list aliases, and give loadout already have handlers. PB1's gift/addgift requires GivingItems, and its normal branch calls the current SCP-2536 gift controller. The Rust normal branch is added here. The optional named administrative override, TeleportTree, and the rest of the catalog are not attested by this change. |
| Server console | A registration here does not make Unity diagnostics server operations. Native networkstatus reads the local NetworkClient and direct-connect UI; accuracystats modifies the local crosshair. Neither is added to the Rust server or advertised as remotely supported. |
| Player dot commands | Separate from local Unity-console diagnostics and from RA. Capability and permissions do not follow from a name appearing in another handler. AudioPoolDebug needs the Unity audio pool. |

Native BuildInfoCommand has version as an alias; native CommandHandler tries
aliases before primary names, so the duplicate RA VersionCommand registration
does not warrant a second Rust command with that spelling. Buildinfo's
metadata is addressed below; the shadowed registration is intentionally not changed.

Gift runs only with a living target and an active seasonal controller. It
preserves the existing random reward selection and application. A supplied
gift name is explicitly rejected; it is not silently treated as random and
does not bypass reward conditions. It does not open a world gift box.

## Named gift follow-up: not implemented

PB1 requires the same Remote Admin GivingItems permission for both branches.
The named branch matches the first name fragment in the urgency-ordered
gift roster, then calls the gift's grant method even when its ordinary
eligibility check says no. It does not go through random reward selection.
An unknown name in PB1 falls back to random; SLRusted deliberately continues to
reject supplied names rather than give a different reward.

The current Rust reward path is not a complete implementation of the native
named grant. For example, PB1 Emergency grants its full two-item list; the
current Rust table represents it as a weighted one-item reward. Native
BuddyInABox uses first-person role and spawn-position logic; the Rust roster
currently treats it as an Adrenaline reward. Native TargetFinder schedules its
own work while the Rust grant checks ordinary target eligibility during grant.
A named lookup alone would expose inconsistent results, not finish parity.
Close those per-gift differences and verify the inventory, role and cooldown
lifecycles before revisiting the administrative override.

## Follow-up diagnostic parity

| Command | PB1 delta | What is not implied |
| --- | --- | --- |
| buildinfo / v / ver / version (RA and console) | Remove stale 14.2.9 build facts. Read loaded schema version and active holiday; identify the Rust process independently from the PB1 Dedicated reference and its timestamp. Preserve the existing alias routes. | No claim that SLRusted is the official executable, has a Unity GUID, or accepts a different protocol version. |
| elevator / lift / elev / el / lt (RA) | Restore the second native help argument and the parent description. The five subcommands and their aliases were checked against this DLL and are unchanged. | No change to elevator actions, permissions, or behavior. |
| rolelist (console only) | Include the PB1 SCP-953 and DrivableChaosCar entries and read Class_Names by role ID via the existing loaded translations, with enum fallback and the Filmmaker custom label. | No changes to role assignment, visibility on the wire, or permissions. The stable numeric Rust order is not a claim about Unity's prefab insertion order. |
| tps; elevator list detailed (RA) | Match midpoint-to-even rounding for the reported current TPS and signed level heights. | No change to how the Rust server measures TPS, elevator motion or permissions. |

Version reference: local Northwood.Versioning.dll SHA-256
BFFC970CCDBE8108CE568BA632549A8FE7CCBB2FEF324A0AA4F7BB839DA1D7FD,
GameCore.Version and the BuildInfoCommand timestamp in Northwood.SCPSL.dll.
Focused data-free cases: pb1_build_info_distinguishes_runtime_from_dedicated_reference
and pb1_elevator_help_includes_the_native_target_argument. For rounding, run
pb1_tps_uses_nearest_even_for_midpoints and
pb1_elevator_levels_use_nearest_even_for_signed_midpoints. The PB1
UnityEngine.CoreModule.dll (SHA-256
2A208074A2131E4C376DECA069ECDD7CD16387658BD3CDD0B04BF9021786FB10)
confirms Mathf.Round delegates to Math.Round.

The rolelist evidence is the pinned DLL's Console.RoleListCommand,
RoleTranslations, and the SCP-953, ChaosCar and Destroyed role classes, plus
the matching local PB1 roles extraction. In the installed Class_Names table,
ID 30 has a label and ID 31 has none, so the latter takes the enum fallback.
No original translation files are included here. Exact data-free case:
pb1_role_list_includes_visible_roles_and_uses_role_id_localization.

## Round time display

The PB1 Remote Admin command roundtime (aliases rtime and rt) checks the
quantized TimeSpan for zero, not the raw clock value. Its RoundStart.RoundLength
uses TimeSpan.FromSeconds; the Dedicated Mono mscorlib.dll
(SHA-256 EAF6B07FD716403E8FEDC054BDD1650142D1DC95D34C01D9485DE97B5A0DD84B)
rounds nonnegative values to whole milliseconds with a half-up midpoint.
The command now follows this before building its hh:mm:ss.fff text. The
gameplay clock and existing server-stats formatter are unchanged. The command
remains Remote Admin only with the same permission behavior.

Data-free case: pb1_roundtime_quantizes_before_reporting_and_preserves_ra_routing.

## HTTP console diagnostic

PB1 GameConsole registers httpinfo, httpconfig and httpconfiguration, but
Remote Admin and the player dot handler do not register them. PB1's
HttpQuery.GetInfo reads the managed client, encryption policy and weak
security mode without making a request. SLRusted reports its real outbound
client instead: ureq, whose pinned default HTTPS backend is rustls with
WebPKI roots, and the effective Central Server startup switches. These are
configuration details, not a live HTTPS test, current negotiated TLS version,
or worker health check. The command does not print addresses or credentials,
read files, make requests, or change any transport or access setting.

Data-free case: pb1_httpinfo_routes_console_only_and_reports_loaded_http_config.

## Gift checks

Focused checks: pb1_random_gift_and_alias_are_remote_admin_only (no fixtures);
pb1_gift_alias_uses_the_authorized_seasonal_gameplay_path (matching local PB1
schema, identities, mapgen, roles and seasonal JSON; no sockets or host process).

## Named and numeric PB1 room teleport

PB1 roomtp (rtp / ridtp) accepts the loaded RoomName enum. The previous
Rust list could parse numeric 46 but did not know the name SzGateB, and
its normal room registry omitted the nested identifier entirely. Round
construction now supplies transformed nested RoomIdentifier anchors to
roomtp only. Existing top-level targets (including their door placement)
take precedence; nested targets use their own anchor plus one metre up,
without guessing at the parent prefab's doors. Existing in-game
PlayersManagement, useful legacy names such as Outside, and numeric
parsing are preserved. No change to room detection, zones, collisions,
network objects, or selection among multiple top-level matches.

The exact acceptance case in ra_commands_more uses seed 424242 and
extracted PB1 data via SLRUSTED_TEST_DATA. It checks the generated nested
SzGateB position by name and number through the normal RA registry and
dispatcher, tests the old exterior name and canonical PB1 name, and
confirms the command cannot move an unauthorized player. It does not open
a socket or run the stock client.

## SCP-953 grapple decision time

Native PB1 longergrapple is Remote Admin only, has no aliases and requires
PlayersManagement. The no-argument toggle uses the same long-duration
sentinel and zero reset. Signed finite values flow into the existing
grapple client timer and owner timeout. Non-finite/overflowing values
are refused consistently with the existing gameplay configuration validator.
The override lasts for the running server, across a round or config reload,
and is not written to config. A fresh process uses the configured default.
This command does not create or force a grapple. Its focused RA test
exercises valid, denied and malformed commands and the new-scene handoff
without a game, sockets or a stock client.
