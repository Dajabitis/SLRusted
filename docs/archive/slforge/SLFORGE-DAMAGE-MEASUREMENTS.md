# SLForge damage dispatch: reproducible comparison, 2026-12-14

The original **+19%** was a Rust **test-profile, same-binary** comparison
of a raw callback and the new transactional callback, not a 19% slowdown
across server versions. These are two different questions. Neither benchmark
measures multiplayer throughput. The fix preserves ABI 22 and public API.

| Snapshot | Source | Managed ABI |
| --- | --- | --- |
| f9b19464 | `f9b194649463672c1f4e0257ae09ef0fad53822c` | 21, raw only |
| 687b698a | `687b698a93c96c772881cfaeeeac6db1e46c2d5a` | 22, raw and facade |
| fixed | `46860882e75a89672859d49234bc051ef6d05a2c` | 22, raw and facade |

The comparison used a test-only overlay on the two old snapshots, not a
backport of the new facade. The current report and
[native wrapper plan](SLFORGE-NATIVE-WRAPPER-PLAN.md) are documentation
after the code commit. No new module loader or generator was implemented.

## Original workload: one listener halves damage

[Paired driver](../../../crates/sl-game/tests/custom_items/bench.rs): both handlers
see a newly constructed event, no attacker, no role or identity enrichment,
and input 20. Both must produce 10; -1 and zero are also checked. This
bypasses Session and CoreCLR. Times in ns/event including event construction.

| Build | Source | Raw | Public | Difference of medians |
| --- | --- | ---: | ---: | ---: |
| Historical test build | 687b698a report | 227.00 | 270.10 | +43.10 (+19.0%) |
| Test / debug | 687b698a | 226.04 [216.94–226.28] | 268.01 [266.63–272.49] | +41.97 (+18.6%) |
| Test / debug | fixed | 218.93 [217.72–227.74] | 252.17 [249.63–258.59] | +33.24 (+15.2%) |
| Release | 687b698a | 16.41 [16.32–16.62] | 18.35 [17.70–18.39] | +1.94 |
| Release | fixed | 16.31 [15.51–20.26] | 15.93 [15.61–21.93] | -0.38, ranges overlap |

Except for the historical line: three fresh processes per build, seven
alternating batches of 100,000 per process. Report the **median of process
medians** with [minimum–maximum process median], not minimum or tail latency.
The fixed public handler retains a measurable debug cost. There is no evidence
that the small negative Release difference is a real speedup over raw.

### What changed and what the profiles establish

* **Rust transaction.** Both registrations go through the same scoped
  EventBus dispatch, lifetime check and dynamic callback. The raw path edits
  the event directly. The [public adapter](../../../crates/sl-game/src/slforge_sdk.rs)
  copies victim identity, role, flags, damage and cancellation into an isolated
  editable value. It validates proposed damage, catches plugin failures and
  commits changes only on success. A cancellation cannot be undone. This
  is not a live player lookup. Neither path uses a managed object, a new lock,
  a heap allocation or FFI in this benchmark. The failure count increments
  only on error. The raw event is 56 bytes on this target in all snapshots.
* **Compiler evidence.** Inspecting LLVM IR of the actual monomorphized
  `EventBus::subscribe_inner` callbacks for both the half and +1 workloads,
  the previous Release build materialized a 32-byte staged stack slot, eight
  stores before the unwind path, a separate checked `Hurting::set_damage`
  invocation, then the raw setter. After inlining short checked accessors,
  caching original damage/cancel and simplifying the guarded result, these
  two optimized callbacks have no staged alloca or staging stores. Three
  floating-point comparisons and the final checked raw setter remain.
  These two bodies can be optimized more than an arbitrary fallible plugin
  reading role data. In debug the staged stack slot and guarded callback
  remain, though the seven separate victim getter calls have been inlined.
  Registration, panic rollback and scope expiry are still exercised in tests.
  This identifies a materialization and call-boundary cost, not a precise
  runtime split of every instruction or a claim that unwind handling is free.
* **Game hook.** The previous new Session hook fetched the victim team
  unconditionally, even without subscribers. This cannot explain the original
  isolated benchmark. The fix reuses the role already read for damage, lazily
  shares team resolution with enemy classification and skips event creation
  on an empty bus. Team comes from the game data, including non-body SCPs.
  With listeners the precheck and dispatch both look up the event type.
  The one-listener Session timing still costs more than f9b19464; the extra
  snapshot semantics and the precheck are real work. The probe does not
  isolate their individual costs. No new lazy dispatch API was introduced.
