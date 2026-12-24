; Unshipped analyzer release
; https://github.com/dotnet/roslyn-analyzers/blob/main/src/Microsoft.CodeAnalysis.Analyzers/ReleaseTrackingAnalyzers.Help.md

### New Rules

Rule ID | Category | Severity | Notes
--------|----------|----------|-------
SLFDEV0001 | Reliability | Warning | Blocking operation inside a game callback. PROVEN.
SLFDEV0002 | Threading | Warning | Live SDK state access from a worker context. HEURISTIC.
SLFDEV0003 | Lifetime | Warning | Handle-backed SDK value stored in static state. PROVEN.
SLFDEV0004 | Lifetime | Warning | Event subscription registered repeatedly or inside a handler. PROVEN.
SLFDEV0005 | Compatibility | Warning | Unsupported or proposed SDK capability referenced. HEURISTIC.
SLFDEV0006 | Safety | Warning | Risky side-effecting operation inside an event handler. PROVEN.
SLFDEV0007 | Reliability | Warning | Async void callback used as a game handler. PROVEN.
