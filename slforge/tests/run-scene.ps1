param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data,
    [switch]$CosmeticProbe
)
# Isolated embedded Session, not a server. No sockets or real client.
$ErrorActionPreference = 'Stop'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_PUBLIC_API_FIXTURE',
    'SLRUSTED_TEST_DATA', 'SLRUSTED_STRICT_FIXTURES', 'DOTNET_CLI_TELEMETRY_OPTOUT') {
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
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    $env:SLFORGE_PUBLIC_API_FIXTURE = Join-Path $target "scene-fixture/$([guid]::NewGuid())"
    $local = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE 'empty-local-feed'
    New-Item -ItemType Directory -Force -Path $local | Out-Null
    foreach ($project in 'slforge/SLForge.InProcess', 'slforge/tests/SceneProbe') {
        dotnet build $project -c Release --nologo --disable-build-servers -m:2 '-p:UseSharedCompilation=false' '-p:NuGetAudit=false' "-p:RestoreSources=$local"
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0/SLForge.InProcess.dll').Path
    if ($CosmeticProbe) {
        $entries = [ordered]@{'cosmetic-probe'='CosmeticProbe'; 'cosmetic-control'='CosmeticControl'}
        $test = 'slforge::tests::public_api::cosmetic_fixture::cosmetic_delivery_round_trip'
        $proof = '^SLFORGE_COSMETIC_OWNER_ENVELOPES=1$'
    } else {
        $entries = [ordered]@{'scene-probe'='SceneProbe'; 'scene-observer'='SceneObserver'}
        $test = 'slforge::tests::public_api::scene_fixture::scene_owner_round_trip'
        $proof = '^SLFORGE_SCENE_REAL_OWNER_VERIFIED=1$'
    }
    foreach ($id in $entries.Keys) {
        $plugin = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE "plugins/$id"
        New-Item -ItemType Directory -Path $plugin | Out-Null
        Copy-Item -LiteralPath 'slforge/tests/SceneProbe/bin/Release/net8.0/SceneProbe.dll' -Destination $plugin
        $manifest = @{id=$id; entryAssembly='SceneProbe.dll'; entryType=$entries[$id]; apiVersion=1} | ConvertTo-Json -Compress
        [IO.File]::WriteAllText((Join-Path $plugin 'plugin.json'), $manifest)
    }
    Write-Output "Managed fixture: $env:SLFORGE_PUBLIC_API_FIXTURE"
    $output = cargo test --offline --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact $test --test-threads 1 --nocapture
    $code = $LASTEXITCODE
    $output | Write-Output
    if ($code -or !($output -match $proof) -or !($output -match '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Real lifecycle checks failed or the exact test did not run'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