* **Managed path.** A fresh BeforeDamageEvent remains private to one plugin
  per dispatch. Identity values are no longer duplicated in separate backing
  fields or a second stored victim snapshot. The value getter constructs the
  same immutable snapshot without FFI. PluginManager reuses the validated
  dictionary lookup. No cancellation, mutable-event isolation, priority,
  owner-thread, depth, resource, timing or reload guards were removed.
  These handlers read Damage, not repeated Player/Role; the memory saving
  does not imply a faster managed-only handler or every getter.
* **Cost callback.** An interested managed plugin also reports timing to the
  real [native sink](../../../crates/slforge-inprocess/src/cost.rs). Previously it
  owned the two decoded names and then built another owned map key, even
  on a hit. For 10-byte IDs and the 13-byte operation `before_damage` this
  exactly accounts for 4 requests / 46 bytes. Validated immutable UTF-8 is
  now borrowed only while pinned; a nested ordered map uses borrowed lookup
  and owns new keys. Both registry mutexes, opaque token, error handling,
  512-pair bound and sorted output remain. First-use buckets and keys still
  allocate. An explicit cost drain clones the plugin ID per row outside the
  lock and makes the next insertion cold. Lock contention was not measured.

## Controlled fanout

Every positive callback adds one to 10, result **10 + N**, uncancelled.
The fixture uses Universal / Unknown with victim and attacker identities,
plus victim state on ABI 22. One module/plugin, N handlers, **not N plugins**.
Host load, registrations, unload and allocation probes are outside timing.
Each run checks no callback after removal; Rust confirms no callback failures.

Numbers are **Release ns/event**, median of 3 process medians [range], each
process median of 7 batches after 10,000 warmups (2,000 for Session). Three
process orders: ABC, BCA, CAB, where A/B/C are the table's three revisions.
Native and managed jobs rotate within batches where applicable. Independent
host call counts and all seven samples were checked for each of the 315
process rows. The rotation used frozen per-revision executables and matching
assembly hashes, with a new process and new fixture folders each time.
An earlier stale shared-target binary failed ABI matching and is excluded.
No CPU pinning; ranges reflect load/JIT/GC variability. Sub-ns differences
and overlapping ranges are not evidence of speedups.

### Pure Rust and controls

The [native probe](../../../crates/sl-game/tests/custom_items/damage_matrix.rs)
uses the real scoped event bus before starting the host. 100,000 events per
batch (10,000 at 100 listeners). `guard` stages just the scalar and wraps
the edit in a fallible guard; `validate` also checks bounds. These controls
can be optimized for their simple callback. They are **not** an estimate
of the cost of panic handling alone. Each reported row had zero Rust heap
requests in the separate 4,096-event counting block.

| Layer | Handler | Source | 0 | 1 | 10 | 100 |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| rust | legacy | f9b19464 | 2.12 [2.03–2.24] | 16.73 [16.45–17.30] | 52.27 [52.03–54.30] | 395.48 [394.34–399.26] |
| rust | legacy | 687b698a | 2.12 [2.12–2.19] | 16.02 [15.84–16.11] | 52.17 [51.39–52.74] | 386.42 [382.25–386.70] |
| rust | legacy | fixed | 2.23 [2.14–2.28] | 16.39 [15.91–16.40] | 58.50 [53.15–82.42] | 418.05 [416.18–420.19] |
| rust | facade | 687b698a | 2.14 [2.12–2.17] | 18.02 [17.96–18.17] | 80.61 [80.05–81.56] | 681.23 [678.14–709.87] |
| rust | facade | fixed | 2.24 [2.13–2.28] | 16.18 [15.79–16.80] | 55.23 [54.94–88.08] | 433.43 [429.97–433.79] |
| rust | guard | f9b19464 | — | 16.52 [16.33–16.69] | — | 435.19 [423.78–443.85] |
| rust | guard | 687b698a | — | 15.99 [15.96–17.19] | — | 433.19 [430.70–456.66] |
| rust | guard | fixed | — | 16.55 [15.74–17.01] | — | 444.50 [431.50–454.25] |
| rust | validate | f9b19464 | — | 16.91 [16.39–17.05] | — | 416.28 [414.95–429.80] |
| rust | validate | 687b698a | — | 17.24 [16.00–17.78] | — | 434.03 [427.25–444.40] |
| rust | validate | fixed | — | 17.30 [16.18–17.43] | — | 440.17 [431.14–449.35] |

