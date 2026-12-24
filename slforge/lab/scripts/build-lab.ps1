#requires -Version 5.1
<#
.SYNOPSIS
Builds the C# lab against the public SDK. Heavily guarded until the Lead releases
the build/runtime slot.

.EXAMPLE
pwsh -File slforge/lab/scripts/build-lab.ps1 -AuthorizeHeavyBuild
#>
[CmdletBinding()]
param(
    [switch]$AuthorizeHeavyBuild,
    [string]$DotNet = 'dotnet',
    [string]$Configuration = 'Release',
    [switch]$IncludeRust
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not $AuthorizeHeavyBuild) {
    Write-Host 'build-lab: refused. Building the lab is a heavy run; pass -AuthorizeHeavyBuild only after the Lead records a released Sem slot.'
    exit 2
}

$labRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $labRoot)

$projects = New-Object 'System.Collections.Generic.List[string]'
$projects.Add((Join-Path $labRoot 'contracts\SLForge.Lab.Contracts\SLForge.Lab.Contracts.csproj'))
foreach ($dir in (Get-ChildItem -Path (Join-Path $labRoot 'plugins') -Directory)) {
    $project = Join-Path $dir.FullName "$($dir.Name).csproj"
    if (Test-Path -LiteralPath $project) { $projects.Add($project) }
}

foreach ($project in $projects) {
    Write-Host "build-lab: dotnet build $project -c $Configuration"
    & $DotNet build $project -c $Configuration --nologo
    if ($LASTEXITCODE -ne 0) {
        Write-Host "build-lab: FAILED ($project), exit $LASTEXITCODE"
        exit $LASTEXITCODE
    }
}

if ($IncludeRust) {
    $cargoManifest = Join-Path (Join-Path (Join-Path $labRoot 'rust') 'LabRustParticipant') 'Cargo.toml'
    Write-Host "build-lab: cargo build --manifest-path $cargoManifest"
    Push-Location $repoRoot
    try {
        & cargo build --manifest-path $cargoManifest
        if ($LASTEXITCODE -ne 0) {
            Write-Host "build-lab: Rust participant build FAILED, exit $LASTEXITCODE"
            exit $LASTEXITCODE
        }
    } finally {
        Pop-Location
    }
}

Write-Host ('build-lab: built {0} C# project(s). No server process was started.' -f $projects.Count)
Write-Host 'Next: run scripts/stage-lab.ps1, then copy dist\packages into the configured plugin root.'
