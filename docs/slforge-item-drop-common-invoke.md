# ItemDropped: one managed compatibility invocation

This is a separate managed-only increment after verified Pickup dedup
(40faf5aba29ff7dc6212953c1b112a838175b40a). The duplicate notification
invocation has moved to the internal SDK helper; the Named transport and
required bindings remain. Named keeps its cached override/admission bit,
Greenfield keeps its delegate-presence predicate and notification filter,
and the existing tag scopes, error handling and measurements are unchanged.
The helper invokes typed subscriptions then the same admitted virtual slot,
without a new delegate on the hot path. The default Host, generated ABI,
public API and verified Pickup route have not changed.

Acceptance: same ordinary-drop and stock-pickup pinned gameplay fixtures as
the first increment, with rebuilt managed applications and the prior exact
Rust executable and witness DLL. This does not cover SCP-914, normal
server/client, or performance, and does not permit retiring Named.
