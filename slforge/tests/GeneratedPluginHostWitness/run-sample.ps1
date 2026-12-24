#requires -Version 5.1
<#
.SYNOPSIS
    Future runtime witness for DX Q-DX-07: generate, build, extract and load a ready-template plugin.

.DESCRIPTION
    This gate performs real dotnet work. Do not run it during a static-only phase.
    It generates the ready hello-world template, builds the generated plugin, creates
    the extracted sidecar layout, pins both package files, builds the host witness,
    and runs it. It never starts a game or server and never touches the client.

.PARAMETER WorkDirectory
    New, empty directory for generated/build outputs. Defaults to a fresh directory
    under the system temp path. The script refuses an existing directory.
#>
param(
    [string]$WorkDirectory = (Join-Path ([System.IO.Path]::GetTempPath()) ("slforge-qdx07-" + [guid]::NewGuid().ToString('N')))
)

$ErrorActionPreference = 'Stop'

function Assert-ExitCode([string]$Step) {
    if ($LASTEXITCODE -ne 0) {
        throw "$Step failed with exit code $LASTEXITCODE."
    }
}

if (Test-Path -LiteralPath $WorkDirectory) {
    throw "Work directory already exists: $WorkDirectory"
}

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..')).Path
$cli = Join-Path $repoRoot 'tools\slforge-cli\slforge.py'
$project = Join-Path $PSScriptRoot 'GeneratedPluginHostWitness.csproj'
$generated = Join-Path $WorkDirectory 'generated'
$package = Join-Path $WorkDirectory 'package'

New-Item -ItemType Directory -Path $WorkDirectory | Out-Null

Write-Host "[qdx07] generating ready template into $generated"
& python -I $cli new 'qdx07.hello' --template 'hello-world' --name 'QDX07 Hello' --out $generated
Assert-ExitCode 'template generation'

Write-Host '[qdx07] building the generated plugin (Release)'
& python -I $cli build --project $generated --configuration Release
Assert-ExitCode 'generated plugin build'

$manifest = Get-Content -LiteralPath (Join-Path $generated 'plugin.json') -Raw | ConvertFrom-Json
$entryAssembly = [string]$manifest.entryAssembly
$builtDll = Join-Path (Join-Path $generated 'bin\Release\net10.0') $entryAssembly
if (-not (Test-Path -LiteralPath $builtDll -PathType Leaf)) {
    throw "Generated plugin build did not produce the manifest entry assembly: $builtDll"
}

Write-Host "[qdx07] creating extracted sidecar package at $package"
New-Item -ItemType Directory -Path $package | Out-Null
Copy-Item -LiteralPath (Join-Path $generated 'plugin.json') -Destination (Join-Path $package 'plugin.json')
Copy-Item -LiteralPath $builtDll -Destination (Join-Path $package $entryAssembly)

$manifestSha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $package 'plugin.json')).Hash
$entrySha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $package $entryAssembly)).Hash
Write-Host "[qdx07] manifest SHA-256: $manifestSha256"
Write-Host "[qdx07] entry    SHA-256: $entrySha256"

Write-Host '[qdx07] building the host witness'
& dotnet build $project -c Release --nologo
Assert-ExitCode 'host witness build'

Write-Host '[qdx07] running the host witness'
& dotnet run --project $project -c Release --no-build -- `
    --package $package `
    --manifest-sha256 $manifestSha256 `
    --entry-sha256 $entrySha256
Assert-ExitCode 'host witness run'

Write-Host "[qdx07] gate finished; inputs retained at $WorkDirectory"
