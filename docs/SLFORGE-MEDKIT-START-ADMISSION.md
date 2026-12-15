# Optional stock Medkit start admission

`Medicine.MedkitStartAdmission` schema 1 is a Rust-only linked-plugin
decision. The default is native behavior. An explicitly registered
plugin can decline an otherwise valid start of an ordinary Medkit.
Activation policy, medicine payloads and native rules remain unchanged.

`Registration::medkit_start_admission` gets one copied input: connection,
current player incarnation, held serial and native Bleeding intensity
(0 when disabled). The plugin returns `UseVanilla` or `DenyStart`.
The engine does not prescribe an intensity threshold or track RP injuries
or doses. The adjacent AnacondaFullRP source at `85bede89`,
`MedicalSystemModul/Handlers/EventHandlers.cs:111–156`, checks for
intensity above 50, depleted uses or existing healing before starting.
The fixture uses only its strong-bleed branch. No source treatment,
instructions, hints, dose policy or full plugin adaptation is added here.

The decision runs after existing checks identify a valid Medkit start,
before the use/timer is inserted. Deny handles the request without
starting the use, locking the item, publishing a positive start status or
notifying downstream use handlers. A denied item can be used later if
the plugin permits it. Cancellation, repeated start while active,
unmatched held serial, other medicine and Medkit-looking custom items
are not dispatched to this policy.

The decision borrows no live game object and is synchronous on the
existing owner thread. One live generation holds the lease; a conflicting
registration is rejected. Unload and failed-load cleanup retire only that
lease. No plugin, stale generation, wrong thread, invalid input, busy
registry, handler error or unwind all preserve native behavior. Only
the Rust SDK changes; the managed host, ABI22 table and existing
activation hook do not change.

## Targeted local checks

Use the existing shared `CARGO_TARGET_DIR` and trusted extracted data:
```powershell
$env:SLRUSTED_TEST_DATA = '<verified-extracted-data>'
$env:SLRUSTED_STRICT_FIXTURES = '1'
cargo test --offline --locked --jobs 2 -p sl-plugin-api --lib -- medkit_start_admission::tests::stock_medkit_start_uses_one_exact_lease_and_falls_back_to_native --exact
cargo test --offline --locked --jobs 2 -p sl-game --test custom_items -- --ignored --exact medkit_start_admission::same_stock_medkit_can_retry_after_pre_start_deny --test-threads 1 --nocapture
```

The Session fixture checks the same stock serial at game intensity 51
and 50, both local recipients' start status, native lock and consumption,
unchanged healing, custom/non-Medkit bypass, the current life and an
error after reload. It only inspects in-memory Mirror output; it does not
test a real client's local animation or any network connection. No
managed adapter, client or server process is needed.
