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
rounds, or reloads. Ordinary item serials are not durable IDs; wrapping
onto a remembered refill serial makes enrollment conservatively ineligible.

Medicine activation, HP changes, native cleanse, animation and timing
remain vanilla. Admission, injuries, hints and treatment scheduling are
outside this sample. The original source can veto a use before it starts
(`EventHandlers.cs:133–156`, e.g. active bleeding intensity above 50).
The existing `ItemUseStarted` is after-only; the separate Medkit activation
policy suppresses heal/cleanse only. Neither can implement the source
admission rule. This sample adds no hook or required ABI entry.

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
