# SLForge Alpha 5: SCP‑914 outcomes and the NVD ADS pilot

Both APIs observe committed game state. No veto, change to vanilla rules or ABI22
change. SCP‑914 is on the `a96d390d` feature slice; the NVD example is on
`9c9573e7`. This is a source note, not a new RC.

## SCP‑914 item outcomes

Rust, inside a plugin registration method (returns the registration result):

```rust
registration.on_scp914_item_outcome(|_game, outcome| {
    for item in outcome.outputs() {
        println!("scene {}: {item:?}", outcome.scene());
    }
    Ok(())
})
```

C#, inside a plugin; dispose the token to unsubscribe before unload if needed:

```csharp
var subscription = Events.Scp914ItemOutcome(e =>
{
    foreach (var item in e.Outputs)
        Log.Info($"Scene {e.Scene}: {e.Source.Serial} -> {item.Kind}");
});
```

An outcome identifies the scene, setting and original world pickup or inventory
item. Ordered results distinguish world pickups (identity and optional position
or loaded rounds), inventory items, and reserve ammo (round count, no serial).
True consumption can have **zero** outputs. Skips, inapplicable or unchanged
recipes, and incomplete placements are not reported as consumption. An in-place
change can report a retained item. Results are immutable snapshots with no
owner IDs or live item handles. The managed bridge rejects unrepresentable
results rather than delivering an incomplete list.

## NVD ADS pilot

`slforge/examples/NvdAdsPilot` binds one opted-in living player incarnation and
the selected COM-18 serial. It starts at `waiting` and observes only committed
aim-state edges for that exact item. Switching away, removal or drop, role change,
disconnect and round restart clear the pilot instead of faking an ADS-off edge.
Reload clears enrollment; unload removes the command and subscriptions. Neither
changes actual aim state. This is not the original Anaconda item or a shield/visual
port. The pilot changes no weapons, damage, effects or visuals.

## Evidence and PB1 client checks

| Proof | Scope |
| --- | --- |
| `0a1acc6b` | Rust ADS layout test and five managed SDK assertions passed. |
| `9c9573e7` | In-process Rust/CoreCLR pilot passed committed ADS edges, exact item/life, and role/reload/unload. No stock client. |
| `a96d390d` | Seven managed SDK assertions and real Rust/CoreCLR fixture passed 0/1/many copied values, ordering and generation retirement. Mixed fixture uses explicit outcomes, not the station. |
| `ba98d5ae` | Three normal station scenarios passed after fixing only fixture cadence: zero/one/many and unchanged neighboring or locked item, inventory plus overflow, and reserve rounds plus world ammo. Separate native layout/ABI gates: seven checks passed. Earlier fixture attempts failed before reaching outcome assertions. |

**Original PB1 client: NOT RUN** on these slices. Short local checklist:

1. Hold a COM-18 with the opt-in pilot loaded. Run `nvd-ads-pilot enroll` and
   `nvd-ads-pilot status` through the local player command path. Aim, hold, and
   release: expect `on (1)` then `off (2)` with no extra edge while held.
2. Switch or drop the enrolled item, change role, and reload the plugin.
   Check `not enrolled`, then re-enroll and check the next real edge. Unload the
   plugin: the command disappears, while regular ADS still works.
3. With an outcome observer installed, check a consumed item (zero), a one-output recipe, and the SCP-1344 Very Fine recipe (multiple outputs). Compare each report with the actual world or inventory results, not just the station animation or sound.
