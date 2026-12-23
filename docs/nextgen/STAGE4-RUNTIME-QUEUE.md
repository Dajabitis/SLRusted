# Stage 4 runtime gate queue (S4-01..S4-04 and Q-05)

Status: **STATIC PREPARATION ONLY — NO RUNTIME GATE HAS BEEN RUN, NOTHING IS
ACCEPTED.** The status of every gate is `NOT RUN`. This document is an execution
queue for the Lead after the heavy-compute lock is released; it is not evidence
that any command in it has succeeded.

The queue was prepared against `feature/slforge-nextgen` at `3fe0850f` on
2026-12-23, then updated for `cb8fe2f0` (the new CI NextGen test step) and DX
`fb769693` (the Windows Q-DX-07 script now requires only PowerShell 5.1). The
repository contains later coordination documents from other agents; record the
actual HEAD and working-tree state immediately before each gate instead of
assuming this baseline is still HEAD.

Static re-validation at HEAD `f0cd8f52` (2026-12-23): the project and script
paths, launcher flags, output-directory refusals, expected markers and static
`[Test]` counts below were checked against the current tree. The S4-04 witness
script was unchanged at `fb769693` (DX HEAD `bfb43b89`). This remains a static
review, not runtime evidence.

## 1. Release and environment preconditions

Nothing in this file authorises a heavy command. Before running anything:

1. Re-read `D:\SLRusted-Coordination\Night-Coordination\Locks\SLOT-STATUS.md`.
   At preparation time it recorded `State: HOLD` for the Team SDK slot, with
   Sem's release not recorded. Start only after the Lead has recorded Sem's
   release for this run. Do not infer a release from elapsed time or from this
   document.
2. Re-check the lock's current rules: one heavy command at a time, Cargo
   `--jobs 2`, at least 50 GiB free. D: had 303.92 GiB free at preparation.
3. Do not run builds, tests, the Rust native witness, or either DX gate in
   parallel. Do not run the 682-event work; it is not part of this queue.
4. Do not edit the Sem work, push, merge, or release. The DX repository is used
   read-only; both DX runners write only inside the new work directories named
   below.

Toolchain state verified on 2026-12-23 (not a build or test):

| Host | Verified state | Use |
| --- | --- | --- |
| Windows | .NET SDK `10.0.405`; `Microsoft.NETCore.App.Host.win-x64` `8.0.25`; Python `3.13.13`; Git `2.55.0`; Rust `cargo`/`rustc` `1.99.1` in `C:\Users\Finor\.cargo\bin` | Add Rust to `PATH` for this shell: `$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"`. The Windows .NET SDK builds the existing `net8.0` projects. |
| WSL `Ubuntu` (the default and Stage 3 distro, Ubuntu 26.04.1 LTS) | `/root/.dotnet/dotnet` SDK `8.0.428`; `/root/.cargo/bin/cargo` and `rustc` `1.100.1`; `/root/.rustup`; `python3` and `mktemp`; `libnethost.so` at `/root/.dotnet/packs/Microsoft.NETCore.App.Host.linux-x64/8.0.34/runtimes/linux-x64/native/libnethost.so` | Not on `PATH` by default. Run `export PATH=/root/.dotnet:/root/.cargo/bin:$PATH` in every WSL shell. Use the `8.0.34` nethost path. |
| WSL `SLRusted-Jammy22` | Not the Stage 3 environment and not checked for .NET/Rust here | Do not use it for these gates. |

**Windows PowerShell for S4-04:** the DX script at commit `fb769693` now has
`#requires -Version 5.1`; it uses only Windows PowerShell 5.1-compatible
syntax. Run the Q-DX-07 Windows witness under Windows PowerShell
`5.1.26100.10248` first. PowerShell 7 (`pwsh`) is optional and not a
prerequisite; install it only if separately desired. Do not edit the DX script
for this queue and do not bypass its `#requires` line. Record the script's
git commit/hash with the evidence.