The old raw path does not show a 19% loss between the two historical
revisions. There is still a fixed-vs-687b698a raw increase for high fanout:
386.42 to 418.05 ns at 100. In the fixed build 100 protected edits cost
433.43 ns vs 418.05 raw, down from 681.23 vs 386.42. The old 687b698a
facade penalty is much larger than the scalar controls. The data do not
prove one cause for every raw timing fluctuation.

### Managed only

[Driver](../../../slforge/tests/SLForge.SDK.Tests/DamageMatrix.cs) calls the SDK
typed dispatch using the same [plugin](../../../slforge/tests/FixturePlugin/DamageCostProbe.cs).
`managed-new` includes constructing the event; `managed-reuse` resets a
prebuilt object as a measurement control only. No FFI, PluginManager,
tag scope or cost sink. 100,000 events per batch (20,000 at 100 listeners).

| Layer | Handler | Source | 0 | 1 | 10 | 100 |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| managed-new | legacy | f9b19464 | 30.42 [30.27–30.73] | 47.62 [47.09–51.12] | 203.67 [203.07–204.12] | 1776.62 [1761.22–1779.98] |
| managed-new | legacy | 687b698a | 36.10 [32.80–40.61] | 51.56 [51.05–55.18] | 209.31 [205.14–215.94] | 1799.33 [1778.31–1900.56] |
| managed-new | legacy | fixed | 38.23 [35.31–41.27] | 58.73 [51.84–61.10] | 212.41 [209.09–218.22] | 1811.89 [1792.88–1874.43] |
| managed-new | facade | 687b698a | 34.95 [32.95–39.06] | 51.55 [50.49–57.31] | 214.58 [213.54–217.39] | 1823.24 [1801.01–1824.99] |
| managed-new | facade | fixed | 38.60 [35.73–39.74] | 56.54 [50.59–59.86] | 213.90 [206.92–215.00] | 1791.53 [1750.94–1797.30] |
| managed-reuse | legacy | f9b19464 | 14.29 [14.15–14.73] | 25.83 [25.05–30.08] | 187.92 [180.94–191.38] | 1747.19 [1727.41–1749.96] |
| managed-reuse | legacy | 687b698a | 14.53 [14.22–14.79] | 26.15 [26.15–26.22] | 178.83 [178.20–185.52] | 1775.60 [1753.62–1802.01] |
| managed-reuse | legacy | fixed | 14.97 [14.12–15.05] | 27.22 [27.15–28.47] | 188.68 [180.20–198.53] | 1746.19 [1728.39–1815.95] |
| managed-reuse | facade | 687b698a | 14.70 [14.09–14.82] | 26.23 [26.19–26.32] | 179.27 [178.49–180.31] | 1763.49 [1714.20–1826.38] |
| managed-reuse | facade | fixed | 15.16 [14.75–16.13] | 29.48 [27.16–29.64] | 181.40 [179.04–186.96] | 1746.53 [1736.23–1890.75] |

### Production bridge and separate game-hook controls

`bridge` starts the real matching .NET host and loads one fixture through
its normal plugin command. It goes from the Rust EventBus through
`production::attach`, Host::damage, the ABI, PluginManager, staged C# dispatch
and the native cost sink, back to a checked mutable Rust result. It uses a
synthetic event, not a game client. At zero subscriptions the native adapter
is attached but **the interest gate skips the damage transition**. For N>0
the cost snapshot must grow by exactly one measured plugin call per event,
not one per listener. This checks plugin calls, not raw FFI transition counts.
30,000 events per batch (10,000 at 100). A separate `host-idle` row has one
native listener and the attached adapter with no interested managed plugin.

`session-zero` separately calls Session::deal_damage with zero Universal
damage to keep HP and network queues steady. 20,000 per batch. A separate
positive hit verifies 100 HP becomes 90 or 89. This is not a measurement
of positive damage application, death, replication or server TPS.

