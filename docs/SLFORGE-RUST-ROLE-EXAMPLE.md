# Rust SLForge: role assignment in an owner callback

The existing test-only [AdminCommands](../crates/sl-game/tests/slforge_sdk/plugins.rs)
plugin registers `rp-training-role`. This is a migration example for a
statically linked plugin, not a built-in Alpha 5 command or a new C# API.
It affects only the authenticated RA sender and demonstrates the
existing `ForceclassWithoutRestrictions` permission gate; don't grant
that permission just to run an example. The local fixture supplies it.

`defer_for_sender` posts work to the owner thread and only supplies a
live `Player` if the original sender's incarnation is still current.
A role transition also starts a new incarnation. Reacquire the player
on the owner thread if more work is needed after a committed role
change. The queued reply is not proof of success: stale queued work
is ignored and native role policy can reject or replace a request.

The example assigns Class-D inventory and uses a spawn point but does
not request the intro screen. `NONE` asks for no spawn behaviors and
`ALL` is the vanilla 0xff byte (including intro). This uses the same
native Session assignment as the managed SDK, without an ABI change.

From the repo root, set the shared Cargo target and compile the existing harness:

```powershell
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
cargo test --offline --locked --jobs 2 -p sl-game --test custom_items --no-run
```

With a verified extracted PB1 fixture, set `SLRUSTED_TEST_DATA` to its
root and `SLRUSTED_STRICT_FIXTURES=1`, then run:

```powershell
cargo test --offline --locked --jobs 2 -p sl-game --test custom_items -- public_api::rust_training_role_example_checks_permission_and_original_life --exact
```

This checks the RA dispatcher and native Session in-process, without
opening a server or using the stock client.
