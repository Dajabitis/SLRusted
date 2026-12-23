# DX managed test CI gates (task-78)

Status: **added statically, not executed.** This closes the DX-only part of
REV-0001 ("DX does not run its NextGen managed project"). Greenfield is no longer
ungated in DX; Bench CI and the DX Linux gate launcher remain outside this change.

## Added steps (`.github/workflows/ci.yml`, `build-test` matrix)

| Step name | Step id | Command | Receipt key |
|-----------|---------|---------|-------------|
| SLForge NextGen managed tests | `slforge_nextgen` | `dotnet run -c Release --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj` | `SLFORGE_NEXTGEN` |
| SLForge Greenfield Host.Game contracts | `slforge_greenfield_game` | `dotnet run -c Release --project slforge/greenfield/tests/Host.GameContracts/Host.GameContracts.csproj` | `SLFORGE_GREENFIELD_GAME` |
| SLForge Greenfield Host.Loader contracts | `slforge_greenfield_loader` | `dotnet run -c Release --project slforge/greenfield/tests/Host.LoaderContracts/Host.LoaderContracts.csproj` | `SLFORGE_GREENFIELD_LOADER` |

The steps run in the `build-test` job before the analyzer tests and reuse the
existing `setup-dotnet` 8.0.x step. The three keys are written to
`target/ci/checks.json` by `Record check results`. All existing steps and keys
are preserved.

## Entry points and prerequisites

- `SLForge.NextGen.Tests` is a zero-NuGet console harness, not a `dotnet test`
  project. It runs with `dotnet run`; the same command is already used by the
  NextGen window's CI (`cb8fe2f0`). The project graph references
  `SLForge.NextGen.{Contracts,Runtime}`, `SLForge.Testing` and the managed
  `SLForge.Host.Game`; no native host build or Rust artifact is required.
- `Host.GameContracts` and `Host.LoaderContracts` are console test executables
  whose no-argument mode runs their default contract suites. Both are
  self-contained managed project graphs with no `PackageReference`, `<Exec>` or
  cargo target. The no-argument invocation is used here; package/selector modes
  (for example `--empty-roster <scope>`) are not part of the gate.
- `dotnet run` performs the restore/build. No prebuilt host, plugin package, game
  data or fixture is needed by these default modes. The later `Build release`
  step is not a prerequisite.
- Host.LoaderContracts also has an offline wrapper
  (`slforge/greenfield/tests/run-loader-contracts.ps1`); CI uses the plain
  `dotnet run` entry point so the receipt reflects the project's default suite.
  The wrapper's network-isolated run remains a separate evidence item.

## Open items

- The workflow has not been executed. The first Ubuntu run will be the first
  Linux execution of all three suites; portability of the Greenfield default
  suites on Linux is currently unproven.
- The steps fail on a non-zero exit, but no new "non-empty suite" count guard
  was added. The NextGen harness reports pass/fail summaries itself; the
  Greenfield executables run fixed suites rather than discovered tests. Full
  selector coverage and stdout count assertions remain follow-ups.
- Bench CI and the DX Linux gate launcher are unchanged; do not describe CI as
  covering "all SLForge components".
