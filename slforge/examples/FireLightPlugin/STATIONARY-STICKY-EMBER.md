# CEA source-migration pilot: one stationary ember

`StationaryStickyEmber.cs` adapts a purely cosmetic slice of the owner's
CustomEffectsAndItems `effects/Fire/Modules/Fires/StickyFire.cs`, lines 11 and
18–46. Local source SHA-256:
`156800b3c320aea90529e2bb2727761152afe1ce32f4d81f1fd6ae3c05f5c25a`.
Only its initial sphere appearance, size curve and owner-led retirement are
carried over; no original code, assets or dependencies are shipped.

Call `StationaryStickyEmber.Place(position)` in a trusted plugin's live owner
callback. The helper is deliberately not called by FireLightPlugin itself and
adds no command, permission or event subscription. It has no target or parent.
Drive the plugin's scene with `SceneObject.Advance(deltaSeconds, budget)` from
your owner scheduler. The ten-second countdown is measured only in delivered
component deltas, not wall time. One call to `Place` creates one visible,
noncolliding sphere. The position and color remain fixed. On the first update
the scale follows the original 0.25-to-zero curve, clamped to the host's minimum
nonzero transform scale. At 10 cumulative seconds the scene and toy are
removed. A caller can destroy the returned scene earlier. Reload unloads the
old scope and its toy; no wall timer or retained reference tries to act in the
next scene.

Moving attachments, the color fade, damage, spread, pooling, audio, audience
selection and client rendering are outside the pilot. This is not a full port
of StickyFire or CustomEffectsAndItems.

## Acceptance (pending on this pilot revision)

The previously verified [embedded scene lifecycle](../../../docs/archive/slforge/09_CONTRACT_LEDGER.md#standard-damage-patch--linked-scene-acceptance-15-dec-2026)
proves owner-scene updates and generation retirement. The existing
`run-scene.ps1 -Nethost <local-net8-nethost.dll> -Data <pinned-PB1-data>`
gate now links this exact source and tests it in-memory with real CoreCLR,
matching SDK/Host, and the shared Cargo target. Select
`slforge::tests::public_api::scene_fixture::scene_owner_round_trip` (ignored
until explicitly selected). A PASS prints `SLFORGE_STICKY_EMBER_PILOT_VERIFIED=1`
only after all of the following:

- One sphere at the configured position, scale 0.2; scale 0.125 after a
  five-second owner delta; no toy and a retired scene handle after another
  five seconds.
- A second instance is still present before reload and has no collision.
  Reload removes its old ID; the existing fixture requires the previous
  scene handle to reject access and only the fresh generation runs next.
- The surrounding scene, timer and resource-cleanup assertions still pass.

No game process, socket, client or downloaded assets are required. The added
pilot and assertions have not been built or run in the source-only review.
