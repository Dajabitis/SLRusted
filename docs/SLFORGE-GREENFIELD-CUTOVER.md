# SLForge Greenfield cutover

## Installed host

The server selects Greenfield as its only managed host. Set `slforge.enabled = true` and point `slforge.host` at `SLForge.Host.Game.dll`. Deploy that assembly with the matching SDK, Loader, Packages, `.deps.json`, `.runtimeconfig.json` and platform-specific .NET 10 nethost. Remove any `managed_backend` field from server or installation configuration. The standard Rust build includes Greenfield for little-endian x86-64 hosts. A build without Greenfield can still run the linked Rust modules in `rust-only` mode.

An installed Greenfield owner with active plugins must register 82 event routes plus the plugin command provider before startup succeeds. Rust supplies the complete route profile to C# at bootstrap. Individual route offers remain available to isolated test fixtures. The full profile supports subsequent operator load from an initially empty roster. Narrow test profiles may seal an empty roster under the native proof rules.

`slforge load <package>` scans only configured package roots and accepts an unambiguous manifest ID or sidecar directory leaf. `list` and `info <id>` report the active generation inventory. `slforge reload <id>` captures immutable bytes from the configured package origin and validates the replacement before retiring the previous generation. `slforge unload <id>` unpublishes the addressed generation. Load, reload and unload require published game state on the idle owner thread. A retry can complete pending resource retirement without running `OnDisabled` again. The Loader retains the context and its dependency edges until resource cleanup is acknowledged. A failed reload may leave the original generation active, restore its previous code as a fresh generation, or report incomplete retirement.

## Native interface

| Entry or capability | Contract |
| --- | --- |
| `StartGameHostV2` | The trusted native owner passes the distinct event and game IDs, existing Services prefix, and a 40-byte `StartupInputs` record on x86-64. The record carries borrowed scope and capability pointer/length pairs and a `u64` full-route flag. Scope input is bounded at 64 KiB. |
| Live capability table, version 3 | The exact-size table carries a distinct service token, synchronous native service and event-drain functions, negotiated binding, the scalar policy registrar, and the existing typed game, player, gameplay, world, player-view and point-light tables. The host copies the callbacks and holds the lease through acknowledged retirement. |
| `LoadGamePlugin`, `UnloadGamePlugin`, `ReloadGamePlugin` | Both take the event owner ID, a borrowed UTF-8 module ID of at most 128 bytes, and its length. Results 0 through 7 mean success, unknown owner, invalid ID, busy owner, incomplete or failed transition, inactive ID, unchanged active generation, or restored prior code in a fresh generation. |
| `DescribeGamePlugins` | Owner ID, optional borrowed ID of at most 128 bytes, UTF-8 output buffer and written length. Output bounded at 64 KiB. |
| `CallGameService` | Inputs are the event owner ID and one typed borrowed request descriptor. Service and method names are bounded at 128 bytes and the payload and reply at 1 MiB. An active generation publishes each service ID and version. Retrying a short output copies the previously produced response from Rust without repeating the call. |
| Scalar gameplay policies | The existing Rust Damage, Medkit activation and Medkit start registries keep their ordering and exclusivity. The managed owner registers an opaque ID and one typed synchronous callback. The callback receives copied values in a pure phase. Medkit start also denies service dispatch. Policy receipts are revoked before context release. |

The event, read and command wire layouts retain their existing fields. The live game table uses fingerprint `fnv1a64:669b6c9381b8495f`. Inventory rows carry an aligned 64-bit insertion generation (16-byte record). Player table entries for the exact reserve and magazine writes append two typed functions, and the user ID read a third. Selection, drop, firearm reads and attachment writes carry an insertion generation. Rust validates identities under the owner permit and updates gameplay state and the existing owner/spectator synchronization. No additional event IDs are introduced.

Rust hostfxr loading, game ABI definitions, resource permits, callback admission and cost recording live in `slforge-host`. The old Rust crate and managed InProcess project, test backend switch and Named dispatch mechanisms are removed. The active runtime uses Greenfield even in test fixtures.