| Layer | Handler | Source | 0 | 1 | 10 | 100 |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| bridge | legacy | f9b19464 | 22.45 [22.25–24.97] | 554.60 [544.05–576.74] | 717.69 [712.71–891.98] | 2635.04 [2320.61–2730.11] |
| bridge | legacy | 687b698a | 26.93 [22.36–32.13] | 592.88 [582.18–595.99] | 763.64 [755.11–766.84] | 2374.34 [2363.20–2537.62] |
| bridge | legacy | fixed | 24.59 [22.80–24.91] | 355.95 [349.12–368.52] | 507.54 [507.11–515.48] | 2092.97 [2081.99–2093.33] |
| bridge | facade | 687b698a | 26.18 [22.28–26.34] | 576.11 [573.94–579.86] | 753.24 [742.94–767.69] | 2364.96 [2329.25–2508.92] |
| bridge | facade | fixed | 23.01 [22.24–23.36] | 351.33 [351.12–352.17] | 499.91 [495.92–517.56] | 2049.65 [2048.82–2065.69] |
| session-zero | legacy | f9b19464 | 262.31 [258.64–268.10] | 279.46 [274.04–284.86] | — | — |
| session-zero | legacy | 687b698a | 290.50 [280.46–292.26] | 307.38 [306.76–309.98] | — | — |
| session-zero | legacy | fixed | 250.22 [242.16–259.78] | 317.32 [307.75–323.50] | — | — |
| session-zero | facade | 687b698a | 290.26 [281.54–295.70] | 305.91 [299.77–309.77] | — | — |
| session-zero | facade | fixed | 243.83 [238.94–284.28] | 310.60 [303.38–320.84] | — | — |
| host-idle | legacy | f9b19464 | — | 25.84 [25.83–26.79] | — | — |
| host-idle | legacy | 687b698a | — | 27.55 [25.88–34.81] | — | — |
| host-idle | legacy | fixed | — | 27.34 [26.17–31.42] | — | — |

There is no C# dispatch inside a pure Rust module. An **attached but idle**
host still has a Rust subscriber and a mask/ownership check: fixed 27.34 ns
with one raw handler vs 16.39 without the host. Do not equate this case to
an empty bus. Empty Session raw improved 290.50 to 250.22; one raw listener
went from 307.38 to 317.32, one protected listener 305.91 to 310.60.
A single lookup across crates would need another dispatch interface or
different public subscription semantics; that is outside this change.
The live bridge improved despite the SDK-only fresh-object one-handler
median increasing 51.55 to 56.54 ns (overlapping ranges).

### Allocation cross-check

Bytes/event, values repeat across all three process launches. TLS counts
Rust allocation requests/requested bytes, not retained memory or CLR internals.
Managed figures use GC.GetAllocatedBytesForCurrentThread. For the bridge
two warmed PlayerAdded marker pairs on the same thread bracket 4,096 events;
subtract the adjacent empty pair. The first warmup reading is never used.
The managed-only counter uses its own untimed batch. Zero listeners in the
managed-only “fresh” control still explicitly construct an event.

| Layer | f9b19464 | 687b698a | fixed |
| --- | ---: | ---: | ---: |
| Native-only and Session, Rust bytes | 0 | 0 | 0 |
| Managed-reuse, managed bytes | 0 | 0 | 0 |
| Managed-new, managed bytes | 104 | 120 | 96 |
| Bridge 0, Rust + managed bytes | 0 + 0 | 0 + 0 | 0 + 0 |
| Bridge 1/10/100, Rust requests / bytes | 4 / 46 | 4 / 46 | 0 / 0 |
| Bridge 1/10/100, managed bytes | 176 | 192 | 168 |

The 72-byte difference between fresh SDK and interested host is measured
here, not uniquely attributed to any one scope or runtime component.

## Reproduction and verification

Windows x64, rustc 1.99.1 (58cf8f9c3), .NET SDK 10.0.200, net8.0 x64
host pack 8.0.25, managed Release, tiered compilation disabled for probes.
Full checkout at the docs commit, **clean** working directory, pre-existing
local fixtures, dependencies, target and git history required. No assets
or executable files are distributed with the review copy. Use a new source
directory outside the repository. Only one Cargo process at a time.

