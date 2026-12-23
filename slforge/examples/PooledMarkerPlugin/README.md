# Temporary marker lease (source-migration example)

This original SLForge sample ports the behavior of a delayed return, not the
source or binary of a Unity primitive pool. The legacy callsite advances a rent
number for each rental, ignores a second return and captures that number in a
delayed callback. The same rule is explicit in [MarkerSlot.cs](MarkerSlot.cs).

* Use `pooled-marker rent` from a player command surface. After the owner
  drain it tries to place one noncolliding marker for that living player for
  five seconds. `pooled-marker return` releases that player's current lease
  early. A second return is a no-op. The command response only means queued.
* One logical slot is shared by this plugin instance. Every successful rental
  receives a new, private `ClientVisual` handle and a strictly increasing lease
  serial. Returning destroys the current visual and cancels its own deadline.
  A late callback still checks the captured serial; it cannot end a newer rent.
* The callback runs on the owner queue via `RunOnce`. Unload retires pending
  work and the host's tracked visual. No new event, slot, wire type or SDK
  service. This does not pool native objects, reproduce a global effect budget,
  guarantee wall-clock execution while the owner is stalled or show markers
  globally. A full owner queue may reject the one-shot expiry. In that case
  return the marker explicitly or unload the plugin; this sample keeps at most
  one lease and does not add its own retry scheduler. It does not claim stock-client rendering.

The example targets .NET 10 and the current SLForge SDK with sender-safe command
post and cancellable owner timers. Build the project and use the provided
manifest for a trusted local installation. For an embedded proof without a server
or client, use [run-pooled-marker.ps1](../../tests/run-pooled-marker.ps1).
