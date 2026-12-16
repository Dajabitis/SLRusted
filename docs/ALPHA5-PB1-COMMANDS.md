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
metadata values and other command behavior are outside this narrow change.

Gift runs only with a living target and an active seasonal controller. It
preserves the existing random reward selection and application. A supplied
gift name is explicitly rejected; it is not silently treated as random and
does not bypass reward conditions. It does not open a world gift box.

Focused checks: pb1_random_gift_and_alias_are_remote_admin_only (no fixtures);
pb1_gift_alias_uses_the_authorized_seasonal_gameplay_path (matching local PB1
schema, identities, mapgen, roles and seasonal JSON; no sockets or host process).
