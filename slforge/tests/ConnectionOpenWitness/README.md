# Installed ConnectionOpened and ConnectionClosed controls

Build exact-source Named and current Greenfield Host, SDK, and x64 little-endian libtest with greenfield-game-interop. Build each witness against the pinned SDK via SLForgeSdkPath. Each process uses a separate fixture directory, manifest and fresh log. Pin SHA-256 for native executable, managed closure, SDK, nethost and witness. No sockets or external credentials, packets or clients. No transport-generation stimulus or claim.

Selectors (each --exact --ignored --nocapture):
- slforge::tests::public_api::connection_opened_named_boot::installed_connection_opened_named_control
- slforge::tests::public_api::connection_closed_named_boot::installed_connection_closed_named_control

Both use SLFORGE_PUBLIC_API_FIXTURE (plugins/configs/data), SLFORGE_GAMEPLAY_HOST, SLFORGE_NETHOST, and SLFORGE_CONNECTION_STATE_BACKEND. Set SLFORGE_CONNECTION_OPENED_{CASE,LOG} or SLFORGE_CONNECTION_CLOSED_{CASE,LOG} respectively. CASE active uses plugin.json; idle uses plugin-idle.json. Each witness directory has score_installed.py: --stdout PATH --stderr PATH --witness PATH --exit INTEGER --expected CASE --backend BACKEND.

- named: Named, flag unset; active expects exactly two typed + two virtual and two route costs.
- green: current Greenfield, SLFORGE_PRIVATE_CONNECTION_STATE_POST=1; active same expectations, idle observes no callbacks or costs.
- off: current Greenfield, flag unset, active witness stays silent.
- old-off: exact pre-432 Greenfield 4270902b, flag unset, active witness stays silent.
- old-requested: exact pre-432 Greenfield 4270902b, flag set; refuses the capability, cleans owner, no game trajectory in that process.

Keep unrelated flags unset. Names and existing selector paths preserve Named receipt compatibility. No-socket Rust steps assert actual Mirror state and application queue, not authentication or player identity. A reused numeric connection ID is an independently admitted lifecycle, not a credential or transport-generation check. Zero managed calls/cost in idle do not establish zero forward crossings. Run the separate Host.GameContracts empty-roster boundary to validate 431/432, malformed struct fields and retired pointers; ABI probes are not gameplay evidence.
