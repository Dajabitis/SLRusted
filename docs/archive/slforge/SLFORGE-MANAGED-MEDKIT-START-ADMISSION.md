# Optional managed stock Medkit start admission

The linked Rust policy and `Patches.Medkit.OnStartAdmission` use the same
exclusive `Medicine.MedkitStartAdmission` schema 1 target. A managed
plugin registers in `OnEnabled`. The callback receives copied connection,
player incarnation, serial and game Bleeding intensity. `DenyStart`
declines a valid ordinary Medkit request before native use state, lock or
positive status. `UseVanilla` never forces a start. The existing activation
policy is a separate target and keeps its existing behavior.

The native host installs the optional bridge only when it resolves
**both** `SetMedkitStartBridgeV1` and `HostMedkitStartV1`. The setter
checks schema, pointer width and registration context. A missing or
incomplete pair installs no binding. ABI22, event kinds and mandatory
tables are unchanged. A new matching managed Host+SDK without the
native bridge reports `NotSupportedException` on registration and
leaves native gameplay unchanged. Existing matched Host+SDK pairs may
omit both exports. Independently mixing old managed Host and new SDK
assemblies is not a compatibility guarantee.

The owner thread evaluates exactly the registered generation.
The policy registry copies the callback and upgrades its exact lease
then releases the lock before invoking author code; reentry and
registration/retirement during evaluation return Busy. The host checks
the active owner and the managed scope checks its exact loaded
instance, generation and token at invocation. An absent, stale, busy,
invalid or throwing decision falls back to native; a retired lease
cannot publish a copied decision. The two native phase flags and the
managed callback scope are restored when the synchronous call ends,
including exception paths.

Failed enable and unload withdraw the exact generation before
`OnDisabled`, independent of the activation lease. Native map cleanup
extracts the lease before dropping it or invoking registry cleanup.
Force detach and failed host stop withdraw this new target even when
the managed static manager was already cleared during teardown.

## Callback write boundary

The existing live-game phase rejects Game FFI. This admission alone
also denies legacy/negotiated native service dispatch and native
service drain before their application operations. For the supported
managed gameplay work APIs, both owner queue entry points decline work
originating in this callback. This covers `OnServerReady`,
`RunOnServerAsync`, `TryPostToOwner`, `TryPostForSender` and internal
defer; `RunOnce` and `RunEvery` reject before arming a timer. The managed
marker also flows with the normal .NET execution context.

This is not a sandbox or rollback for arbitrary plugin code.
Plugin-owned or directly managed services, subscription/command
metadata, app logging/config/files, and work accepted before admission
are outside this guarantee, as is intentionally bypassing normal
execution-context flow. The optional target does not run other
medicine or custom-appearance starts; it does not implement a healing,
dose, hint or refund policy.

## Targeted proof

The dedicated Rust tests check unlocked/reentrant owner decisions,
stale leases and phase restoration. The separate managed fixture
exercises the actual embedded CoreCLR path on a stock Session; distinguish
its observed results from source review of the production Game/service
dispatch guards. No stock client or game server process is required.
