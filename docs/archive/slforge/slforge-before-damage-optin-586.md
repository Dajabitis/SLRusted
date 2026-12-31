# BeforeDamage on 5750: test-only opt-in and real mixed-prefix rejection

This leaf starts at exact 5750e059. It imports the staged proposal
validation contract from df2004cc (including equality at native f32
precision) without importing any historical generator, ABI definitions
or managed Host code. Only test binaries have a Rust decision registration;
the current generated C# offer stays null at Events+40 and Drop remains
at +48. Normal binary behavior and default backend are unchanged.

## Why this witness is distinct

Prior c44595fe proves the native domain order (protection first; native
decision once; apply afterward; group expiry). Prior archived df2004cc
three-arm installed replay proves historical managed staging, legacy
dispatch, veto and native health for its own revision. Neither proves
the current 56/96/120-byte reserved-null offers, nor opt-out of the
**same genuinely non-null 48-byte provider**. It also checks malformed
native responses only in direct unit tests, not after a real installed
managed callback on ordinary Session damage. This leaf adds these cases.

Named is an ordinary installed baseline; the staged 48 opt-in must have
equal final native decisions/health; the same 48 opted out, historical 40
and historical d5 56 with its reserved null cannot decide. The fault arm
receives a successful managed proposal first (verified independently by
one charge per hit), then only the test adapter substitutes NaN damage
and veto=1 on hits 10 and 37. Rust rejects the entire envelope:
- 10 remains 10 and not vetoed, so no wrong reduction or leaked veto;
- on 37 a *prior native veto* survives, original amount stays 37 and
  zero health is removed, although managed attempted a different amount;
- valid managed veto on 99 and native-vetoed incoming kill sentinel
  still work; a normal native hit resumes after owner retirement.
There is no managed fault claim here: the corruption is explicitly
injected at the Rust test adapter after successful managed return. All
real writes remain in Session after decision dispatch. This fixture
disables spawn protection to exercise eligible hits; protection-phase
proof is separate c44595fe, not re-asserted from this test.

## Planned execution (no build or run yet)

After the shared verification lead grants an exclusive slot, build only
the Rust slrusted test harness on this clean leaf, offline:
cargo +1.99.1 test --release -p slrusted --bin slrusted
--features greenfield-game-interop --no-run --locked --offline
--message-format=json
Use a new guarded target; save complete Cargo output and the exact
compiler-artifact/test binary/HEAD/sha256 receipt with
head, test_bin, sha256, cargo_json_sha256 and compiler_artifact. No
managed rebuild is needed for this bounded fixture.

python -B slforge/greenfield/tests/verify_before_damage_optin_586.py
prints the nine arms. Only with --execute, --native-receipt, --cargo-json
and a fresh --output, plus --current-product, --current-product-pins and --current-product-pins-sha does it start one process per case. Scorer rehashes
full input inventories before/after, uses no network socket or client,
and bounds each test with C>=25 GiB/D>=50 GiB/RAM<85% and 120 s.

- Native executable is exact 5750-derived leaf, same nine processes'
  executable identity. Candidate 48-byte managed producer f1d40b75
  comes from archived df2004cc replay (Game 73151628…); older 40-byte
  f93adcc4 comes from the same archive (Game 76acb2ee…).
- Named and full 56-byte reserved-null Greenfield are exact pinned d5
  managed artifacts (not a claim they were built from 5750). All ABI
  manifests and five data pins are independently rechecked; same pinned
  FixturePlugin eee199bf… and nethost 3ca501d1… in every arm.
- Current arms reuse one exact 5750 managed product: ordinary 56, generator-only 96, facility-only 120. The caller supplies its separately approved file-map SHA (relative product filenames to hashes), not pins copied automatically from candidate files. The Rust probe is requested in all three arms, but production-managed +40 is null: no decision subscription, crossing, health mutation or cost.
- Order is native pre-veto priority +10, optional managed priority 0,
  native observer -10, then the domain application. Fixture output pins
  each case's offered extent/slots, actual crossings, injected faults,
  costs, native decisions and post-stop fallback. The archived managed
  contract is still the separate proof for multi-handler typed then
  virtual, exception isolation, immutable request and owner lifetime.
  No new proof for other decisions, no production activation yet.