**Linux toolchain status:** the previous concern that the Linux tools were
missing was not correct for the Ubuntu distro. They exist under `/root` and are
simply not on `PATH`. No install is currently needed. If they later disappear,
the fallback is an official .NET 8 SDK install into `/root/.dotnet` matching
`8.0.428` and a Rust toolchain under `/root/.cargo`/`/root/.rustup` (Stage 3
used `1.99.1`; the currently present toolchain is `1.100.1`). Both require
network/cached installers and must be approved as separate environment work,
not hidden inside a gate. Record actual `dotnet --version`, `cargo --version`,
and `rustc --version` in the gate record even when reusing the present tools.

## 2. Common evidence and hash rules

The required evidence root is:

```text
D:\SLRusted-Coordination\Night-Coordination\Evidence\SDK\stage4\
```

Create one new, unused directory per OS and gate. Never overwrite a failed run
or reuse a Q-05 output directory; the Q-05 launcher refuses an existing output
directory. Use `run-1`, then `run-2`, and so on. Preserve failed run directories.

Record in each gate directory:

- the date/time, OS and kernel, WSL distro where applicable;
- `git rev-parse HEAD`, `git status --short`, and `git diff --check` output;
- the exact commands and exit codes;
- raw stdout/stderr logs;
- SHA-256 of every log and evidence input, plus `dotnet --version`,
  `cargo --version`, `rustc --version` and the nethost/data-root paths;
- the pass markers in section 5, quoted from the raw logs.

All commands below assume the NextGen repository is
`D:\SLRusted-Coordination\SLForge-NextGen` on Windows and
`/mnt/d/SLRusted-Coordination/SLForge-NextGen` in Ubuntu WSL. The DX repository
is `D:\SLRusted-Coordination\SLForge-DX`. Build outputs are inputs to later
gates; preserve them and do not reuse a build from another OS.

Clear inherited feature flags in every fresh shell before a gate so an earlier
experiment cannot make an OFF test run as ON. Stage 3's runner did the same:

```powershell
foreach ($name in 'SLFORGE_NEXTGEN_BEFORE_DAMAGE','SLFORGE_PRIVATE_BEFORE_DAMAGE','SLFORGE_PRIVATE_AFTER_DAMAGE','SLFORGE_NEXTGEN_Q05') {
  Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}
```

```sh
unset SLFORGE_NEXTGEN_BEFORE_DAMAGE SLFORGE_PRIVATE_BEFORE_DAMAGE SLFORGE_PRIVATE_AFTER_DAMAGE SLFORGE_NEXTGEN_Q05
```

The C# tests that need a route enable it explicitly in their host setup. The
Q-05 verifier sets and scrubs its own native flags; do not add them by hand or
treat an inherited ON shell as evidence.

Dependency restore note: `--no-restore` is the default below because Stage 3
already produced assets and the source projects did not change their package
references. If a build fails because assets are missing, run the documented
`dotnet restore` once under the lock and record it; do not silently remove the
failure or switch to another Distro to make the gate pass.

**CI is not runtime evidence here.** Review finding REV-0001 added a
`NextGen managed runtime tests` step to `.github/workflows/ci.yml` in commit
`cb8fe2f0` (`dotnet run -c Release --project
slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj`, unfiltered).
That CI step has **not been executed** and no CI result exists for it. Do not
treat its presence in the workflow, a local static read, or a later workflow
edit as a pass; capture the actual local full-suite run in section 4 and record
its counts and logs. Static observation for the Lead: the workflow's
`Record check results`/`checks.json` env list does not yet include the new
`nextgen_managed` step outcome, although a failing step still fails the job.

## 3. Gate order

Execute serially:

1. S4-01 Windows build + full suite.
2. S4-02 Windows real-owner tests.
3. S4-01 Linux build + full suite.
4. S4-02 Linux real-owner tests.
5. Q-05 Windows native ON witness.
6. Q-05 Linux native ON witness.
7. S4-04 Windows Q-DX-07 host witness under Windows PowerShell 5.1.
8. S4-04 Linux DX gate.

