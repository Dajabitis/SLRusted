[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Dotnet,
    [Parameter(Mandatory = $true)][string]$InstalledTargets,
    [Parameter(Mandatory = $true)][string]$SdkAssembly,
    [Parameter(Mandatory = $true)][string]$Scratch,
    [Parameter(Mandatory = $true)][string]$DotnetSha256,
    [Parameter(Mandatory = $true)][string]$TargetsSha256,
    [Parameter(Mandatory = $true)][string]$TaskSha256,
    [Parameter(Mandatory = $true)][string]$SdkSha256
)

# Source-only fixture driver. Use a fresh private directory and an already
# admitted task/SDK pair. This builds and publishes assemblies; it never runs them.
$ErrorActionPreference = 'Stop'
$task = Join-Path (Split-Path -Parent $InstalledTargets) 'SLForge.ManifestTool.dll'
$providers = [ordered]@{}
$providers.Add($Dotnet, $DotnetSha256)
$providers.Add($InstalledTargets, $TargetsSha256)
$providers.Add($task, $TaskSha256)
$providers.Add($SdkAssembly, $SdkSha256)
function Assert-Providers {
    foreach ($pair in $providers.GetEnumerator()) {
        $file = [string]$pair.Key
        if (-not [IO.Path]::IsPathRooted($file) -or -not (Test-Path -LiteralPath $file -PathType Leaf) -or
            $pair.Value -notmatch '^[a-fA-F0-9]{64}$' -or
            (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ine $pair.Value) {
            throw "Admitted provider path or digest changed: $file"
        }
    }
}
Assert-Providers
$Scratch = [IO.Path]::GetFullPath($Scratch)
if (Test-Path -LiteralPath $Scratch) { throw 'Scratch directory must not already exist.' }
[void][IO.Directory]::CreateDirectory($Scratch)
Push-Location -LiteralPath $Scratch
try {
    $utf8 = New-Object Text.UTF8Encoding($false)
    $logs = Join-Path $Scratch 'logs'
    $empty = Join-Path $Scratch 'empty-feed'
    $packages = Join-Path $Scratch 'nuget-packages'
    [void][IO.Directory]::CreateDirectory($logs)
    [void][IO.Directory]::CreateDirectory($empty)
    $nuget = Join-Path $Scratch 'NuGet.Config'
    [IO.File]::WriteAllText($nuget, '<configuration><packageSources><clear/></packageSources><auditSources><clear/></auditSources><fallbackPackageFolders><clear/></fallbackPackageFolders></configuration>', $utf8)
    $stageLedger = Join-Path $Scratch 'stages.jsonl'
    $common = @('--disable-build-servers', '-m:1', '-v:normal', '-p:UseSharedCompilation=false', '-p:NuGetAudit=false',
        "-p:RestoreConfigFile=$nuget", "-p:RestoreSources=$empty", "-p:RestorePackagesPath=$packages",
        '-p:RestoreAdditionalProjectSources=', '-p:RestoreFallbackFolders=', '-p:RestoreAdditionalProjectFallbackFolders=')
    $example = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../examples/RoundHooksPlugin'))
    $roundSource = Join-Path $example 'RoundHooksPlugin.cs'
    $roundManifest = Join-Path $example 'plugin.json'

    function Invoke-Stage([string]$Label, [string[]]$Arguments, [string]$ErrorText = '') {
        $prior = $ErrorActionPreference
        $argv = @($Arguments + $common)
        $started = [DateTime]::UtcNow.ToString('o')
        Assert-Providers
        try {
            $ErrorActionPreference = 'Continue'
            $output = @(& $Dotnet @argv 2>&1 | ForEach-Object { "$_" })
            $code = $LASTEXITCODE
        } finally {
            $ErrorActionPreference = $prior
        }
        $log = Join-Path $logs "$Label.log"
        [IO.File]::WriteAllLines($log, [string[]]$output, $utf8)
        $row = [ordered]@{
            label = $Label; executable = $Dotnet; executable_sha256 = $DotnetSha256
            cwd = $Scratch; argv = $argv; started_utc = $started; ended_utc = [DateTime]::UtcNow.ToString('o')
            exit = $code; expectation = $ErrorText; combined_log = $log; combined_sha256 = (Pin $log)
        }
        [IO.File]::AppendAllText($stageLedger, (($row | ConvertTo-Json -Compress -Depth 3) + [Environment]::NewLine), $utf8)
        Assert-Providers
        if (@($output | Where-Object { $_ -clike '*MANIFEST_CTOR_EXECUTION_FORBIDDEN*' }).Count -ne 0) {
            throw "$Label executed the constructor sentinel."
        }
        if ($ErrorText -eq '') {
            if ($code -ne 0) { throw "$Label exited $code. See the saved build log." }
        } elseif ($code -eq 0 -or -not (($output -join [Environment]::NewLine) -clike "*$ErrorText*")) {
            throw "$Label did not fail for the expected reason '$ErrorText' (exit $code)."
        }
    }

    function Escape([string]$Value) { return [Security.SecurityElement]::Escape($Value) }

    function New-Fixture([string]$Name, [string]$AssemblyName, [string]$Id, [string]$Body,
        [string]$Extra = '', [string]$Enable = 'true', [switch]$ReferenceOnly, [switch]$NoSdk) {
        $dir = Join-Path $Scratch $Name
        [void][IO.Directory]::CreateDirectory($dir)
        $project = Join-Path $dir 'Fixture.csproj'
        $sdk = if (-not $NoSdk) { '<ItemGroup><Reference Include="SLForge.SDK" HintPath="' + (Escape $SdkAssembly) + '"/></ItemGroup>' } else { '' }
        $import = if (-not $ReferenceOnly) { '<Import Project="' + (Escape $InstalledTargets) + '"/>' } else { '' }
        $template = @'
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
    <AssemblyName>@ASSEMBLY@</AssemblyName>
    <SLForgeGeneratePluginManifest>@ENABLED@</SLForgeGeneratePluginManifest>
    <SLForgePluginId>@ID@</SLForgePluginId>
  </PropertyGroup>
  @SDK@
  @EXTRA@
  @IMPORT@
</Project>
'@
        $projectSource = $template.Replace('@ASSEMBLY@', (Escape $AssemblyName)).Replace('@ENABLED@', (Escape $Enable))
        $projectSource = $projectSource.Replace('@ID@', (Escape $Id)).Replace('@SDK@', $sdk).Replace('@EXTRA@', $Extra).Replace('@IMPORT@', $import)
        [IO.File]::WriteAllText($project, $projectSource, $utf8)
        if ($Body) { [IO.File]::WriteAllText((Join-Path $dir 'Fixture.cs'), $Body, $utf8) }
        return $project
    }

    function Build-Args([string]$Project) { return @('build', $Project, '-c', 'Release', '--no-restore') }
    function Output-Dir([string]$Project) { return (Join-Path (Split-Path -Parent $Project) 'bin/Release/net10.0') }
    function Manifest-Of([string]$Dir) { return (Join-Path $Dir 'plugin.json') }
    function Pin([string]$File) { return ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash) }
    function Check([string]$Dir, [string]$Assembly, [string]$Type, [string]$Id, [int]$DepCount = 0, [int]$SharedCount = 0) {
        $file = Manifest-Of $Dir
        $row = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
        if ($row.entryAssembly -cne $Assembly -or $row.entryType -cne $Type -or $row.id -cne $Id -or
            $row.apiVersion -ne 2 -or $null -eq $row.dependencies -or $null -eq $row.sharedAssemblies -or
            $row.dependencies.Count -ne $DepCount -or $row.sharedAssemblies.Count -ne $SharedCount -or
            -not (Test-Path -LiteralPath (Join-Path $Dir $row.entryAssembly) -PathType Leaf)) {
            throw "Unexpected manifest or missing DLL in $Dir."
        }
    }

    $round = New-Fixture 'round' 'RoundHooksPlugin' 'example.roundhooks' ''
    $roundDir = Split-Path -Parent $round
    [IO.File]::Copy($roundSource, (Join-Path $roundDir 'RoundHooksPlugin.cs'))
    Invoke-Stage 'round-restore' @('restore', $round, '--configfile', $nuget)
    Invoke-Stage 'round-build' (Build-Args $round)
    $out = Output-Dir $round
    Check $out 'RoundHooksPlugin.dll' 'RoundHooksPlugin' 'example.roundhooks'
    $builtManifest = Manifest-Of $out
    $firstPin = Pin $builtManifest
    $firstStamp = [IO.File]::GetLastWriteTimeUtc($builtManifest)
    Invoke-Stage 'round-incremental' (Build-Args $round)
    if ((Pin $builtManifest) -cne $firstPin -or [IO.File]::GetLastWriteTimeUtc($builtManifest) -ne $firstStamp) {
        throw 'An unchanged incremental build rewrote plugin.json.'
    }
    $publish = Join-Path $Scratch 'round-publish'
    $publishArgs = @('publish', $round, '-c', 'Release', '--no-restore', '-o', $publish)
    Invoke-Stage 'round-publish' $publishArgs
    Check $publish 'RoundHooksPlugin.dll' 'RoundHooksPlugin' 'example.roundhooks'
    $publishManifest = Manifest-Of $publish
    $pubStamp = [IO.File]::GetLastWriteTimeUtc($publishManifest)
    Invoke-Stage 'round-publish-no-build' ($publishArgs + @('--no-build'))
    if ((Pin $publishManifest) -cne $firstPin -or [IO.File]::GetLastWriteTimeUtc($publishManifest) -ne $pubStamp) {
        throw 'An unchanged publish rewrote or changed plugin.json.'
    }
    [IO.File]::WriteAllText((Join-Path $roundDir 'RoundHooksPlugin.cs'),
        [IO.File]::ReadAllText($roundSource).Replace('RoundHooksPlugin', 'RenamedEntry'), $utf8)
    Invoke-Stage 'renamed-build-and-publish' ($publishArgs + @('-p:AssemblyName=RenamedPlugin'))
    Check $out 'RenamedPlugin.dll' 'RenamedEntry' 'example.roundhooks'
    Check $publish 'RenamedPlugin.dll' 'RenamedEntry' 'example.roundhooks'
    if (Test-Path -LiteralPath (Manifest-Of $roundDir)) { throw 'Generation wrote into the source directory.' }
    $install = Join-Path $Scratch 'install/example.roundhooks'
    [void][IO.Directory]::CreateDirectory($install)
    foreach ($leaf in @('RenamedPlugin.dll', 'plugin.json')) {
        [IO.File]::Copy((Join-Path $publish $leaf), (Join-Path $install $leaf))
    }
    if (((Get-ChildItem -LiteralPath $install -Name | Sort-Object) -join ',') -cne 'plugin.json,RenamedPlugin.dll') {
        throw 'The minimal install layout includes unexpected files.'
    }
    Check $install 'RenamedPlugin.dll' 'RenamedEntry' 'example.roundhooks'

    $alt = @'
using SLForge.SDK.Plugin;
public sealed class Alternate : Plugin
{
    public override void OnEnabled() => throw new System.Exception("fixture must never execute");
    public override void OnDisabled() { }
}
'@
    $manual = New-Fixture 'manual' 'RoundHooksPlugin' '' $alt '<PropertyGroup><SLForgePluginEntryType>IgnoreThisOption</SLForgePluginEntryType></PropertyGroup>'
    $manualDir = Split-Path -Parent $manual
    $manualSource = Manifest-Of $manualDir
    $manualOutput = Manifest-Of (Output-Dir $manual)
    [IO.File]::Copy($roundSource, (Join-Path $manualDir 'RoundHooksPlugin.cs'))
    [IO.File]::Copy($roundManifest, $manualSource)
    $manualPin = Pin $manualSource
    Invoke-Stage 'manual-restore' @('restore', $manual, '--configfile', $nuget)
    Invoke-Stage 'manual-build' (Build-Args $manual)
    $manualPublish = Join-Path $Scratch 'manual-publish'
    Invoke-Stage 'manual-publish' @('publish', $manual, '-c', 'Release', '--no-restore', '-o', $manualPublish)
    if ((Pin $manualSource) -cne $manualPin -or (Pin $manualOutput) -cne $manualPin -or
        (Pin (Manifest-Of $manualPublish)) -cne $manualPin) { throw 'The explicit manifest was changed.' }
    Invoke-Stage 'manual-wrong-assembly' ((Build-Args $manual) + @('-p:AssemblyName=WrongForManual')) 'entryAssembly must equal the emitted TargetFileName'
    if ((Pin $manualSource) -cne $manualPin -or (Pin $manualOutput) -cne $manualPin) {
        throw 'A wrong manual manifest was repaired or overwritten.'
    }
    [IO.File]::WriteAllText($manualSource, [IO.File]::ReadAllText($roundManifest).Replace('"RoundHooksPlugin"', '"Alternate"'), $utf8)
    Invoke-Stage 'edit-source-refresh-previous-copy' (Build-Args $manual)
    if ((Pin $manualOutput) -cne (Pin $manualSource)) { throw 'Edited source did not refresh its own staged copy.' }
    [IO.File]::WriteAllText($manualOutput, [IO.File]::ReadAllText($manualOutput).Replace('example.roundhooks', 'example.unowned'), $utf8)
    $unownedPin = Pin $manualOutput
    Invoke-Stage 'unowned-output-conflict' (Build-Args $manual) 'It was not overwritten'
    if ((Pin $manualOutput) -cne $unownedPin) { throw 'An unowned manual output was overwritten.' }

    $base = New-Fixture 'base' 'InheritedBase' '' @'
namespace Fixtures;
public sealed class Config { }
public abstract class Parent<T> : SLForge.SDK.Plugin.Plugin<T> where T : class, new()
{
    protected override void OnPluginEnabled() => throw new System.Exception("fixture must never execute");
}
'@ -ReferenceOnly
    $fake = New-Fixture 'fake' 'ForeignAssembly' '' @'
namespace SLForge.SDK.Plugin;
public abstract class Plugin { }
'@ -ReferenceOnly -NoSdk
    $refs = '<ItemGroup><ProjectReference Include="' + (Escape $base) + '"/><ProjectReference Include="' + (Escape $fake) + '" Aliases="collision"/></ItemGroup>'
    $shapeCode = @'
extern alias collision;
using Fixtures;
namespace Named;
public sealed class Winner : Parent<Config>
{
    public override void OnDisabled() { }
}
public sealed class Open<T> : Parent<Config>
{
    public override void OnDisabled() { }
}
public sealed class NotParameterless : Parent<Config>
{
    public NotParameterless(int x) { }
    public override void OnDisabled() { }
}
internal sealed class Hidden : Parent<Config>
{
    public Hidden() { }
    public override void OnDisabled() { }
}
public abstract class AbstractCandidate : Parent<Config> { }
public sealed class WrongScope : collision::SLForge.SDK.Plugin.Plugin { }
'@
    $shape = New-Fixture 'shape' 'NamedContent' 'example.named' $shapeCode ($refs + '<ItemGroup><SLForgePluginDependency Include="example.base"/><SLForgePluginSharedAssembly Include="Contract.dll"/></ItemGroup>')
    Invoke-Stage 'shape-restore' @('restore', $shape, '--configfile', $nuget)
    Invoke-Stage 'shape-build' (Build-Args $shape)
    Check (Output-Dir $shape) 'NamedContent.dll' 'Named.Winner' 'example.named' 1 1
    $shapeManifest = Manifest-Of (Output-Dir $shape)
    $shapePin = Pin $shapeManifest
    Invoke-Stage 'wrong-scope-override' ((Build-Args $shape) + @('-p:SLForgePluginEntryType=Named.WrongScope')) 'not an eligible concrete'
    if ((Pin $shapeManifest) -cne $shapePin) { throw 'An invalid override changed the generated manifest.' }
    [IO.File]::WriteAllText((Join-Path (Split-Path -Parent $shape) 'Another.cs'),
        'namespace Named; public sealed class Another : Fixtures.Parent<Fixtures.Config> { public override void OnDisabled() { } }', $utf8)
    Invoke-Stage 'multiple-entries' (Build-Args $shape) 'Multiple eligible SLForge plugin entry types'
    Invoke-Stage 'explicit-entry' ((Build-Args $shape) + @('-p:SLForgePluginEntryType=Named.Another'))
    Check (Output-Dir $shape) 'NamedContent.dll' 'Named.Another' 'example.named' 1 1

    foreach ($case in @('disabled', 'no-entry', 'missing-id', 'duplicate-dependency', 'duplicate-shared')) {
        $id = if ($case -eq 'missing-id') { '' } else { 'example.fixture' }
        $code = if ($case -eq 'no-entry') { 'public sealed class Irrelevant { }' } else { $alt }
        $items = switch ($case) {
            'duplicate-dependency' { '<ItemGroup><SLForgePluginDependency Include="service.base;service.base"/></ItemGroup>' }
            'duplicate-shared' { '<ItemGroup><SLForgePluginSharedAssembly Include="Contract.dll;contract.DLL"/></ItemGroup>' }
            default { '' }
        }
        $flag = if ($case -eq 'disabled') { '' } else { 'true' }
        $proj = New-Fixture $case 'Fixture' $id $code $items $flag
        Invoke-Stage "$case-restore" @('restore', $proj, '--configfile', $nuget)
        $reason = switch ($case) {
            'no-entry' { 'No eligible public SLForge plugin entry type' }
            'missing-id' { 'An explicit valid plugin ID is required' }
            'duplicate-dependency' { 'Invalid, duplicate or self-referencing plugin dependencies' }
            'duplicate-shared' { 'Invalid or duplicate sharedAssemblies' }
            default { '' }
        }
        Invoke-Stage "$case-build" (Build-Args $proj) $reason
        if (Test-Path -LiteralPath (Manifest-Of (Output-Dir $proj))) { throw "$case produced an unexpected manifest." }
    }

    function Claim-For([string]$Project, [string]$Manifest) {
        $state = Join-Path (Split-Path -Parent $Project) 'obj/Release/net10.0/slforge-manifest'
        $claims = @(Get-ChildItem -LiteralPath $state -File -Filter '*.json' | Where-Object {
            $claim = Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json
            $claim.destination -ieq $Manifest -and $claim.kind -ceq 'generated' -and $claim.sha256 -ceq (Pin $Manifest)
        })
        if ($claims.Count -ne 1) { throw 'Expected one exact task-owned output receipt.' }
        return $claims[0].FullName
    }

    $roundClaim = Claim-For $round $builtManifest
    $roundClaimPin = Pin $roundClaim
    [IO.File]::WriteAllText($builtManifest,
        [IO.File]::ReadAllText($builtManifest).Replace('example.roundhooks', 'example.editedoutput'), $utf8)
    $changedOutputPin = Pin $builtManifest
    Invoke-Stage 'generated-output-content-drift' ((Build-Args $round) + @('-p:AssemblyName=AfterExternalEdit')) 'entryAssembly must equal the emitted TargetFileName'
    if ((Pin $builtManifest) -cne $changedOutputPin -or (Pin $roundClaim) -cne $roundClaimPin) {
        throw 'A content-drifted output or its receipt was overwritten.'
    }

    $ctor = New-Fixture 'ctor' 'CtorSentinel' 'example.ctor' @'
using SLForge.SDK.Plugin;
namespace Witness;
public sealed class CtorSentinel : Plugin
{
    public CtorSentinel() => throw new System.InvalidOperationException("MANIFEST_CTOR_EXECUTION_FORBIDDEN");
    public override void OnEnabled() { }
    public override void OnDisabled() { }
}
'@
    Invoke-Stage 'ctor-restore' @('restore', $ctor, '--configfile', $nuget)
    Invoke-Stage 'ctor-build-metadata-only' (Build-Args $ctor)
    $ctorOut = Output-Dir $ctor
    Check $ctorOut 'CtorSentinel.dll' 'Witness.CtorSentinel' 'example.ctor'
    $ctorManifest = Manifest-Of $ctorOut
    $ctorManifestPin = Pin $ctorManifest
    $ctorClaim = Claim-For $ctor $ctorManifest
    $originalClaimPin = Pin $ctorClaim
    [IO.File]::WriteAllText($ctorClaim, [IO.File]::ReadAllText($ctorClaim).Replace($ctorManifestPin, ('0' * 64)), $utf8)
    $changedClaimPin = Pin $ctorClaim
    if ($changedClaimPin -ceq $originalClaimPin) { throw 'The receipt drift fixture did not change the receipt.' }
    Invoke-Stage 'generated-output-receipt-drift' ((Build-Args $ctor) + @('-p:AssemblyName=AfterReceiptDrift')) 'entryAssembly must equal the emitted TargetFileName'
    if ((Pin $ctorManifest) -cne $ctorManifestPin -or (Pin $ctorClaim) -cne $changedClaimPin) {
        throw 'A receipt-drifted output or its receipt was overwritten.'
    }
    Assert-Providers
    'SLFORGE_MANIFEST_TOOLING_MATRIX_OK=1'
} finally {
    Pop-Location
}
