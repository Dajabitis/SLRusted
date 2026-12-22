# Distinct installed stale-actor regression (source only)

Use the exact new bin-libtest selector:
    slforge::tests::public_api::voice_observations_named_fixture::installed_voice_pending_rows_do_not_follow_reused_connection --exact --ignored --nocapture --test-threads=1

Use the active v2 witness manifest and the same pinned local PB1, managed products,
and nethost/environment as the base voice-observation cases. Run two private cases:
active (Named, voice flag off) and green (Greenfield, voice flag on). Recompile the
native bin-libtest from this exact test-only daughter; a05 native has no such selector.
When reusing proven a05 managed outputs, bind the empty managed-source delta and
current witness SDK digest explicitly. No original-client, auth, RA, audio decoding,
or network/socket test. No production code is changed.

The local, ready second player is an independent observer of the sender's accepted
frame before any event drain: require exactly one stock Mirror relay with matching
speaker, Proximity and opaque payload in its local queue. A returned true from on_voice
alone is insufficient. Verify the old regular mute state and SyncMute bytes; no Rust
bus or typed row may have delivered yet. Disconnect through Session, Players, Mirror
and the Runtime ledger with no helper tick. Reuse the same connection number; the
registration's net ID and post-role incarnation must change (player ID may be reused).
Assert flags are clear and drain before any new voice/mute input. Require no old facts,
no reassignment to the new actor and no typed calls or costs. Within 20 ms of the
old actor's accepted frame, confirm a new native relay, mute state and the exact
#60 → #70 → #61 FIFO with only the replacement actor and matching managed ledger/costs.
That timing makes a retained old last-accepted timestamp observable. Keep raw
stdout/C# trace, exact 1 passed test, exact pending/terminal markers and guard exit.

This is not the valid copied pointer from a retired managed owner test; keep both
receipts distinct. Test sources are not a build or runtime result.