The Q-05 run is single-plugin evidence for S4-01 and S4-03. It does not replace
the two-real-owner S4-02 tests, and the DX host witness does not exercise
NextGen registration or the native bridge.

## 4. S4-01 — supported registration and plugin lifecycle

Prerequisite: the lock is released. From a clean PowerShell batch (or a fresh
WSL shell), set the evidence root and add the needed toolchain to `PATH`.

Windows:

```powershell
$stage4 = 'D:\SLRusted-Coordination\Night-Coordination\Evidence\SDK\stage4'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location 'D:\SLRusted-Coordination\SLForge-NextGen'
New-Item -ItemType Directory -Force "$stage4\s4-01\windows" | Out-Null
git rev-parse HEAD | Tee-Object "$stage4\s4-01\windows\source-head.txt"
git status --short | Tee-Object "$stage4\s4-01\windows\git-status.txt"
```

Build the NextGen solution and the Greenfield host (the latter supplies the
supported service and shared contract DLLs), then inventory and run the full
suite:

```powershell
dotnet build slforge\nextgen\SLForge.NextGen.sln -c Release --no-restore 2>&1 |
  Tee-Object "$stage4\s4-01\windows\build-solution.log"
if ($LASTEXITCODE -ne 0) { throw 'solution build failed' }

dotnet build slforge\greenfield\SLForge.Host.Game\SLForge.Host.Game.csproj -c Release --no-restore 2>&1 |
  Tee-Object "$stage4\s4-01\windows\build-host.log"
if ($LASTEXITCODE -ne 0) { throw 'host build failed' }

dotnet run --no-build --project slforge\nextgen\SLForge.NextGen.Tests\SLForge.NextGen.Tests.csproj -c Release -- --list 2>&1 |
  Tee-Object "$stage4\s4-01\windows\test-list.log"
if ($LASTEXITCODE -ne 0) { throw 'test discovery failed' }

dotnet run --no-build --project slforge\nextgen\SLForge.NextGen.Tests\SLForge.NextGen.Tests.csproj -c Release 2>&1 |
  Tee-Object "$stage4\s4-01\windows\tests-full.log"
if ($LASTEXITCODE -ne 0) { throw 'full test run failed' }
```

Linux (Ubuntu WSL; run these only after the lock is released):

```sh
set -o pipefail
export PATH=/root/.dotnet:/root/.cargo/bin:$PATH
cd /mnt/d/SLRusted-Coordination/SLForge-NextGen
STAGE4=/mnt/d/SLRusted-Coordination/Night-Coordination/Evidence/SDK/stage4
mkdir -p "$STAGE4/s4-01/linux"
git rev-parse HEAD | tee "$STAGE4/s4-01/linux/source-head.txt"
git status --short | tee "$STAGE4/s4-01/linux/git-status.txt"

dotnet --version
cargo --version
rustc --version

dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore 2>&1 |
  tee "$STAGE4/s4-01/linux/build-solution.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi

dotnet build slforge/greenfield/SLForge.Host.Game/SLForge.Host.Game.csproj -c Release --no-restore 2>&1 |
  tee "$STAGE4/s4-01/linux/build-host.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi

dotnet run --no-build --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --list 2>&1 |
  tee "$STAGE4/s4-01/linux/test-list.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi

dotnet run --no-build --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release 2>&1 |
  tee "$STAGE4/s4-01/linux/tests-full.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi
```

There is no `--filter` on a gate's full run. The suite's discovery and
accounting guards make a filtered run inappropriate as the full-suite count.
The static inventory is **162 [Test] methods** across 26 test-bearing files. The
runtime `--list` result is authoritative; if it differs from 162, stop and report
the count rather than adjusting expectations. The positive supported-registration
cases for S4-01 are covered by the full run and by the two `NextGenRegistration_On_*`
tests. A focused supplementary command is:

