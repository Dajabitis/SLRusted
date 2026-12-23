# Reserve Verification — SLForge CLI, Templates, and Package Safety

- **Task:** RESERVE-01 / `task-25` (independent reserve verification)
- **Agent:** `event-runtime`
- **Worktree:** `D:\SLRusted-Coordination\SLForge-DX` (`feature/slforge-dx`)
- **Scope:** Read-only on implementation. This file is the only worktree file written by this task.
- **Date:** 2026-12-23 (local, Windows)
- **Verdict:** **PASS** for all assigned Python CLI checks, plus the new hardlink check and current CLI unit suite. No FAIL findings.
- **Label:** **RUNTIME VERIFIED** for the Python CLI/template/packaging invocations recorded below. This does **not** extend to .NET build, template compilation, host install, or plugin execution. Those were not run.

## Pinned artifacts and environment

- CLI: `tools/slforge-cli/slforge.py`, SHA-256 `de5628fd870459fe30576ea4a7d36fecae0993636642992dce3f3be74c472b39`, 65,671 bytes.
- Python: `3.13.13` (Windows, 64-bit).
- All CLI calls: `python -B tools/slforge-cli/slforge.py ...` from the worktree root, with `PYTHONDONTWRITEBYTECODE=1`.
- Independent harness: a Python 3 stdlib-only script at `C:\Windows\Temp\slforge-dx-r1-verify\verify.py`; all generated files, archives, and logs are outside the worktree under `C:\Windows\Temp\slforge-dx-r1-verify\run3\`.
- The CLI was still being edited during the first attempts. The final evidence was collected after the file was stable for 30 seconds, with the same SHA-256 before and after the run.
- No `__pycache__` directory was present under `tools/slforge-cli` after the run.

## Exact commands

Common prefix used throughout:

```powershell
Set-Location 'D:\SLRusted-Coordination\SLForge-DX'
$env:PYTHONDONTWRITEBYTECODE = '1'
$sdk = 'D:\SLRusted-Coordination\SLForge-DX\slforge\SLForge.SDK\SLForge.SDK.csproj'
$run = 'C:\Windows\Temp\slforge-dx-r1-verify\run3'
```

Catalog and template generation (run twice for every ID in the table below; the second run uses `gen\b\<id>`):

```powershell
python -B tools/slforge-cli/slforge.py info --json

# ready template:
python -B tools/slforge-cli/slforge.py new "reserve.$id" --template $id --sdk $sdk --out "$run\gen\a\$id" --json
python -B tools/slforge-cli/slforge.py new "reserve.$id" --template $id --sdk $sdk --out "$run\gen\b\$id" --json

# custom-roles only: add --allow-proposed
python -B tools/slforge-cli/slforge.py new reserve.customroles --template custom-roles --sdk $sdk --out "$run\gen\a\custom-roles" --allow-proposed --json
python -B tools/slforge-cli/slforge.py new reserve.customroles --template custom-roles --sdk $sdk --out "$run\gen\b\custom-roles" --allow-proposed --json

# default refusal (no output directory may be created):
python -B tools/slforge-cli/slforge.py new reserve.customroles --template custom-roles --sdk $sdk --out "$run\gen\refused-custom-roles" --json

