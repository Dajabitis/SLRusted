#requires -Version 5.1
<#
.SYNOPSIS
Build and package SLRusted and SLForge from one Git revision on Windows.

.DESCRIPTION
Runs the shared pipeline behind build.sh: SLForge runtime/SDK build, workspace
tests, server kit, SDK/DeveloperTools kits and archive verification. Output goes
to dist/. Nothing is pushed, published or uploaded. The worktree must be clean.

.EXAMPLE
./build.ps1
./build.ps1 -Tests -Smoke -Data D:\path\to\pb2-data -SmokeProfile D:\path\to\profile.json
./build.ps1 -Tests -StrictFixtures
#>
param(
    [switch]$Tests,
    [switch]$StrictFixtures,
    [switch]$Smoke,
    [string]$Data = "",
    [string]$SmokeProfile = "",
    [switch]$SkipSdk,
    [switch]$SkipServer,
    [switch]$SkipVerify,
    [switch]$E2E,
    [string]$E2EData = "",
    [string]$PrivateRuntimeArchive = "",
    [string]$PrivateRuntimeReceipt = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$pipeline = Join-Path $root "tools/build/pipeline.py"

$python = $env:SLRUSTED_PYTHON
if (-not $python) {
    $candidate = Get-Command python -ErrorAction SilentlyContinue
    if ($candidate) { $python = $candidate.Source }
    else {
        $candidate = Get-Command py -ErrorAction SilentlyContinue
        if ($candidate) { $python = $candidate.Source } else { throw "Python 3.11+ is required (set SLRUSTED_PYTHON)" }
    }
}

$pipelineArgs = @()
if ($Tests) { $pipelineArgs += "--tests" }
if ($StrictFixtures) { $pipelineArgs += "--strict-fixtures" }
if ($Smoke) {
    if (-not $Data -or -not $SmokeProfile) { throw "-Smoke requires -Data and -SmokeProfile" }
    $pipelineArgs += @("--smoke-data", $Data, "--smoke-profile", $SmokeProfile)
} elseif ($SmokeProfile) { throw "-SmokeProfile requires -Smoke" }
if ($SkipSdk) { $pipelineArgs += "--skip-sdk" }
if ($SkipServer) { $pipelineArgs += "--skip-server" }
if ($SkipVerify) { $pipelineArgs += "--skip-verify" }
if ([bool]$PrivateRuntimeArchive -ne [bool]$PrivateRuntimeReceipt) {
    throw "-PrivateRuntimeArchive and -PrivateRuntimeReceipt must be supplied together"
}
if ($PrivateRuntimeArchive) {
    $pipelineArgs += @("--private-runtime-archive", $PrivateRuntimeArchive,
                      "--private-runtime-receipt", $PrivateRuntimeReceipt)
}
if ($E2E) {
    $pipelineArgs += "--e2e"
    if ($E2EData) { $pipelineArgs += "--e2e-data"; $pipelineArgs += $E2EData }
}

# Windows PowerShell 5.1 turns native stderr into a terminating error when
# $ErrorActionPreference is Stop. Keep stderr visible but let Python decide the
# result; the pipeline exit code is the only success signal.
$previousPreference = $ErrorActionPreference
$ErrorActionPreference = "Continue"
& $python -I $pipeline @pipelineArgs
$code = $LASTEXITCODE
$ErrorActionPreference = $previousPreference
exit $code