```powershell
dotnet run --no-build --project slforge\nextgen\SLForge.NextGen.Tests\SLForge.NextGen.Tests.csproj -c Release -- --filter NextGenRegistration_ 2>&1 |
  Tee-Object "$stage4\s4-01\windows\registration-focused.log"
```

It should discover three tests (two positive supported-registration tests and
the OFF service-absence test). Run the same focused command on Linux with
`--filter NextGenRegistration_`. It is supplementary and does not replace the
unfiltered run.

The registration tests load the real plugin probes through `GameHost.ForTests`
and obtain the service only with
`Context.Services.Get<INextGenPluginRegistration>()`; the host must publish
`INextGenPluginRegistration` while the plugin is registering. The old
reflection seam is not the supported path.

Expected S4-01 observations:

- Both builds exit 0. Treat the build exit code as authoritative for success;
  .NET's "Build succeeded" text may be localized. Inspect warnings/errors and
  report any nonzero warning count.
- The unfiltered run reports `status: PASS`, the accounting line
  `ACCOUNTING: discovered=162 executed=162 passed=162 failed=0 skipped=0
  (accounting: OK)`, and no `FAIL` line. The actual counts must match the
  `--list` count recorded for that platform.
- The registration-focused run reports 3 discovered and 3 passed.

## 5. S4-02 — two real plugin owners

Run only after S4-01 has passed on that platform. The required cases must use
at least two real plugin owners and the supported registration service. The
five tests whose names begin `S4-02 TwoRealPlugins...` load real plugin probes
through the host and register through `Context.Services.Get<INextGenPluginRegistration>()`.
The synthetic `MultiPluginDispatchTests` are useful supplementary tests, but
their synthetic `EventOwner` instances alone cannot satisfy S4-02.

Windows:

```powershell
$stage4 = 'D:\SLRusted-Coordination\Night-Coordination\Evidence\SDK\stage4'
Set-Location 'D:\SLRusted-Coordination\SLForge-NextGen'
New-Item -ItemType Directory -Force "$stage4\s4-02\windows" | Out-Null
dotnet run --no-build --project slforge\nextgen\SLForge.NextGen.Tests\SLForge.NextGen.Tests.csproj -c Release -- --filter TwoRealPlugins 2>&1 |
  Tee-Object "$stage4\s4-02\windows\two-real-owners.log"
if ($LASTEXITCODE -ne 0) { throw 'S4-02 Windows tests failed' }
```

Linux:

```sh
set -o pipefail
export PATH=/root/.dotnet:/root/.cargo/bin:$PATH
cd /mnt/d/SLRusted-Coordination/SLForge-NextGen
STAGE4=/mnt/d/SLRusted-Coordination/Night-Coordination/Evidence/SDK/stage4
mkdir -p "$STAGE4/s4-02/linux"
dotnet run --no-build --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter TwoRealPlugins 2>&1 |
  tee "$STAGE4/s4-02/linux/two-real-owners.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi
```

Expected: 5 discovered and 5 passed, including the real-owner plural cases
(equal-priority ordering, veto propagation, fault rollback, unload/reload, and
after-damage fault isolation). The full suite also contains four synthetic
`S4-02 MultiPlugin...` tests; report them separately, never as the sole
two-real-owner evidence. No test labels or counts may be manufactured from the
static inventory.

## 6. S4-03 / Q-05 — native ON witness

### Shared prerequisites

- The exact platform host build from S4-01, with `SLForge.SDK.dll`,
  `SLForge.NextGen.Runtime.dll` and `SLForge.NextGen.Contracts.dll` beside the
  host DLL. Do not mix OS builds.
- The pinned five-file data root:
  `schema/schema.json`, `world/identities.json`, `world/mapgen.json`,
  `world/roles.json`, `world/items.json`.
