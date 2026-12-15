# SLForge scene components: first owner-thread gate

A scene object is local server state. It has **no NetId**, implicit visibility,
physical collider or Unity runtime. Existing `SLForge.SDK.World.GameObject`
continues to mean a network handle. Do not copy client assemblies into a plugin.

## Managed entry point

A linked host must opt in to `slforge_modules::scene::SceneModule` and provide
the optional method-only negotiated V1 bridge. This slice does **not** link it
by default. A missing provider is an error, not a local fallback. ABI 22 and
its events are unchanged. `contract.json` is the wire source; scene methods
return synchronous lifecycle records, not strict native service events.

```csharp
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using System.Numerics;

public sealed class Clinic : Plugin
{
    public override void OnEnabled() => OnServerReady(() =>
    {
        var entrance = SceneObject.Create("Entrance");
        var station = SceneObject.Create("Station");
        station.Transform.LocalPosition = new Vector3(1, 0, 0);
        station.SetParent(entrance, keepWorldTransform: false);
        var supply = station.AddComponent<Supply>();
        supply.Enabled = false;
        station.RemoveComponent(supply);
        entrance.Destroy(); // destroys station too
    });
    public override void OnDisabled() { }
}

public sealed class Supply : Component
{
    protected override void OnEnable() { /* acquire resources in an allowed phase */ }
    protected override void OnDestroy() { /* release cached handles once */ }
}
```

See `slforge/tests/SceneProbe/SceneProbe.cs` for a component using a real,
generation-aware `Pickup` via the existing `Pickups` API. The SDK's plugin
resource tracker remains the unload backstop. Lifecycle callbacks do not
grant access to unpublished game state: use a host owner command, not a raw
event borrow, for gameplay mutations. Do not mix the generated wire proxy
with the high-level facade in the same scope.

## Rust entry point

`Scene<O>` is deliberately neither Send nor Sync. Use one fresh instance per
native owner and round. The caller passes `&mut O` each time. There is no
retained pointer to the session. `Component<O>::on_phase` receives
`Context<'_, O>` with that borrow, its object and component IDs and the
current world pose. Use `ctx.destroy()` to request deferred self-destruction.
Typed `get`, `first`, `has` and `components` resolve only live handles from
this registry. A native owner must call `retire` explicitly before dropping
the world. Drop alone is not a callback. The retired registry rejects reuse.

## Semantics

* Rust stores the graph and schedules both native and managed lifecycles.
  The managed facade keeps callback instances, not a second transform graph.
  An opaque host tag selects the owner's negotiated epoch. Legacy requests,
  wrong-thread access, foreign epochs and stale handles cannot dispatch
  another owner's scene. Process-unique IDs are independent of network IDs.
* Position, XYZW quaternion and strictly positive component-wise scale must be
  finite. Rotation is normalized. There is no shear. A parent change either
  preserves the world pose (within floating-point tolerance) or keeps the
  local pose. A cycle or invalid descendant transform rejects the entire edit.
  Only the touched subtree is recomputed.
* Components attach in order; repeated types are allowed. Awake runs once,
  then Enable if enabled and active through all parents. A disabled or inactive
  component does not receive updates. Disable runs on a live-to-inactive
  transition; destruction is child-first, Disable if live, then Destroy once.
  A failed Awake skips Enable/Disable. A failing callback retires that
  component; remaining notifications still run before reporting the error.
  During terminal callbacks use cached resource handles, not the old transform.
* Destroying the current object from a non-terminal callback is deferred
  until that callback returns successfully. Terminal Disable/Destroy do not
  repeat destruction. If a callback fails, only its component is retired.
  Remaining stale notifications are skipped. Schedule other structural edits
  outside callbacks. Repeated destroy rejects the stale handle.
* Update is opt-in (`wants_update` or `ReceivesUpdates`). Call
  `advance` / `SceneObject.Advance` explicitly from an owner scheduler phase
  with positive finite seconds and a bounded callback budget. A rotating cursor
  visits only interested, active components. Maximum 4,096 objects and 8,192
  components per owner; maximum update budget 8,192. No automatic tick,
  Start, FixedUpdate, coroutines, PhysX or client rendering are implied.
* On first use the facade subscribes to the owner's RoundRestarted channel at
  maximum priority (equal priorities retain subscription order). The old
  scene retires; the next access creates a fresh registry. Failed activation
  and normal unload retire the scene **before** EndScope and OnDisabled.
  The native epoch-close path also removes residual state. This is lifecycle
  isolation for trusted plugins, not a security sandbox.

## Validation

From the repository root, use the existing shared Cargo target and one build
slot. Run `cargo test --locked --offline --jobs 2 -p slforge-modules --lib scene::`.
The binding check uses the real Rust exporter. Set
`SLFORGE_WRITE_SCENE_BINDINGS=1` for regeneration only, then unset and verify.
Run `slforge/tests/run-scene.ps1 -Nethost <nethost.dll> -Data <fixture-root>`
for an embedded CoreCLR round trip. It runs only the exact ignored fixture and
requires its explicit success marker. The isolated fixture registers the
provider in its test GameApp before owner drain; remove that test-only
registration when validating a host that already links it. This is not a
server launch, a client test, or a production registration claim.
