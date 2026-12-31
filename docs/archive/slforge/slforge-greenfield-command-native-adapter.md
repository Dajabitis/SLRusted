# Rust sticky command continuation (private source only)

No startup call site, provider binding, ABI, service/event slot, or production
Greenfield route is installed. The unchanged legacy PluginCommandAttempt
payload and Named handler remain source/ABI-compatible. Owner opt-in would
add one scoped sticky query endpoint at existing bus priority; legacy routes
without a sticky claimant retain original first scans.

Native admin's real command miss queries the ordinary bus, then uses its single
existing effective permission evaluator (built-ins and dynamic custom bits).
When an opted-in owner claims, a native stack lease holds only that one
continuation. Refusal/invalid policy/retirement fail without another scan; native
denial drops the lease and completes false. Empty named policy cannot become a
public claim. Approval consumes the original endpoint nonce once. New requests
after retirement may use normal legacy selection, not old verdict fallback.

Rust app adapter is intentionally unbound and reuses OwnerCallbacks and weak
owner lifetime across query/completion. It does not publish live context or
run OwnerWork: approved queued commands can only run later under the existing
published command lease. Sender identity resolver, capability discovery and
bounded wire lifetime still need the agreed generated protocol; no global or
duplicate broker. Tests are intentionally separated: real native command
entry + injected scoped probe for actual grants/custom bits/no fallback, and
existing owner guard for denied/wrong-thread/retired. Neither is installed
Greenfield delivery. No test or compilation has run.

Later select offline:
- sl-game --test loadout_commands sticky_commands::sticky_commands_use_native_permissions_and_never_fall_through_after_claim -- --exact --ignored --nocapture (pin SLRUSTED_TEST_DATA)
- slrusted --bin slrusted --features greenfield-game-interop greenfield_command_endpoint_refuses_wrong_thread_and_retired_owner (use --list for exact qualified selector).