- A real host `nethost` for that OS. The Linux nethost path is now
  `/root/.dotnet/packs/Microsoft.NETCore.App.Host.linux-x64/8.0.34/runtimes/linux-x64/native/libnethost.so`;
  the Windows path is
  `C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll`.
  These are different binaries and must not be substituted for each other.
- A real `slrusted` test binary containing
  `slforge::tests::public_api::nextgen_native_on::nextgen_native_on_applies_pre_and_posts_once`.

The five-file data root verified against the Stage 3 pinned hashes is
`D:\SLRusted-Coordination\SLForge-Ordinary-f9e06e2c-02\greenfield-restart\data`
(and `/mnt/d/...` in WSL). Its hashes match the Stage 3 manifest for all five
files. Do **not** use `D:\SLRusted-unified\data` as the Q-05 data root: at
preparation only two of its five files matched the pinned Stage 3 hashes.
Verify the five hashes immediately before each run.

The Q-05 launcher stages `SLForge.NextGen.Runtime.dll` and
`SLForge.NextGen.Contracts.dll` from the Greenfield host directory into the
fixture package as `sharedAssemblies` and pins their hashes; no extra switch is
required. The verifier sets the native ON flags itself and requires the
supported-registration marker, all five managed phases
(`registration`, `ready`, `pre`, `legacy`, `post`), exactly one native receipt,
one native test pass, and a 5.0 health drop. It rejects the old reflection
witness. A successful output is single-plugin evidence only.

### Windows

First build the witness DLL against the exact host build. This is a separate
heavy command from the launcher:

```powershell
$stage4 = 'D:\SLRusted-Coordination\Night-Coordination\Evidence\SDK\stage4'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location 'D:\SLRusted-Coordination\SLForge-NextGen'
New-Item -ItemType Directory -Force "$stage4\s4-03\windows" | Out-Null

dotnet build slforge\tests\NextGenNativeWitness\NextGenNativeWitness.csproj -c Release `
  -p:WitnessSdkAssembly="D:\SLRusted-Coordination\SLForge-NextGen\slforge\greenfield\SLForge.Host.Game\bin\Release\net8.0\SLForge.SDK.dll" 2>&1 |
  Tee-Object "$stage4\s4-03\windows\witness-build.log"
if ($LASTEXITCODE -ne 0) { throw 'witness build failed' }

cargo test --locked -p slrusted --no-run --jobs 2 2>&1 |
  Tee-Object "$stage4\s4-03\windows\slrusted-build.log"
if ($LASTEXITCODE -ne 0) { throw 'slrusted test-binary build failed' }
```

Locate the freshly built native test binary; this must name the executable just
produced by the preceding build:

```powershell
$testBin = Get-ChildItem target\debug\deps -Filter 'slrusted-*.exe' |
  Where-Object { $_.Extension -eq '.exe' } |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $testBin) { throw 'no slrusted test binary found' }
$testBin.FullName | Tee-Object "$stage4\s4-03\windows\test-bin-path.txt"
```

Run the witness into a new unused directory:

```powershell
$nethost = 'C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
$data = 'D:\SLRusted-Coordination\SLForge-Ordinary-f9e06e2c-02\greenfield-restart\data'
$out = "$stage4\s4-03\windows\q05-run-1"
if (Test-Path $out) { throw "Q-05 output already exists: $out" }

python -I -B slforge\greenfield\tests\run_nextgen_native_on.py `
  --test-bin $testBin.FullName `
  --nethost $nethost `
  --data $data `
  --green-host slforge\greenfield\SLForge.Host.Game\bin\Release\net8.0\SLForge.Host.Game.dll `
  --fixture slforge\tests\NextGenNativeWitness\bin\Release\net8.0\NextGenNativeWitness.dll `
  --output $out 2>&1 |
  Tee-Object "$stage4\s4-03\windows\q05-launcher.log"
