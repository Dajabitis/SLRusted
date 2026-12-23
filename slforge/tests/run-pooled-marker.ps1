param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data
)
# Embedded CoreCLR/Session fixture only. No sockets, server, client, or external restore.
$ErrorActionPreference = 'Stop'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_TEST_FULL_GREENFIELD', 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_PUBLIC_API_FIXTURE',
    'SLRUSTED_TEST_DATA', 'SLRUSTED_STRICT_FIXTURES', 'DOTNET_CLI_TELEMETRY_OPTOUT',
    'DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE', 'DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER') {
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
    $env:SLFORGE_PUBLIC_API_FIXTURE = Join-Path $target "pooled-marker-fixture/$([guid]::NewGuid())"
    $local = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE 'empty-local-feed'
    New-Item -ItemType Directory -Force -Path $local | Out-Null
    foreach ($project in 'slforge/greenfield/SLForge.Host.Game', 'slforge/examples/PooledMarkerPlugin', 'slforge/tests/PooledMarkerProbe') {
        dotnet restore $project --source $local -p:NuGetAudit=false --disable-parallel --nologo
        if ($LASTEXITCODE) { throw "Local restore failed for $project" }
        dotnet build $project --no-restore -c Release --nologo -m:2 -nodeReuse:false -p:UseSharedCompilation=false
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll').Path
    $env:SLFORGE_TEST_FULL_GREENFIELD = "1"
    $entries = [ordered]@{'pooled-marker-probe'='PooledMarkerProbe'; 'pooled-marker-control'='PooledMarkerControl'}
    foreach ($id in $entries.Keys) {
        $plugin = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE "plugins/$id"
        New-Item -ItemType Directory -Path $plugin | Out-Null
        Copy-Item -LiteralPath 'slforge/tests/PooledMarkerProbe/bin/Release/net10.0/PooledMarkerProbe.dll' -Destination $plugin
        $manifest = @{id=$id; entryAssembly='PooledMarkerProbe.dll'; entryType=$entries[$id]; apiVersion=2} | ConvertTo-Json -Compress
        [IO.File]::WriteAllText((Join-Path $plugin 'plugin.json'), $manifest)
    }
    Write-Output "Managed fixture: $env:SLFORGE_PUBLIC_API_FIXTURE"
    $name = 'slforge::tests::public_api::marker_fixture::pooled_marker_owner_round_trip'
    $output = cargo test --offline --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact $name --test-threads 1 --nocapture
    $code = $LASTEXITCODE
    $output | Write-Output
    if ($code -or !($output -match '^SLFORGE_POOLED_MARKER_LEASES=3$') -or
        !($output -match '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Real pooled-marker lifecycle checks failed or the exact test did not run'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
