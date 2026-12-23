param([Parameter(Mandatory = $true)][string]$Nethost)
# Managed DX round trip: six scenarios, using six manifests.
$ErrorActionPreference = 'Stop'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_TEST_FULL_GREENFIELD', 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_PUBLIC_API_FIXTURE',
    'SLRUSTED_STRICT_FIXTURES', 'CARGO_TARGET_DIR') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    if ([IO.Path]::GetFileName($env:SLFORGE_NETHOST) -ine 'nethost.dll') {
        throw 'Pass Microsoft.NETCore.App.Host.win-x64 native nethost.dll, not hostfxr.dll.'
    }
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    if (!$env:CARGO_TARGET_DIR) {
        $env:CARGO_TARGET_DIR = (Resolve-Path -LiteralPath 'D:\SLRusted-build-cache\target').Path
    }
    foreach ($project in 'slforge/greenfield/SLForge.Host.Game', 'slforge/tests/FixturePlugin') {
        dotnet build $project -c Release --nologo --no-restore
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll').Path
    $env:SLFORGE_TEST_FULL_GREENFIELD = "1"
    $env:SLFORGE_PUBLIC_API_FIXTURE = Join-Path $env:CARGO_TARGET_DIR "slforge-public-api/$([guid]::NewGuid())"
    $plugins = [ordered]@{
        'welcome-plugin' = 'WelcomePlugin'
        'damage-modifier' = 'DamageModifier'
        'medical-injector' = 'MedicalInjectorPlugin'
        'bleeding' = 'BleedingPlugin'
        'admin-commands' = 'AdminCommands'
        'world-interaction' = 'WorldInteraction'
    }
    foreach ($plugin in $plugins.GetEnumerator()) {
        $dir = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE "plugins/$($plugin.Key)"
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        Copy-Item 'slforge/tests/FixturePlugin/bin/Release/net10.0/FixturePlugin.dll' $dir
        $manifest = @{id=$plugin.Key; entryAssembly='FixturePlugin.dll'; entryType=$plugin.Value; apiVersion=2}
        [IO.File]::WriteAllText((Join-Path $dir 'plugin.json'), ($manifest | ConvertTo-Json -Compress))
    }
    # Keep stderr out of the PS pipeline (PS 5.1 wraps stderr as NativeCommandError).
    $output = cargo test --locked --offline --jobs 2 -p slrusted --bin slrusted -- --ignored --exact slforge::tests::public_api::managed_public_api_round_trip --nocapture
    $exitCode = $LASTEXITCODE
    $output | Write-Output
    if ($exitCode -or !($output -match 'SLFORGE_DX_MANAGED_VERIFIED=6')) {
        throw 'Six public plugin scenarios did not finish (a zero-test run is not success).'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
    Pop-Location
}