if ($LASTEXITCODE -ne 0) { throw 'Q-05 Windows failed' }
```

### Linux — exact Stage 4 command

The existing S4-03 preparation command is reproduced here with the verified
paths. Run from the repository root in Ubuntu WSL:

```sh
export PATH=/root/.dotnet:/root/.cargo/bin:$PATH
cd /mnt/d/SLRusted-Coordination/SLForge-NextGen
STAGE4=/mnt/d/SLRusted-Coordination/Night-Coordination/Evidence/SDK/stage4
mkdir -p "$STAGE4/s4-03/linux"

dotnet build slforge/tests/NextGenNativeWitness/NextGenNativeWitness.csproj -c Release \
  -p:WitnessSdkAssembly="$PWD/slforge/greenfield/SLForge.Host.Game/bin/Release/net8.0/SLForge.SDK.dll" 2>&1 |
  tee "$STAGE4/s4-03/linux/witness-build.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi

cargo test --locked -p slrusted --no-run --jobs 2 2>&1 |
  tee "$STAGE4/s4-03/linux/slrusted-build.log"
e=$?; if [ "$e" -ne 0 ]; then exit "$e"; fi

TEST_BIN="$(find target/debug/deps -maxdepth 1 -type f -name 'slrusted-*' \
  ! -name '*.d' -perm -u+x -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)"
if [ -z "$TEST_BIN" ]; then echo 'no slrusted test binary found' >&2; exit 1; fi
NETHOST=/root/.dotnet/packs/Microsoft.NETCore.App.Host.linux-x64/8.0.34/runtimes/linux-x64/native/libnethost.so
DATA=/mnt/d/SLRusted-Coordination/SLForge-Ordinary-f9e06e2c-02/greenfield-restart/data
OUT="$STAGE4/s4-03/linux/q05-run-1"
if [ -e "$OUT" ]; then echo "Q-05 output already exists: $OUT" >&2; exit 1; fi

printf '%s\n' "$TEST_BIN" | tee "$STAGE4/s4-03/linux/test-bin-path.txt"
sha256sum "$NETHOST" | tee "$STAGE4/s4-03/linux/nethost-sha256.txt"

python3 -I -B slforge/greenfield/tests/run_nextgen_native_on.py \
  --test-bin "$TEST_BIN" \
  --nethost "$NETHOST" \
  --data "$DATA" \
  --green-host slforge/greenfield/SLForge.Host.Game/bin/Release/net8.0/SLForge.Host.Game.dll \
  --fixture slforge/tests/NextGenNativeWitness/bin/Release/net8.0/NextGenNativeWitness.dll \
  --output "$OUT" 2>&1 | tee "$STAGE4/s4-03/linux/q05-launcher.log"
e=${PIPESTATUS[0]}; if [ "$e" -ne 0 ]; then exit "$e"; fi
```

Do not use `/usr/share/dotnet` in the Linux command on this host; the Stage 3
toolchain is installed under `/root/.dotnet`, and the current nethost patch is
8.0.34. A Windows nethost, Windows target binary, or default distro without
`PATH` produces a non-evidence failure.

### Q-05 pass markers and evidence

A pass requires launcher exit 0 together with the raw output and verifier
record in the output directory, including:

- the success line
  `PASS: Q-05 native ON witness (single-plugin supported registration; the Stage 4 multi-owner gate still requires separate evidence)`;
- exactly one native test result: `test result: ok. 1 passed;`;
- a supported-registration marker, the five managed phases, exactly one
  receipt, and the 5.0 health drop;
- input, fixture, shared-contract and output hashes recorded by the launcher
  and verifier.

Retain failed runs. Re-run with `q05-run-2`, etc.; never remove or overwrite an
existing output directory. The Stage 3 Q-05 evidence remains historical and is
not Stage 4 evidence.

## 7. S4-04 — Q-DX-07 host/loader and Linux DX evidence

This gate exercises the DX generated-plugin host witness and Linux DX gates. It
does not prove NextGen registration, two-owner dispatch, or the native bridge.
Run only after the lock is released and S4-01..S4-03 evidence is recorded. The
Windows run uses Windows PowerShell 5.1; PowerShell 7 is optional.

### Windows

The DX script commit `fb769693` has `#requires -Version 5.1`. Use Windows
PowerShell 5.1 as the primary path:

