param([Parameter(Mandatory = $true)][string]$Nethost)
# PS 5.1 turns native stderr into terminating errors under 'Stop'; rely on explicit LASTEXITCODE checks.
$ErrorActionPreference = 'Continue'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$previousDir = $env:SLFORGE_INPROCESS_DIR
$previousNethost = $env:SLFORGE_NETHOST
$previousPlugin = $env:SLFORGE_INPROCESS_PLUGIN
$previousLog = $env:SLFORGE_TEST_LOG
$previousLegacyDir = $env:SLFORGE_LEGACY_DIR
$previousStrict = $env:SLRUSTED_STRICT_FIXTURES
$previousThread = $env:SLFORGE_TEST_THREAD
$previousEventApi = $env:SLFORGE_TEST_EVENT_GAME_API
Push-Location $root
try {
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    $env:SLFORGE_TEST_THREAD = '1'
    $env:SLFORGE_TEST_EVENT_GAME_API = '1'
    cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- --game-tables-check
    if ($LASTEXITCODE -ne 0) { throw 'Generated ABI tables are stale; regenerate with slforge-export --game-tables' }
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
    dotnet build slforge/tests/LegacyAbiFixture/LegacyAbiFixture.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Legacy ABI fixture build failed' }
    $env:SLFORGE_LEGACY_DIR = (Resolve-Path 'slforge/tests/LegacyAbiFixture/bin/Release/net8.0').Path
    cargo test -p slforge-inprocess --lib -- production::tests::legacy_managed_abi_is_rejected_before_dispatch_setup --exact --ignored
    if ($LASTEXITCODE -ne 0) { throw 'Legacy ABI rejection test failed' }
    cargo test -p slforge-inprocess -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'In-process test failed' }
    $logText = Get-Content $env:SLFORGE_TEST_LOG -Raw
    foreach ($marker in 'enabled', 'service-thread-rejected', 'game-thread-rejected', 'event-game-api-unavailable') {
        if ($logText -notmatch [regex]::Escape($marker)) { throw "Lifecycle log is missing marker: $marker" }
    }
    cargo run --release -p slforge-inprocess --bin ffi-bench -- $env:SLFORGE_NETHOST $env:SLFORGE_INPROCESS_DIR
    if ($LASTEXITCODE -ne 0) { throw 'FFI benchmark failed' }
} finally {
    $env:SLFORGE_INPROCESS_DIR = $previousDir
    $env:SLFORGE_NETHOST = $previousNethost
    $env:SLFORGE_INPROCESS_PLUGIN = $previousPlugin
    $env:SLFORGE_TEST_LOG = $previousLog
    $env:SLFORGE_LEGACY_DIR = $previousLegacyDir
    $env:SLRUSTED_STRICT_FIXTURES = $previousStrict
    $env:SLFORGE_TEST_THREAD = $previousThread
    $env:SLFORGE_TEST_EVENT_GAME_API = $previousEventApi
    Pop-Location
}
