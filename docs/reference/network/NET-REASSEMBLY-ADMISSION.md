# Inbound reliable fragment accounting

Candidate hardening. The budget covers only stored, incomplete reassembly groups in a
LiteNetLib host. It is separate from the outbound reliable queue budget.

Each retained part is charged its stored datagram length and a 64-byte bookkeeping credit,
plus one part. This is an estimated accounting credit, not an allocator measurement.
The allowance of one fully legal group is derived from the existing per-message byte cap and
maximum part count, including headers and bookkeeping. The peer and host ceilings are two and
eight such allowances respectively. Neither the per-message cap nor the permitted wire
fragment count changes. Concurrent legitimate burst and packet-loss compatibility has not
been measured; no exact heap or per-tick CPU bound is implied.

Charge is reserved at peer and host before retaining a received part, and is returned on
completed reassembly, existing individual oversize rejection, expiry, shutdown, or removal.
Refused new aggregate admissions explicitly close the affected peer through the existing
reliable-queue-overflow path. That path retires the channel before the send tick; the session
does not continue with a silently missing part. A part already held by the channel's
reordering window might already have been acknowledged. Existing per-group size/count and TTL
drop policies are unchanged; those older policies need their own reliability review.

This does not budget the UDP receive buffer, datagrams still in channel reorder windows,
completed messages waiting in event queues, or Mirror control/owner work. The temporary
output of a completed reassembly is not covered; the accounting credit is returned when the
group leaves the incomplete store, while its part buffers are freed as they are copied. Close-handshake timing and its inactivity deadline are not changed. Closing peers do
not reopen reassembly groups.

Rollback is a revert of this isolated commit; there are no config, wire-format, public ABI
or stored-state migrations. The focused offline tests use abstract reservation amounts and
the sans-IO lifecycle, not packet fixtures or traffic.
