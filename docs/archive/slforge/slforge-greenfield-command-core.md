# Greenfield command dispatch core (source-only)

Based on 08cfe5e0 / d616bd6f, not integrated. Managed GameHost owns a single
command dispatcher alongside the existing SDK registrations and owner pump.
Query returns a one-shot ticket and permission from the oldest live claimant by
generation number (the Loader roster is lexical). Complete takes a trusted
native permission verdict, consumes only the matching ticket and calls only
the original current registration/generation. No fallback on denial, stale
registration, unload, reload or ticket replay. Pending stores immutable context
and scalar IDs, no delegate/plugin/ALC reference. Owner-scoped tag restored on
execute. No independent permission checker, queue, wire slot or ingress.

This is a managed unit-of-composition, not installed command support. Real
native integration must bind query and execute in a synchronous scope, complete
false on denial or abandoned invocation, prevent ingress while stopping and
preserve the implemented pending ticket revocation at owner teardown. Do not copy this into the Named
ABI22 route or assume any Greenfield globally scoped player API is live;
PluginCommandContext.TryGetPlayer remains a separate scoped service contract.
The deliberate direct overload uses the existing managed command handler,
which returns only acceptance for a queued command.

Compile existing Host.GameContracts .NET project offline and run selector
--command-dispatch-core with its exact build when scheduled. Test makes explicit
simulated native allow/deny decisions, not actual permission grants. It checks
activation vs lexical order, duplicate/busy/foreign tickets, stale on alias
re-registration and reload, immutable argv, one owner-work cost and cleanup.
No build/run has occurred.

## Minimal logical request/verdict boundary (not a wire declaration)

Use an existing selected managed-owner lease ID plus one request identity;
the process-local per-owner ticket is meaningful only with that owner's token.
Query receives bounded borrowed UTF-8 name/argv, sender kind, nullable connection,
incarnation, and effective native mask. It copies into the existing immutable
context only on a claim. Args/native-owned scratch never escape. Its output is
status, ticket, and a copied permission name or explicitly public value; no
managed delegate, registry entry, player pointer or unknown optional field.
Complete takes that same owner and ticket and one exact native allow/deny
verdict. Native executes Complete(false) on denial or abandoned admission and
never delays a verdict to another game phase. If the owner/registration changed,
fail stale rather than running a different claimant. Completion consumes the
ticket once regardless of verdict; caller-owned bounded response storage is
separate. Distinguish malformed input, missing capability, busy, pending/claimed,
explicit denial, stale ticket/owner, and successful response.

The next owner phase, not this request, drains approved queued work using the
existing Rust with_published_command_api plus existing managed OwnerWork gate.
Re-resolve captured (connection, incarnation) under that same published game
token, match authoritative Session incarnation and live World player, then
mint/reuse the existing handle with authoritative identity. Roster rows
are not a sender resolver. No global Players API or fabricated live handle.
This managed test proves a delayed verdict after owner stop is rejected and
already approved work is retired without execution. It does not claim a live
scoped Rust player lookup. No Services or Events indices, ABI bits, feature
transport, or wire layout are assigned here.