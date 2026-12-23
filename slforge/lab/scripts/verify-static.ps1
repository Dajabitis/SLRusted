#requires -Version 5.1
<#
.SYNOPSIS
Static-only checks for the Stage 6 lab. This script does not build or run a server.

.DESCRIPTION
It validates manifests, required plugin IDs, public entry types, settings examples,
scenario JSON and project references. It is intentionally conservative: a green
result is preparation evidence, not runtime acceptance.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$labRoot = Split-Path -Parent $PSScriptRoot
$failures = New-Object 'System.Collections.Generic.List[string]'
$checks = 0

function Check([bool]$condition, [string]$message) {
    $script:checks++
    if (-not $condition) { $script:failures.Add($message) }
}

function Read-Utf8([string]$path) {
    return [System.IO.File]::ReadAllText($path, (New-Object System.Text.UTF8Encoding($false)))
}

function Read-Json([string]$path) {
    return (Read-Utf8 $path) | ConvertFrom-Json
}

$requiredIds = @(
    'lab.welcome',
    'lab.admin-tools',
    'lab.custom-items',
    'lab.damage-controller',
    'lab.round-manager',
    'lab.custom-roles',
    'lab.world-controller',
    'lab.plugin-communication',
    'lab.lifecycle-stress',
    'lab.fault-injection'
)

$manifests = New-Object 'System.Collections.Generic.List[object]'
$pluginDirs = Get-ChildItem -Path (Join-Path $labRoot 'plugins') -Directory
foreach ($dir in $pluginDirs) {
    $manifestPath = Join-Path $dir.FullName 'plugin.json'
    Check (Test-Path -LiteralPath $manifestPath) "missing manifest: $($dir.Name)/plugin.json"
    if (-not (Test-Path -LiteralPath $manifestPath)) { continue }

    try {
        $manifest = Read-Json $manifestPath
    } catch {
        Check $false "invalid JSON manifest: $($dir.Name)/plugin.json ($($_.Exception.Message))"
        continue
    }
    $manifests.Add([pscustomobject]@{ Folder = $dir.Name; Manifest = $manifest; Path = $manifestPath })

    Check ($manifest.apiVersion -eq 2) "$($dir.Name): apiVersion must be 2"
    Check ($null -ne $manifest.id -and $manifest.id -match '^[a-z0-9][a-z0-9._-]{1,62}$') "$($dir.Name): invalid manifest id"
    Check ($manifest.entryAssembly -eq "$($dir.Name).dll") "$($dir.Name): entryAssembly must match folder Leaf (.dll)"
    Check ($null -ne $manifest.entryType -and $manifest.entryType.Length -gt 0) "$($dir.Name): missing entryType"
    Check ($null -ne $manifest.dependencies) "$($dir.Name): dependencies must be an explicit array"
    Check ($null -ne $manifest.sharedAssemblies) "$($dir.Name): sharedAssemblies must be an explicit array"
    if ($null -ne $manifest.sharedAssemblies) {
        Check (@($manifest.sharedAssemblies | Where-Object { $_ -match '^SLForge\.SDK\.dll$' }).Count -eq 0) "$($dir.Name): must not ship SLForge.SDK.dll"
    }

    $sourceFiles = @(Get-ChildItem -Path $dir.FullName -File -Filter '*.cs')
    Check ($sourceFiles.Count -gt 0) "$($dir.Name): no C# source"
    $allSource = ($sourceFiles | ForEach-Object { Read-Utf8 $_.FullName }) -join "`n"

    if ($null -ne $manifest.entryType -and $manifest.entryType.Length -gt 0) {
        $shortName = ($manifest.entryType -split '\.')[-1]
        Check ($allSource -match ("(?m)^\s*public\s+sealed\s+class\s+" + [regex]::Escape($shortName) + "\b")) "$($dir.Name): public sealed entry class '$shortName' not found"
        $namespaceMatch = [regex]::Match($allSource, '(?m)^namespace\s+([A-Za-z0-9_.]+);')
        Check ($namespaceMatch.Success) "$($dir.Name): no file-scoped namespace found"
        if ($namespaceMatch.Success) {
            Check ($manifest.entryType -eq ($namespaceMatch.Groups[1].Value + '.' + $shortName)) "$($dir.Name): entryType must equal namespace.entryclass ($($namespaceMatch.Groups[1].Value).$shortName)"
        }
    }

    # Static authoring guard: the lab may use the public SDK, the public NextGen runtime
    # registration surface, and its own contract assembly, but never host internals.
    $forbidden = @(
        'SLForge\.Host\.Game',
        'SLForge\.Host\.Loader',
        'GameHost\.ForTests',
        'ManagedServiceRegistry',
        'BindingFlags',
        'System\.Reflection',
        'host\.Mscorlib',
        'NextGen\.Tests'
    )
    foreach ($pattern in $forbidden) {
        Check ($allSource -notmatch $pattern) "$($dir.Name): forbidden internal or reflection reference matches $pattern"
    }

    $csproj = Join-Path $dir.FullName "$($dir.Name).csproj"
    Check (Test-Path -LiteralPath $csproj) "$($dir.Name): missing csproj"
    if (Test-Path -LiteralPath $csproj) {
        $projectText = Read-Utf8 $csproj
        Check ($projectText -notmatch 'SLForge\.Host\.Game|SLForge\.Host\.Loader|SLForge\.NextGen\.Tests') "$($dir.Name): csproj references a host-internal or test project"
        Check ($projectText -match 'SLForge\.SDK\.csproj') "$($dir.Name): csproj must reference the public SDK project"
        Check ($projectText -notmatch 'PackageReference\s+Include="SLForge') "$($dir.Name): must not consume SLForge through a package"
    }
}

