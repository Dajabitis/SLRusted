param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data,
    [switch]$CosmeticProbe,
    [switch]$PlayerViewProbe,
    [switch]$Scp049OutcomeProbe,
    [switch]$WaitingForPlayersProbe
)
# Isolated embedded Session, not a server. No sockets or real client.
$ErrorActionPreference = 'Stop'
$requestedProbes = @($CosmeticProbe, $PlayerViewProbe, $Scp049OutcomeProbe, $WaitingForPlayersProbe)
if (@($requestedProbes | Where-Object { $_ }).Count -gt 1) {
    throw 'Choose one embedded fixture'
}
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_TEST_FULL_GREENFIELD', 'SLFORGE_NETHOST', 'SLFORGE_GAMEPLAY_HOST', 'SLFORGE_PUBLIC_API_FIXTURE',
    'SLRUSTED_TEST_DATA', 'SLRUSTED_STRICT_FIXTURES', 'DOTNET_CLI_TELEMETRY_OPTOUT',
    'SLFORGE_PLAYER_VIEW_CAPABILITY_ONLY') {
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
    $projects = @('slforge/greenfield/SLForge.Host.Game', 'slforge/tests/SceneProbe')
    if ($PlayerViewProbe) { $projects += 'slforge/tests/SLForge.SDK.Tests' }
    foreach ($project in $projects) {
        dotnet build $project -c Release --nologo --disable-build-servers -m:2 '-p:UseSharedCompilation=false' '-p:NuGetAudit=false' "-p:RestoreSources=$local"
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll').Path
    $env:SLFORGE_TEST_FULL_GREENFIELD = "1"
    if ($PlayerViewProbe) {
        $env:SLFORGE_PLAYER_VIEW_CAPABILITY_ONLY = '1'
        $sdkTests = (Resolve-Path 'slforge/tests/SLForge.SDK.Tests/bin/Release/net10.0/SLForge.SDK.Tests.dll').Path
        $capability = dotnet $sdkTests
        $code = $LASTEXITCODE
        $capability | Write-Output
        if ($code -or !($capability -match '^PASS: [0-9]+ player view capability assertions$')) {
            throw 'The exact optional-absence checks did not pass'
        }
        $entries = [ordered]@{'player-view-probe'='PlayerViewProbe'}
        $test = 'slforge::tests::public_api::player_view_fixture::ready_preselected_view_position_round_trip'
        $proof = 'SLFORGE_READY_PLAYER_VIEW_VERIFIED=1$'
    } elseif ($Scp049OutcomeProbe) {
        $entries = [ordered]@{'scp049-outcome-probe'='Scp049OutcomeProbe'}
        $test = 'slforge::tests::public_api::outcome_event_fixture::scp049_outcome_event_reaches_coreclr_and_retires'
        $proof = 'SLFORGE_MIXED_OUTCOME_CONTRACT_VERIFIED=1$'
    } elseif ($WaitingForPlayersProbe) {
        $entries = [ordered]@{'waiting-for-players-probe'='WaitingForPlayersProbe'}
        $test = 'slforge::tests::public_api::waiting_for_players_fixture::waiting_for_players_entered_reaches_coreclr_once_and_retires'
        $proof = '^SLFORGE_WAITING_FOR_PLAYERS_CORECLR_RUST_LIFETIME_OK=1$'
    } elseif ($CosmeticProbe) {
        $entries = [ordered]@{'cosmetic-probe'='CosmeticProbe'; 'cosmetic-control'='CosmeticControl'}
        $test = 'slforge::tests::public_api::cosmetic_fixture::cosmetic_delivery_round_trip'
        $proof = '^SLFORGE_COSMETIC_OWNER_ENVELOPES=1$'
    } else {
        $entries = [ordered]@{'scene-probe'='SceneProbe'; 'scene-observer'='SceneObserver'}
        $test = 'slforge::tests::public_api::scene_fixture::scene_owner_round_trip'
        $proof = 'SLFORGE_STICKY_EMBER_PILOT_VERIFIED=1$'
    }
    foreach ($id in $entries.Keys) {
        $plugin = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE "plugins/$id"
        New-Item -ItemType Directory -Path $plugin | Out-Null
        Copy-Item -LiteralPath 'slforge/tests/SceneProbe/bin/Release/net10.0/SceneProbe.dll' -Destination $plugin
        $manifest = @{id=$id; entryAssembly='SceneProbe.dll'; entryType=$entries[$id]; apiVersion=2} | ConvertTo-Json -Compress
        $manifestName = if ($PlayerViewProbe) { 'plugin.pending.json' } else { 'plugin.json' }
        [IO.File]::WriteAllText((Join-Path $plugin $manifestName), $manifest)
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
