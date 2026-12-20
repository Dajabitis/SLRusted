# Private Intercom game-state witness (source-only)

With the sole validation slot, build the exact native slrusted libtest,
Named/InProcess and Greenfield/Game and the witness via /p:SLForgeSdkPath (same SDK).
Pin the old accepted 8b04410 Greenfield closure separately (344 predecessor).
Use existing pinned PB1 schema, identities, mapgen, roles, items. Full flat hashes,
native/nethost, fixture and exact clean current/old SHAs go in a v1 custody manifest.
Run `verify_installed.py --test-bin ... --nethost ... --data ... --named-host ...
--green-host ... --old-host ... --fixture ... --manifest ... --output ...`.
One exact ignored selector `installed_stock_intercom_post_cohort`, one process
per arm: Named/Green/idle/off/old-off/old-requested.

Pinned extracted Intercom asset 3124200942 (range 5.3, wakeup 1.5, sustain 0.8),
actual owner Session state and wire syncvar are scored. A synthetic three-byte
frame enters through the existing game Session voice ingress; no microphone,
private audio, live account, sockets or Central. Check unready, wrong sender,
out of range, muted, Starting not an event, one committed start (46), one
parameterless silence end (47), cooldown, then real repeated native transitions
after host stop. Active routes expect two typed, two legacy and two exact
cost charges; idle/off expect zero managed callbacks/costs, not zero crossings.
Separately run `Host.GameContracts --empty-roster <fresh absolute dir>` for 359/360
all-or-none, malformed start input and two copied retired pointers.
Not audio output/playback/auth/original client, admin/departure actor variants,
live player resolver parity, or a runtime result yet.
