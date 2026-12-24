# SLFDEV rule reference

Each rule has a stable id, severity, category, one PROVEN/HEURISTIC classification and a
documented set of limits. The machine-readable catalog is
[`SlfDevRules.cs`](../../SLForge.Analyzers/SlfDevRules.cs); the cross-rule summary is
[`RULE-CATALOG.md`](../../RULE-CATALOG.md).

| Id | Rule | Classification | Page |
|----|------|----------------|------|
| `SLFDEV0001` | Blocking operation inside a game callback | PROVEN | [SLFDEV0001.md](SLFDEV0001.md) |
| `SLFDEV0002` | Live SDK state access from a worker context | HEURISTIC | [SLFDEV0002.md](SLFDEV0002.md) |
| `SLFDEV0003` | Handle-backed SDK value stored in static state | PROVEN | [SLFDEV0003.md](SLFDEV0003.md) |
| `SLFDEV0004` | Event subscription registered repeatedly or inside a handler | PROVEN | [SLFDEV0004.md](SLFDEV0004.md) |
| `SLFDEV0005` | Unsupported or proposed SDK capability referenced | HEURISTIC | [SLFDEV0005.md](SLFDEV0005.md) |
| `SLFDEV0006` | Risky side-effecting operation inside an event handler | PROVEN | [SLFDEV0006.md](SLFDEV0006.md) |
| `SLFDEV0007` | Async void callback used as a game handler | PROVEN | [SLFDEV0007.md](SLFDEV0007.md) |

Help-link base: The public links use
`https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/<ID>.md`.
