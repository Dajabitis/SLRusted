# Local graceful close deadline

This follow-up is separate from packet parsing and incomplete reassembly accounting. A
graceful close now records one local start and uses the existing disconnect timeout
(default 5 seconds) as its total grace, not an idle interval peers can refresh. The
owner's grace clock is the maximum local instant observed by updates and close calls;
ordinary activity or
a repeated close request cannot move that start. Untimestamped close/reject calls sample
the local monotonic clock and use the same owner watermark.

The original Disconnect notification and 300 ms retry interval remain. A shutdown
acknowledgement still stops resends immediately. Like the previous grace period, the
peer's address and id remain occupied afterward until cleanup; they are retired on the
first owner update at or beyond the original deadline. Before this change cleanup was
based on the last-activity counter and a timeout could require a second owner update.
Explicit peer replacement and the direct forced-disconnect path keep their old rules.

The initial close already releases owned channels and incomplete reassembly; final
removal returns the remaining identity once and raises no second disconnect event.
No overall receive or event budget, closing-input policy, new wire field, config change,
or stock-client guarantee is introduced. If the owner is not ticking, cleanup occurs
when it next updates, not from an independent background timer.

Rollback is a revert of this isolated follow-up (keep the separate reassembly commit).
The focused fixtures use local clock samples and the sans-IO acknowledgement/lifecycle
transition, not incoming packet fixtures or traffic.
