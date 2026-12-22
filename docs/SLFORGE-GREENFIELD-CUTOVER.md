# SLForge Greenfield cutover

## Installed host

The server selects Greenfield as its only managed host. Set `slforge.enabled = true` and point `slforge.host` at `SLForge.Host.Game.dll`. Deploy that assembly with the matching SDK, Loader, Packages, `.deps.json`, `.runtimeconfig.json` and platform-specific .NET 8 nethost. Remove `managed_backend` from server or installation configuration. The standard Rust build includes Greenfield for little-endian x86-64 hosts. A build without Greenfield can still run the linked Rust modules in `rust-only` mode.

An installed Greenfield owner with active plugins must register 82 event routes plus the plugin command provider before startup succeeds. Rust supplies the complete route profile to C# at bootstrap. Individual route offers remain available to isolated test fixtures. An empty sealed roster can omit registrations according to the existing native proof rules.

`slforge reload <id>` captures immutable bytes from the configured package origin and validates the replacement before retiring the previous generation. `slforge unload <id>` unpublishes the addressed generation. Both commands require published game state on the idle owner thread. A retry can complete pending resource retirement without running `OnDisabled` again. The Loader retains the context and its dependency edges until resource cleanup is acknowledged. A failed reload may leave the original generation active, restore its previous code as a fresh generation, or report incomplete retirement.

## Native interface

| Entry or capability | Contract |
| --- | --- |
| `StartGameHostV2` | The trusted native owner passes the distinct event and game IDs, existing Services prefix, and a 40-byte `StartupInputs` record on x86-64. The record carries borrowed scope and capability pointer/length pairs and a `u64` full-route flag. Scope input is bounded at 64 KiB. |
| Live capability table, version 2 | The exact-size table carries a distinct service token, synchronous native service and event-drain functions, negotiated binding, the scalar policy registrar, and the existing typed game, player, gameplay, world, player-view and point-light tables. The host copies the callbacks and holds the lease through acknowledged retirement. |
| `UnloadGamePlugin`, `ReloadGamePlugin` | Both take the event owner ID, a borrowed UTF-8 module ID of at most 128 bytes, and its length. Results 0 through 7 mean success, unknown owner, invalid ID, busy owner, incomplete or failed transition, inactive ID, unchanged active generation, or restored prior code in a fresh generation. |
| `CallGameService` | Inputs are the event owner ID and one typed borrowed request descriptor. Service and method names are bounded at 128 bytes and the payload and reply at 1 MiB. An active generation publishes each service ID and version. Retrying a short output copies the previously produced response from Rust without repeating the call. |
| Scalar gameplay policies | The existing Rust Damage, Medkit activation and Medkit start registries keep their ordering and exclusivity. The managed owner registers an opaque ID and one typed synchronous callback. The callback receives copied values in a pure phase. Medkit start also denies service dispatch. Policy receipts are revoked before context release. |

The existing generated event, read and command wire layouts are unchanged. Rust hostfxr loading, game ABI definitions, callback admission, cost recording and resource permits live in `slforge-host`. The regular server does not link the `slforge-inprocess` crate. Named comparisons still compile as test-only references.

Negotiated services keep the generation epoch through scene teardown and then close it. Plugin resources that need live game state are released during a scoped shutdown or operator command. Greenfield retries unacknowledged resource sweeps. Sidecar packages share explicitly declared CLR contracts through the bounded shared assembly registry. Embedded packages retain their private dependency policy.

Sidecar packages also accept a bounded private managed DLL closure within the package directory. The loader pins assembly bytes before activation, verifies them before binding, resolves exact identities and loads private dependencies in the collectible generation context. Adjacent PDB and dependency metadata are accepted as side files. They do not participate in assembly resolution.

## Candidate evidence

Source `eb67d5f3` built for Windows x64 and Linux x64. The private candidate directory is `SLForge-Greenfield-eb67d5f3` under the cutover evidence root. It contains the debug server executables, platform nethost libraries and one Release .NET 8 managed host and SDK set. The production route configuration applied to those binaries. The local test inputs are excluded from the package.

| Check | Windows x64 | Linux x64 in WSL |
| --- | --- | --- |
| Full-profile startup and Rust operator reload/unload | Passed both installed cases with 82 registered routes | Passed both installed cases with 82 registered routes |
| Installed services, policy admission and resource retirement | Passed large reply retry, typed service error, the three gameplay policies, scene teardown and pickup retirement | Passed the same installed scenario |
| Shared and private sidecar closure | Passed managed identity, pinned dependency drift, dependency edges and reload/unload checks | Passed the same managed scenario |
| Real server loopback round smoke | Two scenes, one committed restart and four typed callback rows | Same exact count and ordering |
| Greenfield native contracts | 44 passed | 44 passed |

The wire generator and source checks passed all 52 cases on Windows. The managed Loader contract suite passed 18 groups on both platforms. On `8335fb38`, the strict `slrusted` unit-test suite passed 111 cases and reported 92 ignored on each platform. The updated restart case admits and retires 20 consecutive Greenfield owners and checks the hybrid and managed-only modes. The separate `slforge-host` and `sl-config` suites passed 17 and 52 cases respectively on both platforms.

On `746e60ea`, the module suite passed 26 cases and the game-table exporter matched the checked-in native fingerprint and generated C# declarations on both platforms.

The Windows server executable SHA-256 is `e23147cd05b7b63ac9f3b713bd102eec601deffc118dd48541e7c53569a4b024`. The Linux archive SHA-256 is `b4428c79d757caf8c828efd93fdf31d25dc1e93c72e7ef354dae9e6b9e5711f8`.

## Acceptance limits

Registration of the full 82-route profile and delivery of an individual route are separate checks. An exact route-by-route Windows and Linux functional run remains open. Named operator inventory and initial hot loading, remaining package layouts, and the v8 insertion-generation and reserve-ammo features also remain open. Named comparison fixtures and the `SLForge.InProcess` sources remain in the repository. The candidate is available for Atlas and .Diabelo to test locally. The previous [operator patch](proposals/greenfield-operator-lifecycle.patch) records the proposal that preceded the installed lifecycle implementation.
