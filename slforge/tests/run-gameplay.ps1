param([Parameter(Mandatory = $true)][string]$Nethost)
# PS 5.1 turns native stderr into terminating errors under 'Stop'; rely on explicit LASTEXITCODE checks.
$ErrorActionPreference = 'Continue'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_GAMEPLAY_FIXTURE', 'SLFORGE_CUSTOMITEMS_FIXTURE', 'SLRUSTED_STRICT_FIXTURES') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    foreach ($project in 'slforge/SLForge.InProcess', 'slforge/tests/FixturePlugin', 'slforge/tests/CustomItemsFixture') {
        dotnet build $project -c Release --nologo
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0/SLForge.InProcess.dll').Path
    $env:SLFORGE_GAMEPLAY_FIXTURE = Join-Path (Get-Location) "target/slforge-gameplay/$([guid]::NewGuid())"
    $plugin = Join-Path $env:SLFORGE_GAMEPLAY_FIXTURE 'plugins/roundtrip'
    New-Item -ItemType Directory -Force -Path $plugin | Out-Null
    Copy-Item 'slforge/tests/FixturePlugin/bin/Release/net8.0/FixturePlugin.dll' $plugin
    [IO.File]::WriteAllText((Join-Path $plugin 'plugin.json'), '{"id":"roundtrip","entryAssembly":"FixturePlugin.dll","entryType":"RoundTrip","apiVersion":1}')
    cargo test --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact slforge::tests::managed_gameplay_round_trip --nocapture
    if ($LASTEXITCODE -or !(Test-Path (Join-Path $env:SLFORGE_GAMEPLAY_FIXTURE 'data/roundtrip/verified'))) {
        throw 'SLForge gameplay round trip did not finish'
    }
    $env:SLFORGE_CUSTOMITEMS_FIXTURE = Join-Path (Get-Location) "target/slforge-customitems/$([guid]::NewGuid())"
    $customPlugin = Join-Path $env:SLFORGE_CUSTOMITEMS_FIXTURE 'plugins/custom-items-fixture'
    New-Item -ItemType Directory -Force -Path $customPlugin | Out-Null
    Copy-Item 'slforge/tests/CustomItemsFixture/bin/Release/net8.0/CustomItemsFixture.dll' $customPlugin
    [IO.File]::WriteAllText((Join-Path $customPlugin 'plugin.json'), '{"id":"custom-items-fixture","entryAssembly":"CustomItemsFixture.dll","entryType":"CustomItemsFixture","apiVersion":1}')
    cargo test --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact slforge::tests::managed_custom_items_round_trip --nocapture
    if ($LASTEXITCODE -or !(Test-Path (Join-Path $env:SLFORGE_CUSTOMITEMS_FIXTURE 'data/custom-items-fixture/ci-log.txt'))) {
        throw 'SLForge custom items round trip did not finish'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
    Pop-Location
}
