# Private ItemUseCompleted witness (source only)

The normal player on_select_item and on_usable paths exercise a Medkit after
cancellation and then to completion. The native fixture sets up trusted stock
and custom consumables, sets health, and registers a native custom type and
instance. This setup does not prove that the Greenfield CustomItems SDK can
create or resolve a live instance. The gameplay proof checks health 20 to 85,
consumed inventory and absent custom record, and actual ItemRemoved before
ItemUseCompleted in the existing FIFO. Vanilla has null metadata; one custom
instance has Unicode including an embedded NUL, another a non-null empty string.
Both generations must match. Retained managed event objects are read again on
disable. A further completion after host stop is native-only.

Build the witness against the exact SDK via SLForgeSdkPath and matching native
test profile only in an assigned slot. Run verify_installed.py with --test-bin,
--nethost, --data, --named-host, --green-host, --old-host, --fixture, --manifest,
--output. Manifest v1 keys: version, head, old_head, native (test_bin/nethost),
managed (named/green/old flat filename to SHA256 maps), data
(schema/identities/items/mapgen/roles), and fixture digest. Keep a fresh output
outside the checkout and all inputs. Six arms: Named, current Green opt-in,
current Green idle, current Green off, pinned older Green off/requested.

Separately use Host.GameContracts --empty-roster with all other flags unset:
295/296 offer, invalid UTF-8/length/generation and copied pointer retirement.
The bounded Medkit proof does not cover SCP268/1576/330/244 special timing,
all variants, an original client, network authentication or performance.
No runtime was performed to create this source branch.
