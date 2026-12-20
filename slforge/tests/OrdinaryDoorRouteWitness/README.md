# Ordinary DoorInteracted installed witness (source-only)

This exercise uses the real private SLRusted CLI, a real protocol client and a managed
Named plugin. It does not create SDK events, dispatch the bus, call a Door API from a
plugin or inject native commands. The private bot sends the same normal Mirror
interaction command used by the existing door scenarios. The first request comes from
at least 12m away and must reach the ordinary command branch and log Ignored; the bot
then teleports via its private server console to the actual authored panel and sends
the same normal interaction. It requires a real closed-to-open SyncVar update.

## Run only in an authorized exclusive slot

- Pin both native binaries (slrusted and sl-bot), the exact full Named host directory,
  nethost, SDK and the actual extracted data input tree. Build the fixture project
  separately in Release using the exact SDK DLL as SLForgeSdkPath; do not copy the SDK
  into the fixture package. Stage only its resulting DLL and the supplied plugin.json
  in an otherwise empty plugin-root direct child. Do not write to the data or release.
- In a fresh evidence directory render ordinary-door-abi-witness.toml.in, replacing
  @HOST@, @NETHOST@ and @PLUGINS@ with canonical absolute slash-separated safe paths.
  The original template is deliberately not directly runnable. Use mode managed-only.
  Replace @BACKEND@ with named for the control (no facility flag) or greenfield for
  the paired treatment with SLFORGE_PRIVATE_FACILITY_COHORT=1. Use the same native
  executable, bot, plugin DLL, authored assets and recipe; only change matched
  host product and selector settings. Leave SLFORGE_PRIVATE_GENERATOR_COHORT unset
  for both. Do not mix the arms' logs or evidence directories. Set
  SLBOT_KEEP_SERVER_DIR=1 and TEMP/TMP/TMPDIR to a fresh child of the evidence directory,
  so the existing bot-owned test server keeps server.log and server.err.log.
- Launch the pinned executable with: sl-bot run --data DATA --binary SLRUSTED
  --report REPORT_DIR RENDERED_SCENARIO.toml. Capture both bot streams (as UTF-8 bytes)
  and its raw exit code, and preserve the generated private app/config and server
  streams. Use a scoped owned-process watchdog and retain any failure. The harness
  binds only to 127.0.0.1 with --offline, does not contact Central, and requires a
  successful graceful stop before reporting PASS.
- Run score.py --report REPORT_JSON --bot-exit BOT_EXIT --bot-stderr BOT_STDERR
  --server-stdout SERVER_LOG. It checks actor, exact door/panel, distant no-op, actual
  opening, owner-thread typed before virtual exactly once, managed pair before the
  ordinary native success echo and one enable/disable cycle. No stale or duplicate
  routes can pass the scorer. Raw evidence and all inputs must be retained/rehashable.

No execution claimed here. The stock seed and actual client's nearest eligible panel
must pass on the installed artifacts; no fallback to fake payload or direct bus
injection. Native SCP-079/SCP-096/pry routes enqueue distinct deferred observations
with signed collider -1 and remain unverified here. Elevator/locker fixture source is
separate. Door events are one scalar projection for both immediate/deferred paths; a
static generated owner registration can consume them without moving the trigger,
changing their order, rejecting existing partial identity, or adding per-event
reflection/lookup. No ABI offset or cutover proposed by this fixture.
