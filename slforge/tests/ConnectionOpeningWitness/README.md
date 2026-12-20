# ConnectionOpening exact offline witness

Build against the exact candidate SDK using /p:ConnectionOpeningSdkAssembly.
Stage the manifest and DLL in a fresh private scope. Set the exact usual Host,
nethost and fixture paths plus an absolute fresh SLFORGE_CONNECTION_OPENING_LOG.
Each run executes only the ignored installed_connection_opening_decides_before_registration
selector in a new process. Clear all private flags first.

Arms: named (both flags off), green (+ConnectionOpening), green-pocket (both flags),
idle (flag on, idle manifest), off (both off, current Greenfield), old-off (older
Greenfield), old-requested (older Greenfield with the opening flag), fault (current
with opening flag). Runtime checks native presence/queues, duplicate/capacity/0
preconditions, on-wire refusal and allowed retry, typed/virtual ordering and
both throw rollbacks, exact costs, teardown and actual post-stop allow.
Check old-requested exact startup diagnostic (not just outer failure); check fault
two invalid managed response diagnostics: malformed proposal on a would-allow
and already-vetoed attempt. No network socket, authentication, or publication.
Header-only/233..263 and mixed Pocket prefix checks are separate cold source tests.
