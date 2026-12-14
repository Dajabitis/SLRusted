param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$OutputDir,
    [Parameter(Mandatory = $true)][string]$LegacySdk
)
# Existing unrebuilt legacy wrapper is an explicit input and is never overwritten.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$nethostPath = (Resolve-Path -LiteralPath $Nethost).Path
$legacy = (Resolve-Path -LiteralPath $LegacySdk).Path
if (-not $env:CARGO_TARGET_DIR) { throw 'Set the existing shared CARGO_TARGET_DIR explicitly' }
$target = (Resolve-Path -LiteralPath $env:CARGO_TARGET_DIR).Path
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$out = (Resolve-Path -LiteralPath $OutputDir).Path
$strict = Join-Path $out 'strict'
$run = Join-Path $out ('real-' + [Guid]::NewGuid().ToString('N'))
$plugin = Join-Path $run 'plugin'
New-Item -ItemType Directory -Path $run, $plugin | Out-Null
$names = @('SLFORGE_NEGOTIATION_MANAGED','SLFORGE_NEGOTIATION_NETHOST','SLFORGE_NEGOTIATION_PLUGIN','SLFORGE_NEGOTIATION_FIXTURE_LOG','SLFORGE_NEGOTIATION_WRONG_HASH_FILE','StrictMethodsSdk','WireShapesSdk')
$previous = @{}
foreach ($name in $names) { $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process') }
Push-Location $root
try {
    cargo run --offline --locked --jobs 2 -p slforge-modules --bin slforge-export -- --contract-v1 slforge/tests/negotiated-fixtures/methods.json $strict slforge/SLForge.SDK/SLForge.SDK.csproj
    if ($LASTEXITCODE -ne 0) { throw 'Strict wrapper generation failed' }
    $env:StrictMethodsSdk = Join-Path $strict 'bin/Release/net8.0/SLForge.Fixture.StrictMethods.dll'
    $env:WireShapesSdk = $legacy
    dotnet build slforge/tests/negotiated-fixtures/NegotiatedFixture.csproj -c Release --nologo '-p:NuGetAudit=false'
    if ($LASTEXITCODE -ne 0) { throw 'Managed fixture build failed' }
    $fixture = 'slforge/tests/negotiated-fixtures/bin/Release/net8.0/SLForge.SDK.Tests.dll'
    Copy-Item -LiteralPath $fixture,$env:StrictMethodsSdk,$legacy -Destination $plugin
    [IO.File]::WriteAllText((Join-Path $plugin 'plugin.json'), '{"id":"negotiation","entryAssembly":"SLForge.SDK.Tests.dll","entryType":"LifecycleProbe","apiVersion":1}')
    $env:SLFORGE_NEGOTIATION_MANAGED = (Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0').Path
    $env:SLFORGE_NEGOTIATION_NETHOST = $nethostPath
    $env:SLFORGE_NEGOTIATION_PLUGIN = $plugin
    $env:SLFORGE_NEGOTIATION_FIXTURE_LOG = Join-Path $run 'fixture.log'
    $env:SLFORGE_NEGOTIATION_WRONG_HASH_FILE = Join-Path $run 'reordered.sha256'
    Write-Output "Managed fixture: $run"
    Write-Output "Shared Cargo target: $target"
    cargo test --offline --locked --jobs 2 -p slrusted --bin slrusted slforge::tests::real_managed_v1_callbacks_and_plugin_lifecycle -- --exact --ignored --test-threads 1 --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Embedded CoreCLR V1 fixture failed' }
    Get-Content -LiteralPath $env:SLFORGE_NEGOTIATION_FIXTURE_LOG
} finally {
    foreach ($name in $names) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