```powershell
$stage4 = 'D:\SLRusted-Coordination\Night-Coordination\Evidence\SDK\stage4'
Set-Location 'D:\SLRusted-Coordination\SLForge-DX'
New-Item -ItemType Directory -Force "$stage4\s4-04\windows" | Out-Null
git rev-parse HEAD | Tee-Object "$stage4\s4-04\windows\dx-head.txt"
$PSVersionTable.PSVersion.ToString() | Tee-Object "$stage4\s4-04\windows\powershell-version.txt"
$work = "$stage4\s4-04\windows\qdx07-work-1"
if (Test-Path $work) { throw "DX work directory already exists: $work" }
powershell.exe -NoProfile -ExecutionPolicy Bypass `
  -File slforge\tests\GeneratedPluginHostWitness\run-sample.ps1 `
  -WorkDirectory $work 2>&1 |
  Tee-Object "$stage4\s4-04\windows\qdx07-run.log"
if ($LASTEXITCODE -ne 0) { throw 'Q-DX-07 Windows host witness failed' }
```

`powershell.exe` resolves to the installed Windows PowerShell 5.1. If
PowerShell 7 is later installed, `pwsh -NoProfile -File ...` may be used as an
optional alternative, but it is not required for S4-04 and must not be used to
replace a required 5.1 run. The script generates a fresh hello-world plugin,
builds it Release, extracts and pins the package, builds the host witness, and
runs it. It never starts a game or server. Success requires exit 0 and the
`QDX07_HOST_WITNESS_OK` marker in the raw output. It does not cover NextGen.

### Linux

Run in Ubuntu WSL with the toolchain on `PATH`; the script requires
`python3`, `dotnet`, and `mktemp`:

```sh
set -o pipefail
export PATH=/root/.dotnet:/root/.cargo/bin:$PATH
cd /mnt/d/SLRusted-Coordination/SLForge-DX
STAGE4=/mnt/d/SLRusted-Coordination/Night-Coordination/Evidence/SDK/stage4
mkdir -p "$STAGE4/s4-04/linux"
work="$STAGE4/s4-04/linux/dx-gate-work-1"
if [ -e "$work" ]; then echo "DX work directory already exists: $work" >&2; exit 1; fi
bash slforge/tests/DxLinuxGate/run-linux-dx-gate.sh "$work" 2>&1 |
  tee "$STAGE4/s4-04/linux/dx-gate.log"
e=${PIPESTATUS[0]}; if [ "$e" -ne 0 ]; then exit "$e"; fi
```

This six-stage gate runs the CLI tests, Inspector tests, static DX contract
checks, analyzer tests, generation/build of all eight ready templates, and a
fresh Q-DX-07 hello-world host witness. It needs no PowerShell. Success requires
exit 0, all `[linux-gate] stage N/6` markers, and the final
`QDX07_HOST_WITNESS_OK` marker. The Stage 3 counts (CLI 58 tests with two
symlink skips, Inspector 64, static 538 checks, analyzer 17, 8/8 templates) are
historical references only; record the current output.

## 8. Expected failures and how to classify them

These are predictions for the first runtime attempt, not findings:

- **Windows S4-04 PowerShell failure:** the current DX script requires only
  PowerShell 5.1. If a version-gate error appears, check that you are running
  the `fb769693`-or-newer script and record its HEAD; do not patch the DX script
  during this queue. Do not install PowerShell 7 as a workaround without Lead
  approval; it is optional.
- **Rust/cargo not found:** add
  `$env:USERPROFILE\.cargo\bin` (Windows) or `/root/.cargo/bin` (Ubuntu) to
  `PATH`; cargo exists in both.
