# Scoped typed SDK prototype

Existing registration: Events.ItemUseCompleted(OnCompleted, priority: 5).
Experimental grouped registration: when Events implements IItemUseEventSource,
use grouped.ItemUse.Completed(OnCompleted, priority: 5).

Both spellings use the same generation-owned channel in the built-in provider.
An adapter-free plugin may choose to require the optional facet. This prototype
does not establish binary or externally implemented provider compatibility.

Only item-use start, activation, completion and cancellation are grouped. Host
group interest still ORs the same four typed leaf channels. Virtual selection
and Rust ABI are not edited. PlayerHealed shares the interest notifier but stays
independent. Clear retires the four phases in original order at the same point
in generation cleanup. Staged decisions and owner-thread deferral are unchanged.

The prototype trades line count for explicit ownership and a smaller surface
for a plugin that uses one event family. Do not select it for production without
separate compatibility and runtime acceptance.