$byId = @{}
foreach ($entry in $manifests) { $byId[$entry.Manifest.id] = $entry }
foreach ($id in $requiredIds) {
    Check $byId.ContainsKey($id) "missing required manifest id: $id"
}
$slforgeRoot = Split-Path -Parent $labRoot
$sharedSources = @{
    'SLForge.Lab.Contracts.dll' = Join-Path (Join-Path $labRoot 'contracts\SLForge.Lab.Contracts') 'SLForge.Lab.Contracts.csproj'
    'SLForge.NextGen.Runtime.dll' = Join-Path (Join-Path $slforgeRoot 'nextgen\SLForge.NextGen.Runtime') 'SLForge.NextGen.Runtime.csproj'
    'SLForge.NextGen.Contracts.dll' = Join-Path (Join-Path $slforgeRoot 'nextgen\SLForge.NextGen.Contracts') 'SLForge.NextGen.Contracts.csproj'
}
foreach ($entry in $manifests) {
    foreach ($dependency in @($entry.Manifest.dependencies)) {
        Check $byId.ContainsKey($dependency) "$($entry.Folder): declared dependency '$dependency' has no manifest in this lab"
    }
    foreach ($shared in @($entry.Manifest.sharedAssemblies)) {
        # Only public source projects staged by the lab may appear in sharedAssemblies.
        Check $sharedSources.ContainsKey([string]$shared) "$($entry.Folder): shared assembly '$shared' has no known public source project"
        if ($sharedSources.ContainsKey([string]$shared)) {
            Check (Test-Path -LiteralPath $sharedSources[[string]$shared]) "$($entry.Folder): shared assembly '$shared' source project is missing"
        }
    }
}

$busProvider = $byId['lab.plugin-communication']
if ($null -ne $busProvider) {
    Check (@($busProvider.Manifest.sharedAssemblies) -contains 'SLForge.Lab.Contracts.dll') 'bus provider must declare SLForge.Lab.Contracts.dll as shared'
}
$damageController = $byId['lab.damage-controller']
if ($null -ne $damageController) {
    Check (@($damageController.Manifest.sharedAssemblies) -contains 'SLForge.NextGen.Runtime.dll') 'DamageController must declare SLForge.NextGen.Runtime.dll as shared (sidecar layout)'
    Check (@($damageController.Manifest.sharedAssemblies) -contains 'SLForge.NextGen.Contracts.dll') 'DamageController must declare SLForge.NextGen.Contracts.dll as shared (sidecar layout)'
}
$busConsumer = $byId['lab.plugin-communication-consumer']
if ($null -ne $busConsumer) {
    Check (@($busConsumer.Manifest.sharedAssemblies) -contains 'SLForge.Lab.Contracts.dll') 'bus consumer must declare SLForge.Lab.Contracts.dll as shared'
    Check (@($busConsumer.Manifest.dependencies) -contains 'lab.plugin-communication') 'bus consumer must declare the provider dependency'
    $consumerSource = (Get-ChildItem -Path (Join-Path $labRoot 'plugins\PluginCommunicationConsumer') -File -Filter '*.cs' | ForEach-Object { Read-Utf8 $_.FullName }) -join "`n"
    Check ($consumerSource -match 'Context\.Services\.Get<ILabBus>\(\)') 'bus consumer must resolve its service through IServiceAccess'
    Check ($consumerSource -notmatch 'Register<ILabBus>') 'bus consumer must not register the provider service itself'
}