Negotiated services keep the generation epoch through scene teardown and then close it. Plugin resources that need live game state are released during a scoped shutdown or operator command. Greenfield retries unacknowledged resource sweeps. Sidecar packages share explicitly declared CLR contracts through the bounded shared assembly registry. Embedded packages retain their private dependency policy.

Sidecar packages also accept a bounded private managed DLL closure within the package directory. The loader pins assembly bytes before activation, verifies them before binding, resolves exact identities and loads private dependencies in the collectible generation context. Adjacent PDB and dependency metadata are accepted as side files. They do not participate in assembly resolution.

## Historical candidate evidence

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

## Final candidate evidence

The implementation checkpoint `8b4b8980` restored insertion generation, reserve and magazine writes, operator load and roster queries. The installed inventory and operator witness passed Windows and Linux. The SDK assertion suite passed 1,026 checks. At cleanup checkpoint `06402d28` the Rust and managed InProcess projects and test backend switch were deleted. The native server libtests reported 110 passed, 0 failed and 90 ignored on Windows and Linux.

The [ignored-test audit](SLFORGE-1.0-IGNORED-TESTS.csv) covers the 92 baseline ignored tests individually. Three Named-only cases were retired, 33 migrated, 45 retained with their fixture requirements, and 11 classified as conditional old-prefix controls. The new installed inventory/operator case brings the current total to 90 ignored libtests. This audit includes fixtures beyond the route acceptance matrix.

The local candidate uses the runtime source of `06402d28` and the corrected fixture source of `04dd6ce4`. Subsequent changes to fixture drivers and documentation do not change the production runtime. The [route acceptance matrix](SLFORGE-1.0-ROUTE-ACCEPTANCE.csv) records functional delivery of all 82 agreed routes on each platform.

| Check | Windows x64 | Linux x64 (WSL Ubuntu) |
| --- | --- | --- |
| Strict native server libtests | 110 passed, 90 ignored | 110 passed, 90 ignored |
| Installed fixture matrix | 90 successful cases across 53 distinct ignored selectors | 90 successful cases across 53 distinct ignored selectors |
| Healed interest and copied payload | Four real owner cases passed | Four real owner cases passed |
| Actual loopback arrival, departure, ordinary door and round scenarios | Passed, including automatic and operator restart | Passed, including automatic and operator restart |
| Event route acceptance | 82/82 | 82/82 |
| Host.Game managed contract groups | 35 passed | 35 passed |
| Host.Loader managed contract groups | 18 passed | 18 passed |
| Native `slforge-host` and `sl-config` | 17 and 52 passed | 17 and 52 passed |

The SDK suite also passed 1,026 assertions after rebuilding from the exported developer kit with .NET SDK 8.0.419. The native insertion-reuse regression, stock medkit admission retry and damage-patch retirement test passed on Windows. The initially unsuccessful fixture runs and their corrected reruns are preserved in the evidence directory. Every positive route receipt links to an actual isolated managed event witness or scored loopback scenario. The per-route cohorts exercise narrower profiles where required by the fixture; the installed inventory/operator, public API and loopback tests use the full production profile.

Local evidence root: `D:\SLRusted-Coordination\Greenfield-final-d4f48f88`. The matrix evidence columns are relative to that directory. The private candidate for Atlas and .Diabelo is `SLForge-Greenfield-04dd6ce4`, with the Windows and Linux executables and corresponding nethost libraries alongside the shared managed payload. These are debug native builds targeting local testing; official-client and production-load acceptance are separate.

| Artifact | SHA-256 |
| --- | --- |
| Windows executable | `9fb03d3e33dbc374daf54551c4cab3913bf07b7f8c9a707493e15799ef9a1ce6` |
| Linux executable | `76b65dd77138a4c0a132d1c0132e24b905aae5aca823a8cf4f8767277fc663f1` |
| Shared SDK DLL | `ac4162f9c3976161b568bf65883b063f825d4d3a2d153d029f272ef811c1ca40` |
| Shared Host.Game DLL | `b263ba51287aeccc0f283ac6000e669beb51c4404f02a9f958a8fd14e537827c` |
