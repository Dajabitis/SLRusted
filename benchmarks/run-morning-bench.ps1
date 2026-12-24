<#
.SYNOPSIS
Runs the full 23-case benchmark matrix (all supported lanes real; unsupported
lanes emit NOT RUN from the harness itself).

.DESCRIPTION
Heavy run. Builds each benchmark project once in Release and then runs one
process per (domain, caseId, lane, phase). Raw envelopes are written to a
private output directory. Never run without the HEAVY-LOCK.
#>
[CmdletBinding()]
param(
    [string]$OutDir = 'D:\SLRusted-Coordination\Morning-Integration\Evidence\SDK\bench',
    [string]$Configuration = 'Release',
    [switch]$SkipBuild,
    [string]$DotNet = 'dotnet'
)

$ErrorActionPreference = 'Stop'
$benchRoot = $PSScriptRoot
$domains = @(
    @{ Name = 'event';     Project = 'event\SLForge.Benchmarks.Event\SLForge.Benchmarks.Event.csproj' },
    @{ Name = 'interop';   Project = 'interop\SLForge.Benchmarks.Interop\SLForge.Benchmarks.Interop.csproj' },
    @{ Name = 'scheduler'; Project = 'scheduler\SLForge.Benchmarks.Scheduler\SLForge.Benchmarks.Scheduler.csproj' },
    @{ Name = 'lifecycle'; Project = 'lifecycle\SLForge.Benchmarks.Lifecycle\SLForge.Benchmarks.Lifecycle.csproj' }
)
$lanes = @('legacy', 'nextgen')
$phases = @('cold', 'warm')

if (-not (Test-Path -LiteralPath $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}

if (-not $SkipBuild) {
    foreach ($domain in $domains) {
        $project = Join-Path $benchRoot $domain.Project
        Write-Host "bench: build $($domain.Name)"
        & $DotNet build $project -c $Configuration --nologo
        if ($LASTEXITCODE -ne 0) { throw "build failed for $($domain.Name), exit $LASTEXITCODE" }
    }
}

$summary = New-Object 'System.Collections.Generic.List[string]'
foreach ($domain in $domains) {
    $project = Join-Path $benchRoot $domain.Project
    $config = Join-Path $benchRoot "$($domain.Name)\scenarios.json"
    $scenarios = Get-Content -LiteralPath $config -Raw | ConvertFrom-Json
    foreach ($case in @($scenarios.cases)) {
        foreach ($lane in $lanes) {
            foreach ($phase in $phases) {
                $out = Join-Path $OutDir ("{0}--{1}--{2}--{3}.json" -f $domain.Name, $case.caseId, $lane, $phase)
                & $DotNet run --project $project -c $Configuration --no-build -- `
                    --lane $lane --phase $phase --case $case.caseId --config $config --out $out 2>&1 |
                    ForEach-Object { Write-Host "  [$_]" }
                $code = $LASTEXITCODE
                $status = if (Test-Path -LiteralPath $out) {
                    try { (Get-Content -LiteralPath $out -Raw | ConvertFrom-Json).status } catch { 'UNREADABLE' }
                } else { 'NO_OUTPUT' }
                $line = "{0} / {1} / {2} / {3} => {4} (exit {5})" -f $domain.Name, $case.caseId, $lane, $phase, $status, $code
                $summary.Add($line)
                Write-Host $line
            }
        }
    }
}

$summary | Set-Content -LiteralPath (Join-Path $OutDir 'RUN-SUMMARY.txt') -Encoding UTF8
Write-Host "bench: done; summary at $(Join-Path $OutDir 'RUN-SUMMARY.txt')"
