param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data
)
# Embedded CoreCLR/Session fixture only. No socket, game client, or external restore.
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
    if ([IO.Path]::GetFileName($env:SLFORGE_NETHOST) -ine 'nethost.dll') { throw 'Expected local nethost.dll' }
    $env:SLRUSTED_TEST_DATA = (Resolve-Path -LiteralPath $Data).Path
    foreach ($file in 'schema/schema.json','world/identities.json','world/mapgen.json','world/roles.json','world/items.json') {
        $path = Join-Path $env:SLRUSTED_TEST_DATA $file
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $file" }
        Write-Output "fixture $file SHA256=$((Get-FileHash -LiteralPath $path).Hash)"
    }

    $env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
    $env:DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE = '1'
    $env:DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER = '1'
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    $env:SLFORGE_PUBLIC_API_FIXTURE = Join-Path $target "medkit-refill-fixture/$([guid]::NewGuid())"
    $local = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE 'empty-local-feed'
    New-Item -ItemType Directory -Force -Path $local | Out-Null
    Write-Output "Medkit refill fixture root=$env:SLFORGE_PUBLIC_API_FIXTURE"
    foreach ($project in 'slforge/greenfield/SLForge.Host.Game', 'slforge/examples/MedkitRefillPlugin') {
        dotnet restore $project --source $local -p:NuGetAudit=false --disable-parallel --nologo
        if ($LASTEXITCODE) { throw "Local restore failed for $project" }
        dotnet build $project --no-restore -c Release --nologo -m:2 -nodeReuse:false -p:UseSharedCompilation=false
        if ($LASTEXITCODE) { throw "Build failed for $project" }
    }
    $env:SLFORGE_GAMEPLAY_HOST = (Resolve-Path 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll').Path
    $env:SLFORGE_TEST_FULL_GREENFIELD = "1"
    $source = 'slforge/examples/MedkitRefillPlugin'
    $plugin = Join-Path $env:SLFORGE_PUBLIC_API_FIXTURE 'plugins/example.medkit-refill'
    New-Item -ItemType Directory -Force -Path $plugin | Out-Null
    Copy-Item -LiteralPath (Join-Path $source 'bin/Release/net10.0/MedkitRefillPlugin.dll') -Destination $plugin
    Copy-Item -LiteralPath (Join-Path $source 'plugin.json') -Destination $plugin
    foreach ($file in $env:SLFORGE_GAMEPLAY_HOST,
        (Join-Path (Split-Path $env:SLFORGE_GAMEPLAY_HOST -Parent) 'SLForge.SDK.dll'),
        (Join-Path $plugin 'MedkitRefillPlugin.dll')) {
        Write-Output "$([IO.Path]::GetFileName($file)) SHA256=$((Get-FileHash -LiteralPath $file).Hash)"
    }
    $name = 'slforge::tests::public_api::medkit_refill_fixture::csharp_medkit_refill_reissues_one_stock_serial'
    $output = cargo test --offline --locked --jobs 2 -p slrusted --bin slrusted -- --ignored --exact $name --test-threads 1 --nocapture
    $code = $LASTEXITCODE
    $output | Write-Output
    if ($code -or !($output -match '^SLFORGE_MEDKIT_REFILL=ok$') -or
        !($output -match '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Real Medkit refill check failed or the exact test did not run'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
