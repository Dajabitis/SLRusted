$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location $root
try {
    dotnet build slforge/SLForge.Host/SLForge.Host.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Host build failed' }
    dotnet build slforge/tests/FixturePlugin/FixturePlugin.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Fixture build failed' }
    $fixture = Join-Path $root 'target/slforge-integration/plugins/fixture'
    New-Item -ItemType Directory -Path $fixture -Force | Out-Null
    Copy-Item 'slforge/tests/FixturePlugin/bin/Release/net8.0/FixturePlugin.dll' (Join-Path $fixture 'FixturePlugin.dll') -Force
    [IO.File]::WriteAllText((Join-Path $fixture 'plugin.json'), '{"id":"fixture","entryAssembly":"FixturePlugin.dll","entryType":"Fixture","apiVersion":1}')
    $log = Join-Path $root 'target/slforge-integration/lifecycle.log'
    [IO.File]::WriteAllText($log, '')
    $env:SLFORGE_TEST_HOST = (Resolve-Path 'slforge/SLForge.Host/bin/Release/net8.0/SLForge.Host.dll').Path
    $env:SLFORGE_TEST_PLUGIN = $fixture
    $env:SLFORGE_TEST_LOG = $log
    cargo test -p slforge-bridge -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Bridge integration tests failed' }
    cargo test -p sl-game --test ra_commands_more managed_plugin_changes_real_session_damage -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Gameplay integration test failed' }
} catch {
    Write-Error -ErrorRecord $_ -ErrorAction Continue
    exit 1
} finally {
    Pop-Location
}
