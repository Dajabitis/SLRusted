# Private SCP-914 post cohort: source-only qualification inputs

The ignored native trajectory fails closed on missing assets. After a scheduled slot,
set SLRUSTED_TEST_DATA to the pinned PB1 root and SLRUSTED_STRICT_FIXTURES=1:

```text
cargo +1.99.1 test --locked --offline -p sl-game scp914_post_stock_trajectory_matches_phase_and_actor -- --ignored --nocapture --test-threads=1
```

Record one executed test, exact binary/pins, stdout/stderr and exit. The stock
Session fixture uses the real knob and key colliders, checks cooldown/duplicate
input, observes committed Coarse Medkit to Painkillers with closed doors, and
captures a second completion with the activator disconnected. No injected events.

The pinned plugin uses existing public typed and virtual APIs. Build it later
with SLForgeSdkPath; require fresh absolute SLFORGE_SCP914_POST_LOG. The offline
scorer compares an independent test catalog with actual same-run native phases,
managed log and selected witness cost rows. Do not mix independent native and
managed runs or score synthetic rows for acceptance.

Still needed: connect the same native trajectory to an installed Runtime driver
and run exact Named/Green/on/off/old-off/requested-old. Verify charges, retirement,
duplicate suppression and the precise old-requested refusal, not just an empty
log. Preserve immutable binary/SDK/Host/witness/data hashes and run one older
opt-in alongside this one. Variable item outcome remains outside this cohort.
