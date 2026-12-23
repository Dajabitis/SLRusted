param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data,
    [switch]$StationaryPuddle
)
# Embedded CoreCLR/Session fixture only. No sockets, server, client, or external restore.
$ErrorActionPreference = 'Stop'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_TEST_FULL_GREENFIELD', 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_PUBLIC_API_FIXTURE',
    'SLRUSTED_TEST_DATA', 'SLRUSTED_STRICT_FIXTURES', 'DOTNET_CLI_TELEMETRY_OPTOUT',
    'DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE', 'DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER',
    'SLFORGE_LIGHT_CAPABILITY_ONLY', 'SLFORGE_DAMAGE_MATRIX', 'SLFORGE_DX_BENCH', 'SLFORGE_BENCH') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
try {
    if (!$env:CARGO_TARGET_DIR) { throw 'Set the existing shared CARGO_TARGET_DIR first' }
    $target = (Resolve-Path -LiteralPath $env:CARGO_TARGET_DIR).Path
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    if ([IO.Path]::GetFileName($env:SLFORGE_NETHOST) -ine 'nethost.dll') {
        throw 'Pass Microsoft.NETCore.App.Host.win-x64 native nethost.dll'
    }
    $env:SLRUSTED_TEST_DATA = (Resolve-Path -LiteralPath $Data).Path
    foreach ($file in 'schema/schema.json','world/identities.json','world/mapgen.json','world/roles.json','world/items.json') {
        if (!(Test-Path -LiteralPath (Join-Path $env:SLRUSTED_TEST_DATA $file) -PathType Leaf)) {
            throw "Missing $file"
        }
    }

    $env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
    $env:DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE = '1'
    $env:DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER = '1'
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    $fixtureKind = if ($StationaryPuddle) { 'stationary-puddle-fixture' } else { 'managed-fire-light-fixture' }
    $env:SLFORGE_PUBLIC_API_FIXTURE = Join-Path $target "$fixtureKind/$([guid]::NewGuid())"
    $local = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE 'empty-local-feed'
    New-Item -ItemType Directory -Force -Path $local | Out-Null
    $projects = @('slforge/greenfield/SLForge.Host.Game', 'slforge/examples/FireLightPlugin', 'slforge/tests/FireLightProbe')
    if (!$StationaryPuddle) { $projects += 'slforge/tests/SLForge.SDK.Tests' }
    foreach ($project in $projects) {
        dotnet restore $project --source $local -p:NuGetAudit=false --disable-parallel --nologo
        if ($LASTEXITCODE) { throw "Local restore failed for $project" }
        dotnet build $project --no-restore -c Release --nologo -m:2 -nodeReuse:false -p:UseSharedCompilation=false
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll').Path
    $env:SLFORGE_TEST_FULL_GREENFIELD = "1"
    $env:SLFORGE_LIGHT_CAPABILITY_ONLY = '1'
    $env:SLFORGE_DAMAGE_MATRIX = '0'
    $env:SLFORGE_DX_BENCH = '0'
    $env:SLFORGE_BENCH = '0'
    if ($StationaryPuddle) {
        $entries = [ordered]@{'stationary-puddle-probe'='StationaryPuddleLightProbe'; 'fire-light-control'='FireLightControl'}
        $name = 'slforge::tests::public_api::light_fixture::stationary_puddle::source_stationary_puddle_round_trip'
        $marker = '^SLFORGE_STATIONARY_PUDDLE_LIGHT_VERIFIED=1$'
    } else {
        $capability = dotnet slforge/tests/SLForge.SDK.Tests/bin/Release/net10.0/SLForge.SDK.Tests.dll
        $capabilityExit = $LASTEXITCODE
        $capability | Write-Output
        if ($capabilityExit -or !($capability -match '^PASS: [0-9]+ private point-light capability assertions$')) {
            throw 'Focused optional-absence assertion did not pass'
        }
        $entries = [ordered]@{'fire-light-probe'='FireLightProbe'; 'fire-light-control'='FireLightControl'}
        $name = 'slforge::tests::public_api::light_fixture::private_point_light_managed_round_trip'
        $marker = '^SLFORGE_MANAGED_PRIVATE_POINT_LIGHT_VERIFIED=1$'
    }
    foreach ($id in $entries.Keys) {
        $plugin = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE "plugins/$id"
        New-Item -ItemType Directory -Path $plugin | Out-Null
        Copy-Item -LiteralPath 'slforge/tests/FireLightProbe/bin/Release/net10.0/FireLightProbe.dll' -Destination $plugin
        $manifest = @{id=$id; entryAssembly='FireLightProbe.dll'; entryType=$entries[$id]; apiVersion=2} | ConvertTo-Json -Compress
        $manifestName = if ($id -eq 'stationary-puddle-probe') { 'plugin.pending.json' } else { 'plugin.json' }
        [IO.File]::WriteAllText((Join-Path $plugin $manifestName), $manifest)
    }
    Write-Output "Managed fixture: $env:SLFORGE_PUBLIC_API_FIXTURE"
    $output = cargo test --offline --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact $name --test-threads 1 --nocapture
    $code = $LASTEXITCODE
    $output | Write-Output
    if ($code -or !($output -match $marker) -or
        !($output -match '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Real private point-light lifecycle checks failed or the exact test did not run'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
