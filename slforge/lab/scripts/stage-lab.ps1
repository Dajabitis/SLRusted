#requires -Version 5.1
<#
.SYNOPSIS
Stages built lab packages (DLL, PDB, manifest and shared contract) into
slforge/lab/dist/packages. It does not build or run anything.

.DESCRIPTION
Only the plugin DLL/PDB, the manifest, the explicitly shared lab contract, and
the two NextGen assemblies declared by DamageController are copied.
SLForge.SDK.dll is deliberately not packaged. The competitor package is a copy
of the custom-item plugin with a different manifest id, used only for the
duplicate-type conflict scenario.
#>
[CmdletBinding()]
param(
    [string]$Configuration = 'Release',
    [string]$DistRoot = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$labRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrEmpty($DistRoot)) { $DistRoot = Join-Path $labRoot 'dist\packages' }
$DistRoot = [System.IO.Path]::GetFullPath($DistRoot)
$labPrefix = [System.IO.Path]::GetFullPath($labRoot) + [System.IO.Path]::DirectorySeparatorChar
if (-not $DistRoot.StartsWith($labPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing to replace a dist root outside the lab: $DistRoot"
}

$plugins = @(
    'WelcomePlugin',
    'AdminTools',
    'CustomItems',
    'DamageController',
    'RoundManager',
    'CustomRoles',
    'WorldController',
    'PluginCommunication',
    'PluginCommunicationConsumer',
    'LifecycleStress',
    'FaultInjection'
)
$sharedContract = @('PluginCommunication', 'PluginCommunicationConsumer')
$contractDll = Join-Path $labRoot "contracts\SLForge.Lab.Contracts\bin\$Configuration\net10.0\SLForge.Lab.Contracts.dll"
$nextGenShared = @('SLForge.NextGen.Runtime.dll', 'SLForge.NextGen.Contracts.dll')

if (Test-Path -LiteralPath $DistRoot) { Remove-Item -LiteralPath $DistRoot -Recurse -Force }
New-Item -ItemType Directory -Path $DistRoot -Force | Out-Null

function Quote-Batch([string]$text) {
    return '"' + ($text -replace '"', '""') + '"'
}

$utf8 = New-Object System.Text.UTF8Encoding($false)

foreach ($folder in $plugins) {
    $sourceDir = Join-Path $labRoot "plugins\$folder"
    $binDir = Join-Path $sourceDir "bin\$Configuration\net10.0"
    $dll = Join-Path $binDir "$folder.dll"
    if (-not (Test-Path -LiteralPath $dll)) {
        throw "Missing build output $dll. Run build-lab.ps1 -AuthorizeHeavyBuild first."
    }
    $targetDir = Join-Path $DistRoot $folder
    New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
    Copy-Item -LiteralPath $dll -Destination $targetDir
    $pdb = Join-Path $binDir "$folder.pdb"
    if (Test-Path -LiteralPath $pdb) { Copy-Item -LiteralPath $pdb -Destination $targetDir }
    Copy-Item -LiteralPath (Join-Path $sourceDir 'plugin.json') -Destination $targetDir
    if ($sharedContract -contains $folder) {
        if (-not (Test-Path -LiteralPath $contractDll)) {
            throw "Missing shared contract build output $contractDll."
        }
        Copy-Item -LiteralPath $contractDll -Destination $targetDir
    }
    if ($folder -eq 'DamageController') {
        # Sidecar manifests only share explicitly declared assemblies. These two
        # NextGen assemblies are host-owned components but are loaded through the
        # package's sidecar, so the package must carry the exact built copies.
        foreach ($assembly in $nextGenShared) {
            $candidate = Join-Path $binDir $assembly
            if (-not (Test-Path -LiteralPath $candidate)) {
                throw "Missing $assembly next to DamageController.dll. Build the DamageController project with its NextGen references."
            }
            Copy-Item -LiteralPath $candidate -Destination $targetDir
        }
    }
    Write-Host ('stage-lab: staged {0}' -f $folder)
}

# Conflict fixture: a second package id using the same entry assembly and default
# custom item type id. The host's duplicate-registration behavior is the subject.
$competitorDir = Join-Path $DistRoot 'CustomItemsCompetitor'
New-Item -ItemType Directory -Path $competitorDir -Force | Out-Null
$customItemsDll = Join-Path $DistRoot 'CustomItems\CustomItems.dll'
Copy-Item -LiteralPath $customItemsDll -Destination $competitorDir
$competitorPdb = Join-Path $DistRoot 'CustomItems\CustomItems.pdb'
if (Test-Path -LiteralPath $competitorPdb) { Copy-Item -LiteralPath $competitorPdb -Destination $competitorDir }
$manifestPath = Join-Path (Join-Path $labRoot 'plugins\CustomItems') 'plugin.json'
$manifest = [System.IO.File]::ReadAllText($manifestPath, $utf8) | ConvertFrom-Json
$manifest.id = 'lab.custom-items-competitor'
$competitorJson = $manifest | ConvertTo-Json -Depth 6
[System.IO.File]::WriteAllText((Join-Path $competitorDir 'plugin.json'), $competitorJson, $utf8)
Write-Host 'stage-lab: staged CustomItemsCompetitor (conflict fixture, not one of the ten named plugins)'

Write-Host "stage-lab: done. Packages at $DistRoot"
Write-Host 'stage-lab: copy the folders into the configured plugin root, e.g. <AppData>\SLForge\plugins\7777\.'