```powershell
$env:CARGO_TARGET_DIR='D:\SLRusted-build-cache\target'
$env:SLRUSTED_TEST_DATA=(Resolve-Path data).Path
$env:SLRUSTED_STRICT_FIXTURES='1'
$env:CARGO_NET_OFFLINE='true'
$nh='C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
$work=Join-Path 'D:\SLRusted-build-cache' ('damage-sources-'+[guid]::NewGuid())
python -I slforge/tests/prepare-damage-baselines.py $work --include-head
if ($LASTEXITCODE) {throw 'Snapshot preparation failed'}
foreach ($order in 'ABC','BCA','CAB') {
    foreach ($letter in $order.ToCharArray()) {
        $revision=@{ A='f9b19464'; B='687b698a'; C='fixed' }[[string]$letter]
        $dir=Join-Path $work $revision
        $options=@()
        if ($revision -eq 'f9b19464') { $options=@('-Baseline21') }
        if ($revision -eq 'fixed') { $options=@('-RequireStableAllocations') }
        $runner=Join-Path $dir 'slforge/tests/measure-damage.ps1'
        powershell.exe -NoProfile -File $runner -Nethost $nh @options |
            Tee-Object -FilePath (Join-Path $work "$order-$revision.txt")
        if ($LASTEXITCODE) {throw "Matrix failed: $order/$revision"}
    }
}
```

[Preparation](../../../slforge/tests/prepare-damage-baselines.py) exports pinned
Git blobs with no checkout switch. The ABI 21 overlay omits only SDK-22
probe blocks, shares the TLS counter, and compiles matching baseline SDK
and host. The fixture path override is test-only. The [runner](../../../slforge/tests/measure-damage.ps1)
refreshes affected **temporary** source roots to avoid stale relative Cargo
fingerprints without cleaning, changing flags or creating another target.
It checks source ABI, driver path, matching host, fixture hashes, counts,
results and completion markers. Run the exact commands with `-TestProfile`
on the runner for the separate debug probe. To reproduce the two half-damage
profiles run immediately in each corresponding prepared ABI-22 root after
its matching matrix (do not switch sources between build and measurement):

```powershell
cargo test --locked --offline --jobs 2 -p sl-game --test custom_items --release -- --ignored --exact bench::paired_public_api --nocapture --test-threads=1
cargo rustc --locked --offline --jobs 2 --profile release -p sl-game --test custom_items -- --emit=llvm-ir
# For test profile: omit --release in the first command and use --profile test in the second.
```

Inspect the newest matching `custom_items-*.ll` in the same profile's
`deps` directory before switching source snapshots. Look for `PublicHalf`
and `damage_matrix::Public` under `Registration::on_hurting`. For the full
rotation we retained the exact three driver binaries outside the checkout
and verified their SHA-256 and four managed assembly hashes per revision.
The commands above rebuild from the snapshots for portability. The fixed
rotations used the production and callback sources in the code commit;
the final probe transposes only the result array outside timing for Clippy.
A final Release rerun with the submitted harness passed all cells and
allocation limits (N=1 Rust facade 16.15, managed bridge 353.24 ns). This
extra check is not folded into the three-process figures.

| Rotation | Driver SHA-256 |
| --- | --- |
| f9b19464 | `a5edfefc44c9a9d25367cebfc0a9d04483a505cfd698eb8142c62df3882f6f5a` |
| 687b698a | `6793a78fbdd187741e782e443735eaf08fe8b95ca561b5cd4d36488746ae78e7` |
| fixed | `354a29fe1b553fa1900d59c6afa342df8890fd09889eeb7ef843192534d2fcc4` |

### Final gates

* 439 managed checks; HelloPlugin Release build; six real C# and six Rust
  scenarios (welcome, damage, injector, bleeding, admin, world). The
  [managed runner](../../../slforge/tests/run-public-api.ps1) requires a positive
  six-plugin marker, not a zero-test exit.
* 55 distinct targeted Rust test names passed: 12 custom-items integration,
  5 cost registry, 7 production host/layout plus the opt-in legacy rejection,
  8 plugin API, 3 custom-items units, 1 effects unit, 14 damage units,
  1 game layout and 3 real in-process CoreCLR round trips. Separately ran
  both opt-in benchmarks. Error and panic rollback, sticky cancellation,
  invalid values, bounds, kill sentinel, stale lifetime and retirement tested.
* `slforge-export --game-tables-check` matched both generated outputs,
  ABI 22 with fingerprint `fnv1a64:7e64d02e966f7de4`, 7/75/15 extension
  slots. NativeDamage layout checked separately. No new event kinds.
* `cargo fmt --all -- --check` and strict Clippy with `--all-targets -- -D warnings`
  passed for sl-game, sl-plugin-api, slforge-modules, slforge-inprocess
  and slrusted. Builds used `--locked --offline --jobs 2`.
* No full workspace sweep, live client, Central Server, public match, cross-OS
  comparison or contention/load test. No production networking was needed.