# manifest check of each generated directory:
python -B tools/slforge-cli/slforge.py validate "$run\gen\a\$id" --manifest-only --json
```

Pack and archive validation (valid flat plugin directory; `hello-world` plus a dummy non-PE entry DLL):

```powershell
python -B tools/slforge-cli/slforge.py validate "$run\pack-input" --json
python -B tools/slforge-cli/slforge.py pack "$run\pack-input" --out "$run\pack-a.sfpkg" --json
python -B tools/slforge-cli/slforge.py pack "$run\pack-input" --out "$run\pack-b.sfpkg" --json
python -B tools/slforge-cli/slforge.py validate "$run\pack-a.sfpkg" --json
```

Hardlink attempt (fresh copy of the valid payload; created with `os.link`):

```powershell
python -B tools/slforge-cli/slforge.py validate "$run\hardlink-input" --json
python -B tools/slforge-cli/slforge.py pack "$run\hardlink-input" --out "$run\hardlink-direct.sfpkg" --json
```

Hostile archives were crafted by the external harness and validated with:

```powershell
python -B tools/slforge-cli/slforge.py validate "$run\hostile-<case>.sfpkg" --json
# One exact harness invocation covering all cases and checks:
python -B C:\Windows\Temp\slforge-dx-r1-verify\verify.py C:\Windows\Temp\slforge-dx-r1-verify\run3
```

Current CLI unit suite (run read-only, output under the temp run directory):

```powershell
python -B -m unittest discover -s tools/slforge-cli/tests -v
```

## 1. Template generation and gating

`info --json` reported the expected **9 templates**: 8 `ready` and 1 `proposed` (`custom-roles`).

| Template | Status | Two runs | Files/run | Byte-identical | Generated manifest valid |
|---|---|---:|---:|---|---|
| configuration | ready | rc 0 both | 4 | PASS | PASS |
| custom-commands | ready | rc 0 both | 4 | PASS | PASS |
| custom-items | ready | rc 0 both | 4 | PASS | PASS |
| custom-roles | proposed | rc 0 both (with `--allow-proposed`) | 4 | PASS | PASS |
| damage-modifier | ready | rc 0 both | 4 | PASS | PASS |
| hello-world | ready | rc 0 both | 4 | PASS | PASS |
| player-events | ready | rc 0 both | 4 | PASS | PASS |
| plugin-services | ready | rc 0 both | 4 | PASS | PASS |
| scheduler | ready | rc 0 both | 4 | PASS | PASS |

- **Determinism:** 9/9 templates produced identical relative file sets and identical bytes across two runs (36 generated files per run; 0 file-set or byte differences).
- **Unresolved placeholders:** 0 matches for `\{\{[A-Za-z0-9_]+\}\}` in the 36 generated files from run A. Run B was byte-identical to run A.
- **Manifest checks:** 9/9 generated `plugin.json` directories passed `validate --manifest-only` (rc 0, no errors). This is manifest-only of already-valid manifests; a full payload validate of a generated directory without its compiled entry DLL was not expected to pass and was not attempted.
- **Proposed gate (default):** without `--allow-proposed`, `custom-roles` returned **rc 1**, created no output directory, and the error message was:
  `Template 'custom-roles' is PROPOSED and gated. Re-run with --allow-proposed to generate it; proposed templates may reference extension points that do not exist yet.`
  The outer error code was `COMMAND_FAILED`.
- **Proposed gate (explicit flag):** with `--allow-proposed`, both runs returned rc 0 and generated 4 files each; the generated content contained the `PROPOSED` marker.

## 2. Pack determinism and validation

- Input: 5 files: `Plugin.cs`, `Plugin.csproj`, `README.md`, `ReserveHelloworldPlugin.dll`, `plugin.json`.
- Directory validation: **rc 0**, `ok: true`.
- `pack` run A and run B: both **rc 0**, `ok: true`, **5 archive entries**.
- `pack-a.sfpkg` and `pack-b.sfpkg` were **byte-identical**. Actual SHA-256 for both:
  `9a0d59a4782a60d0cd87c5ab4aae9efe55ab4336ecbbb5ae0ca4bc35fcad6a93`.
  The CLI's reported archive SHA-256 also matched that value on both runs.
- `validate pack-a.sfpkg`: **rc 0**, `ok: true`, `valid: true`, no errors.
- Archive entries were a flat set, in deterministic order: `Plugin.cs`, `Plugin.csproj`, `README.md`, `ReserveHelloworldPlugin.dll`, `plugin.json`.

## 3. Hostile `.sfpkg` archives

All eight hand-crafted archives were rejected with **rc 1** and `ok: false`. Each expected error code was present. The archives always also contained a valid `plugin.json` and the valid entry assembly name, so rejection was driven by the hostile condition, not by a missing manifest or entry.

| Case | Crafted condition | rc | Error codes reported |
|---|---|---:|---|
| Path traversal | entry `../escape.dll` | 1 | `ENTRY_PATH_TRAVERSAL`, `ENTRY_NESTED_PATH` |
| Absolute path | entry `/absolute.dll` | 1 | `ENTRY_ABSOLUTE_PATH`, `ENTRY_NESTED_PATH` |
| Drive/stream path | entry `C:/drive.dll` | 1 | `ENTRY_ABSOLUTE_PATH`, `ENTRY_NESTED_PATH`, `ENTRY_DRIVE_OR_STREAM` |
| Nested path | entry `nested/inside.dll` | 1 | `ENTRY_NESTED_PATH` |
| Duplicate name | entry `duplicate.dll` twice | 1 | `ARCHIVE_DUPLICATE` |
| Case-insensitive collision | `collision.dll` and `Collision.dll` | 1 | `ARCHIVE_CASE_COLLISION` |
| Symlink entry | `link.dll` with ZIP external mode `S_IFLNK` | 1 | `ARCHIVE_SYMLINK_ENTRY` |
| Directory entry | `nested/` with ZIP external mode `S_IFDIR` | 1 | `ARCHIVE_DIRECTORY_ENTRY` |

**Hardlinks (new CLI rule):** a fresh copy of the valid payload was given a second hardlink, `HardlinkedCopy.dll`, to the entry DLL. The filesystem link count was observed as 2. Results:

- `validate` on the hardlinked directory: **rc 1**, `ok: false`, with two `ENTRY_HARDLINK` errors (one for each linked file).
- `pack` on that directory: **rc 1**, no archive created. The error envelope was `COMMAND_FAILED` with message `Refusing to pack ...: the plugin directory does not pass validation.` and `details.errors` containing both `ENTRY_HARDLINK` errors.

**Important interpretation:** the symlink and directory cases are ZIP-metadata-based. No OS symlink was created, so Windows symlink privileges were not exercised. The hardlink attempt was a real filesystem hardlink. The CLI never extracted any hostile archive to disk; validation read archive metadata and `plugin.json` only.

## 4. No plugin assembly loading/execution by the tool

**Behavioral evidence — non-PE payload accepted.** The entry assembly file used for pack/validate was a plain text placeholder named `ReserveHelloworldPlugin.dll`, beginning with `NOT A PE FILE...` and not `MZ`. The tool accepted it through:

- `validate` of the flat plugin directory: rc 0;
- `pack`: rc 0;
- `validate` of the resulting `.sfpkg`: rc 0.

A tool that required or loaded a valid managed PE assembly would not succeed with this payload. This is strong behavioral evidence that `pack` and `validate` do not load the entry assembly as a .NET assembly.

**Static scan of the CLI source.** A stdlib `ast` scan plus source inspection found:

- All imports are Python standard library; no `ctypes`, `clr`, `pythonnet`, `dnfile`, or `pefile` import.
- No `Assembly.Load`, `LoadFrom`, `LoadFile`, `LoadLibrary`, or `clr.AddReference` usage. (The source contains none of these tokens.)
- Only one process-execution call: `subprocess.run` at `slforge.py:1180` inside `cmd_build`. `pack` and `validate` do not invoke it.
- No `zipfile` extraction call (`extractall` / `.extract`) is used; validation does not unpack the archive.
- `dotnet` is referenced only for the `build` command; `build` was not run and no .NET tooling was invoked.

These results cover this pinned CLI source. They are not a formal proof against deliberately obfuscated code.

## 5. Current CLI test suite

Command: `python -B -m unittest discover -s tools/slforge-cli/tests -v`.

Observed: **58 tests, 2 skipped, 0 failures, 0 errors, rc 0** (`Ran 58 tests in 7.665s`; `OK (skipped=2)`). Two skipped tests are the Windows symlink cases. No test files or implementation files were modified by this task.

## Limitations and things not verified

- No `dotnet build`, `dotnet test`, C# template compilation, plugin execution, or game/host integration was performed. Template C# compilation remains unverified.
- `build` and `doctor` were not exercised in this reserve pass (only the commands listed above plus the CLI's own unittest suite). `doctor` behavior and prerequisite failure paths remain outside this evidence.
- Pack determinism was exercised on the one valid flat plugin (`hello-world`); all nine generated manifests were validated but not each template directory was packed.
- Hostile ZIP coverage is limited to the eight cases above plus the filesystem hardlink case. Other non-regular filesystem object types (FIFO/socket/device) were not created. Windows symlink privilege behavior was not tested; the symlink was encoded in ZIP metadata.
- The static loading scan inspects only the Python CLI; it does not audit the .NET host or prove that no other component could load an assembly.
- These checks are labeled **RUNTIME VERIFIED only for the Python CLI invocations documented here**. They do not establish .NET build/runtime acceptance of the DX package.