- **Linux dotnet not found:** add `/root/.dotnet`; it exists there. The failure
  is a PATH failure, not a missing SDK.
- **Restore errors (`NETSDK1004`, missing `project.assets.json`, or restore
  errors):** the first platform build needs its own restore after a fresh
  checkout. Run one documented restore under the lock and report it. Do not
  share Windows `obj` assets with Linux.
- **nethost load failure:** wrong OS binary or wrong pack patch. Use the exact
  Windows or Linux path in section 6 and record its SHA-256.
- **Q-05 "output already exists":** the verifier/launcher is correctly refusing
  to overwrite evidence. Choose the next `run-N`.
- **Q-05 missing shared contracts:** the Greenfield host build did not produce
  `SLForge.NextGen.Runtime.dll`/`SLForge.NextGen.Contracts.dll` beside
  `SLForge.SDK.dll`, or the witness was built against a different host
  directory. Rebuild the host and witness from the same snapshot.
- **Wrong test count:** the current source is statically 162 tests. If runtime
  discovery differs, preserve the log and report it; do not force a filter to
  make the accounting pass.
- **S4-02 only synthetic tests passed:** that is not S4-02 evidence. The
  `TwoRealPlugins` tests must run and pass.
- **Stage 3 references to 141 tests or to 8.0.25 as the Ubuntu nethost:** those
  are stale references for this stage; the current static inventory is 162 and
  the verified Ubuntu nethost is 8.0.34. Do not edit historical evidence.

## 9. Cleanup and closeout

Keep all evidence directories and build outputs needed to reproduce the gates;
failed runs are retained. The generated Q-DX-07 work directories are inside the
Stage 4 evidence tree and must not be deleted. Do not delete or rewrite Stage 3
evidence. A rerun always uses a new directory.

No cleanup command is required for a successful pass. Do not start a game or
server; neither DX runner nor the Q-05 witness starts one. If any process is
left running, stop it and record the fact; never leave concurrent builds.

When reporting back to the Lead, provide for each gate:

- status `PASS`, `FAIL`, or `BLOCKED`;
- OS, date/time, HEAD, toolchain versions, and lock-release confirmation;
- exit code and exact quoted pass/fail markers;
- raw log and evidence directory paths;
- SHA-256 of each raw log, plus the SHA-256 values recorded by Q-05;
- discovered/executed/passed/failed counts for each C# form and the native
  witness count;
- any failure's final lines and the next new run directory.

Gate owners report facts to the Lead; only the Lead/A6 records acceptance
against `STAGE4-ACCEPTANCE-MATRIX.md`. This queue itself records no acceptance.

## 10. Static audit notes (not runtime results)

- The supported service is published by the Greenfield host while the plugin's
  registration phase is active; missing service throws
  `KeyNotFoundException`. The host's `ManagedServiceRegistry.Get<T>` enforces
  missing/inactive-service failure.
- `NextGenPluginRegistration` rejects missing routes and mismatched Before/After
  buses, revokes registrations on disposal, and removes tracked inventory. The
  Before route uses the host's `ProposalOnlyBeforeDamageBridge` and the tracked
  inventory; the After route registers a post handler on the shared bus.
- The five `S4-02 TwoRealPlugins...` tests are the only plural real-plugin cases
  ready for S4-02. The four `MultiPluginDispatchTests` use synthetic owners and
  remain supplementary.
- Low-risk static observation, not fixed here: `ManagedNotificationSession`
  disposes `nextGenRegistration` during `CleanOwnedResources`, but that cleanup
  is not wrapped in `finally`; if an earlier cleanup call throws, NextGen
  disposal waits for the retry path. This is a failure-path resilience concern
  for review, not evidence against the success path.
- No reflection seam was added by the supported registration path. The Q-05
  verifier continues to reject the old reflection witness.
- S4-04's host witness is independent of NextGen. Neither a DX host pass nor
  the Linux DX gate can be cited for S4-01..S4-03.
