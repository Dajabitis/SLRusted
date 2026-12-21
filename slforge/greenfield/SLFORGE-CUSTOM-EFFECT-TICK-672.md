# Source-only experimental #77 CustomEffectTicked (672)

Issue marker: **functional candidate; performance parity OPEN; default OFF**.
This work does not promote a route or change the default backend.
The frozen prior 664 commit is `b2e5af799c88825fc36f5ac6ff6222a475c3f3bc`
with tree `1aa85255987bfd11ae060d230e30c8c08e64723f`.

Only +664 is added, under `SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK=1`.
The negotiated end is 672. The Cdecl slot borrows the existing 48-byte
`CustomEffectPostV1` and bounded UTF-8 bytes synchronously for the same
installed generation. No new context token, service pointer, status values,
interest publisher/bit or owner polling request is introduced. Previous 664
is pinned by seven rendered file digests. Flag-off does not register any #77
route, a requested slot absent at startup is a clear error, and a positively
sealed empty runtime doesn't register a #77 handler. A retired owner rejects
valid input without reviving or transferring generation rights.

The actual Session producer, coalescing, health accounting and effect expiry
order are unchanged. During the first synchronous PlayerHealed callback an
existing SDK2 witness can add or dispose its #77 token; the later actual tick
evaluates the current live roster and current subscription states. No
pre-Heal snapshot or cached zero suppresses this delivery. SDK objects contain
only copied identity/type/scalars; neither a native pointer nor a live effect
is held across the public callback.

## Known cost in live idle

A live, nonempty installed roster with no #77 subscriber **still** has the
existing native EventBus registration and its owned String snapshot, and for
each valid due fact in the Greenfield opt-in mode can enter CLR once to
deliver that event attempt. There is no separate interest query, and no new
per-frame poll. The managed idle path checks the admitted envelope and strict
UTF-8 without creating a decoded string, materializing a public event,
invoking user code, or recording a handler cost. This is intentionally a
functional-first tradeoff, not evidence of no crossings or of parity with
Named's managed-interest short circuit. No timing, allocator, external
client or functional run is claimed. A later stronger optimization needs
generation-scoped proof of complete publication/fail-open after reentrant
callbacks and an independent true idle instrumentation arm.
