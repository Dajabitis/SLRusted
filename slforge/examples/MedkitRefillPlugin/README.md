# Stock Medkit refill

This opt-in sample ports the inventory part of AnacondaFullRP's two-use
Medkit rule (source `85bede89`, medical `EventHandlers.cs:219–262` and
`Config.cs:21`). A living player with exactly one Medkit appearance and
that item selected can run `medkit-refill`. The command only queues
enrollment; it does not grant anything. One item can be enrolled at a
time per plugin instance.

Early cancellation leaves the same item and its allowance alone. A
native consumption and a matching, copied stock completion claim that
allowance once. The owner callback checks the same player life, empty
hands, no other Medkit, and disappearance of the original serial before
giving the remaining use as one stock item. It selects the replacement
when hands are still empty; in this one-item case it is also the first
Medkit, as in the source. It never removes an item or retries a rejected
grant. Using the replacement expires the allowance. Issued refill
serials cannot be enrolled again in the same round and plugin generation.
Drop, non-use removal, a new player life, round restart, or unload retires
the enrollment. The example does not persist doses across transfers,
rounds, or reloads. Selecting the first of several held Medkits is outside
this sample; enrollment instead requires one unambiguous appearance.

The fixture uses a fresh inventory serial counter (starts at 0) and a
few grants, so the allocator advances without wrap and B differs from A.
Serial-space exhaustion and wrap are not tested. If a pathological wrap
does return A's serial, the native grant may already have taken place:
the sample does not enroll or select that result. A wrapped serial already
remembered as a refill is ineligible for enrollment. The example does
not attempt to undo or retry a grant or selection after an ambiguous
native failure; it cannot promise rollback of a partial native write.

Medicine activation, HP changes, native cleanse, animation and timing
remain vanilla. Admission, injuries, hints and treatment scheduling are
outside this sample. The original source can veto a use before it starts
(`EventHandlers.cs:133–156`, e.g. active bleeding intensity above 50).
The existing `ItemUseStarted` is after-only; the separate Medkit activation
policy suppresses heal/cleanse only. Neither can implement the source
admission rule, including denial of exhausted items. The replacement B
finishes normally without a third item. This sample adds no hook or
required ABI entry.

Run the exact embedded CoreCLR/Session fixture on Windows with the
existing shared `CARGO_TARGET_DIR`:

```powershell
.\slforge\tests\run-medkit-refill.ps1 -Nethost <local-net8-nethost.dll> -Data <extracted-data-directory>
```

The runner restores .NET only from an empty local source and runs one
offline locked Rust test. The test drives real cancellation and
completion, checks consumed serials and native HP deltas, and checks
that a refill happens only once. It also covers an untracked ordinary
item, a custom Medkit appearance, reassignment to a new life, and a
queued completion retired by unload. It needs no game client, socket,
stock server process, or external restore.

## Verified fixture receipt

- Source: `a05706d239506f13a273086f209ca8b64b0eb49b`. Subsequent changes to
  this section do not change executable source.
- One actual test passed: `csharp_medkit_refill_reissues_one_stock_serial`
  (0 failed, 0 ignored, 66 filtered; `SLFORGE_MEDKIT_REFILL=ok`, 1.17 s).
- Native abort kept A and its allowance; completion removed A once and
  granted one different selected B. Replayed A did not grant again.
  B completed normally without C. HP moved from 20 to 85 exactly once on
  each completed use. The untracked, custom-appearance, retired life and
  unloaded generation cases granted nothing.
- Windows, with .NET 8.0.25 nethost: both net8.0 Release builds succeeded
  with no warnings or errors using local-only restore. Cargo freshly compiled the game,
  managed host bridge, modules and test binary from the dedicated checkout.
  The original five input JSON files were read in place; their SHA-256
  values matched the corresponding Unified files. No live server, client,
  socket, external restore, previous pulse test or full-suite rerun.
- Fixture staging was
  `D:\SLRusted-build-cache\target\medkit-refill-fixture\fc222ab6-2b25-4cf4-80a7-6e1dd284de8f`.
  Captured terminal output: `refill-gate-output.txt` in that directory,
  SHA-256 `288C4C5D0BBA518A63DC3772665734CCA3DF95900093236173BCD680E21D268E`.

| Artifact | SHA-256 at validation |
| --- | --- |
| `MedkitRefillPlugin.dll` | `560C8DCBCB9C6332F8554B387668FE61B9DF9AABC6F70A12DFEC1A5940145C5D` |
| `SLForge.InProcess.dll` | `23ADF38B5D49DE3FC7A55E790FF86ADE938073C6EDB62A046ED9E54213C7DED7` |
| `SLForge.SDK.dll` | `C9579902709DAA2C58C9E24DD7A2CE092077C04E6B3A4D9901F0ACB1DD225A0D` |
| `slrusted-813b90db4eeaca50.exe` (shared-target Debug test binary, not a Release build) | `9E42FC10C4FD8413D730A6A825BF1FB416181C88FADF5AEA86A3A32F6E7F0B5C` |
