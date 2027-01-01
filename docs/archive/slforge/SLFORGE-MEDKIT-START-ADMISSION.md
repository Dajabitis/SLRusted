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

## Verified local receipt

Source `0bcbc55a9053e7a67367222b64e17eb29fcbf6fa` on Windows. The two
commands above each ran exactly one test: policy **1 passed**, 14
filtered; Session **1 passed**, 21 filtered, 1.00 s. Neither failed nor
ignored a selected test. The Session printed
`SLFORGE_MEDKIT_START_ADMISSION=ok`.

- At intensity 51 the held serial remained after the native use interval.
  It did not receive the normal start lock, start status to either of
  two ready test recipients, native use lifecycle callbacks, inventory
  removal or treatment.
- The same serial and incarnation at 50 entered normal use, with the
  start lock and exactly one packed start status per recipient. An
  immediate duplicate did not invoke the decision or send another
  status. The item consumed once, with +65 HP and native Burned cleanse.
  Bleeding was cleared after admitting the use to avoid independent
  bleed tick damage in the HP measurement.
- A custom Medkit appearance and Adrenaline bypassed the decision.
  Reassigning the same role changed the input incarnation; old per-life
  data did not veto the new life. The new lease received one call after
  reload and its handler error continued to native use; the old lease
  was retired. The unit checked an absent slot, exact ownership, wrong
  thread, nonblocking busy, stale lease and error/unwind fallbacks.

Rust compiled the changed crates from the dedicated checkout. The five
extracted inputs were read in place and matched the corresponding
Unified SHA-256 values. Full terminal receipt, including source hashes:
`D:\SLRusted-build-cache\medkit-start-admission-0bcbc55a-gate.txt`,
SHA-256 `E7DFD6C65D8DA2DBE40AF800AC04CCF27232A8F495EE1EE1998C1A05BAB9DFE1`.

| Debug test binary (shared target) | SHA-256 at validation |
| --- | --- |
| `sl_plugin_api-56d0bb0feb551cc1.exe` | `B52A59DA4845E6E09C60FCCF4A216DF54774E4D71C1040A49636E62E99959B45` |
| `custom_items-11b9e40b918838c5.exe` | `A07DBD49B276203406B46223513F0759466F396753DA404AAE8FB2D098DC4998` |

No managed checks, live client/server, sockets, prior Medkit tests, or
full suite were run. The frozen release and ABI22 were not changed.
