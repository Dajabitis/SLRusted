param([Parameter(Mandatory = $true)][string]$Nethost)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$previousDir = $env:SLFORGE_INPROCESS_DIR
$previousNethost = $env:SLFORGE_NETHOST
$previousPlugin = $env:SLFORGE_INPROCESS_PLUGIN
$previousLog = $env:SLFORGE_TEST_LOG
Push-Location $root
try {
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    dotnet build slforge/SLForge.InProcess/SLForge.InProcess.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Managed component build failed' }
    $env:SLFORGE_INPROCESS_DIR = (Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0').Path
    dotnet build slforge/tests/FixturePlugin/FixturePlugin.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Managed fixture build failed' }
    $env:SLFORGE_INPROCESS_PLUGIN = Join-Path $root 'target/slforge-inprocess-fixture/plugin'
    New-Item -ItemType Directory -Force -Path $env:SLFORGE_INPROCESS_PLUGIN | Out-Null
    Copy-Item 'slforge/tests/FixturePlugin/bin/Release/net8.0/FixturePlugin.dll' $env:SLFORGE_INPROCESS_PLUGIN -Force
    [IO.File]::WriteAllText((Join-Path $env:SLFORGE_INPROCESS_PLUGIN 'plugin.json'), '{"id":"fixture","entryAssembly":"FixturePlugin.dll","entryType":"Fixture","apiVersion":1}')
    $env:SLFORGE_TEST_LOG = Join-Path $root 'target/slforge-inprocess-fixture/lifecycle.log'
    cargo test -p slforge-inprocess -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'In-process test failed' }
    cargo run --release -p slforge-inprocess --bin ffi-bench -- $env:SLFORGE_NETHOST $env:SLFORGE_INPROCESS_DIR
    if ($LASTEXITCODE -ne 0) { throw 'FFI benchmark failed' }
} finally {
    $env:SLFORGE_INPROCESS_DIR = $previousDir
    $env:SLFORGE_NETHOST = $previousNethost
    $env:SLFORGE_INPROCESS_PLUGIN = $previousPlugin
    $env:SLFORGE_TEST_LOG = $previousLog
    Pop-Location
}
