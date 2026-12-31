# Reliable ordered receive reorder credits

The existing fixed sequence window remains the authority for ordering. This follow-up
accounts for the owned Vec capacities and occupied slots retained outside the next
expected sequence, separately from outgoing reliable data and fragment reassembly.
It does not charge fixed channel metadata, the initial receive copy, transient mutable
buffers, or completed data handed to reassembly or a downstream event queue.

The peer allowance is the configured ordered channel count times the existing window
size, with room for one receive-buffer-sized allocation per slot (twice MAX_PACKET_SIZE,
as in UdpHost). The host allowance is 64 such peer windows, above the 60-slot reference
used in transport limits guidance. Large configured deployments can hit the aggregate
cap; that and original-client burst/loss compatibility have not been measured.

A new out-of-order item commits storage credit before its ACK or window advancement.
If no credit is available, both windows are unchanged and the item remains eligible for
the sender's existing retry. Duplicates already owned can still be acknowledged without
paying twice, and a slot holding a different sequence cannot be overwritten. The next
expected sequence does not need reorder credit and can drain consecutive held items.
Draining releases the stored credit; peer shutdown/removal releases the rest once.

No wire format, public settings, owner scheduling or close deadline is changed. The
offline checks use ordinary abstract items and reservations, not packets; they do not
establish actual on-wire retransmission or end-to-end gameplay order. Roll back by
reverting this isolated change, leaving the previous receive budgets and close deadline.