$contractFiles = @('SLForge.Lab.Contracts.csproj', 'ILabBus.cs')
foreach ($file in $contractFiles) {
    Check (Test-Path -LiteralPath (Join-Path (Join-Path $labRoot 'contracts\SLForge.Lab.Contracts') $file)) "missing contract file: $file"
}

$settingsExamples = Get-ChildItem -Path (Join-Path $labRoot 'plugins') -Recurse -File -Filter 'settings.example.json'
foreach ($settings in $settingsExamples) {
    try { $null = Read-Json $settings.FullName } catch { Check $false "invalid settings example: $($settings.FullName)" }
}

$scenarioPath = Join-Path (Join-Path $labRoot 'scenarios') 'lab-scenarios.json'
Check (Test-Path -LiteralPath $scenarioPath) 'missing scenarios/lab-scenarios.json'
if (Test-Path -LiteralPath $scenarioPath) {
    try {
        $scenarioDoc = Read-Json $scenarioPath
        Check ($scenarioDoc.schema -eq 'slforge-lab-scenarios/v1') 'scenario schema must be slforge-lab-scenarios/v1'
        Check ($scenarioDoc.heavyRunAuthorized -eq $false) 'scenarios must stay marked not-yet-run until the Lead releases the heavy slot'
        Check (@($scenarioDoc.scenarios).Count -gt 0) 'scenario list is empty'
        foreach ($scenario in @($scenarioDoc.scenarios)) {
            Check ($scenario.id -match '^LAB-[A-Z]+-\d{2}$') "invalid scenario id: $($scenario.id)"
            Check (@($scenario.steps).Count -gt 0) "scenario $($scenario.id): no steps"
        }
        $scenarioJson = Read-Utf8 $scenarioPath
        foreach ($id in $requiredIds) {
            Check ($scenarioJson -match [regex]::Escape($id)) "scenario coverage does not name required plugin $id"
        }
    } catch {
        Check $false "invalid scenario JSON: $($_.Exception.Message)"
    }
}

$rustManifest = Join-Path (Join-Path (Join-Path $labRoot 'rust') 'LabRustParticipant') 'Cargo.toml'
$rustSource = Join-Path (Join-Path (Join-Path $labRoot 'rust') 'LabRustParticipant') 'src\lib.rs'
Check (Test-Path -LiteralPath $rustManifest) 'missing Rust participant crate'
Check (Test-Path -LiteralPath $rustSource) 'missing Rust participant source'
if (Test-Path -LiteralPath $rustManifest) {
    $cargoText = Read-Utf8 $rustManifest
    Check ($cargoText -match 'sl-game\s*=\s*\{\s*path\s*=\s*"\.\./\.\./\.\./\.\./crates/sl-game"') 'Rust crate must depend on the local public sl-game crate'
}
if (Test-Path -LiteralPath $rustSource) {
    $rustText = Read-Utf8 $rustSource
    Check ($rustText -match 'sl_game::slforge_sdk') 'Rust participant must use only the public sl_game::slforge_sdk'
    Check ($rustText -notmatch 'std::fs|File::|Command::new|unsafe') 'Rust participant must not bypass the SDK with filesystem/process/unsafe code'
}

if ($failures.Count -gt 0) {
    Write-Host "STATIC LAB CHECKS FAILED ($($failures.Count) of $checks)"
    $failures | ForEach-Object { Write-Host " - $_" }
    exit 1
}

Write-Host "STATIC LAB CHECKS PASSED ($checks checks)"
Write-Host "Manifests: $($manifests.Count); required ids: $($requiredIds.Count); scenarios: $(@($scenarioDoc.scenarios).Count)"
Write-Host "No build or server process was started."
