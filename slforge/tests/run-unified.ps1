param([Parameter(Mandatory = $true)][string]$Nethost, [string]$Binary, [string]$Data, [string]$Exporter)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location $root
try {
    if (-not $Binary -and $env:CARGO_TARGET_DIR) {
        $candidate = Join-Path $env:CARGO_TARGET_DIR 'release/slrusted.exe'
        if ($env:CARGO_TARGET_DIR -and (Test-Path $candidate)) { $Binary = $candidate }
    }
    if ($Exporter) {
        & $Exporter target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
    } else {
        cargo run --locked --offline --jobs 2 -p slforge-modules --bin slforge-export -- target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
    }
    if ($LASTEXITCODE -ne 0) { throw 'SDK export failed' }
    $sdk = (Resolve-Path 'target/slforge-generated/SLForge.Counter/bin/Release/net10.0/SLForge.Counter.dll').Path
    dotnet build slforge/greenfield/SLForge.Host.Game/SLForge.Host.Game.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Greenfield host build failed' }
    foreach ($project in @('Weather.Module', 'UnifiedPlugin')) {
        dotnet build "slforge/examples/$project/$project.csproj" -c Release --nologo "-p:SLForgeCounterSdk=$sdk"
        if ($LASTEXITCODE -ne 0) { throw "Example build failed: $project" }
    }
    $plugins = Join-Path $root 'target/slforge-unified/plugins'
    $provider = Join-Path $plugins '01-weather'
    $consumer = Join-Path $plugins '02-consumer'
    New-Item -ItemType Directory -Force -Path $provider, $consumer | Out-Null
    Copy-Item 'slforge/examples/Weather.Module/bin/Release/net10.0/Weather.Module.dll' $provider -Force
    Copy-Item 'slforge/examples/UnifiedPlugin/bin/Release/net10.0/UnifiedPlugin.dll' $consumer -Force
    foreach ($directory in @($provider, $consumer)) {
        Copy-Item 'slforge/examples/Weather.Contracts/bin/Release/net10.0/Weather.Contracts.dll' $directory -Force
        Copy-Item $sdk $directory -Force
    }
    [IO.File]::WriteAllText((Join-Path $provider 'plugin.json'), '{"id":"example.weather","entryAssembly":"Weather.Module.dll","entryType":"Weather.Module.WeatherModule","apiVersion":2,"sharedAssemblies":["Weather.Contracts.dll","SLForge.Counter.dll"]}')
    [IO.File]::WriteAllText((Join-Path $consumer 'plugin.json'), '{"id":"example.consumer","entryAssembly":"UnifiedPlugin.dll","entryType":"UnifiedPlugin.ExamplePlugin","apiVersion":2,"dependencies":["example.weather"],"sharedAssemblies":["Weather.Contracts.dll","SLForge.Counter.dll"]}')
    $env:SLFORGE_EXAMPLE_LOG = Join-Path $root 'target/slforge-unified/example.log'
    [IO.File]::WriteAllText($env:SLFORGE_EXAMPLE_LOG, '')
    $smokeArgs = @{ PluginHost = 'slforge/greenfield/SLForge.Host.Game/bin/Release/net10.0/SLForge.Host.Game.dll'; Nethost = $Nethost; PluginDirectory = $plugins; RunSeconds = 12 }
    if ($Binary) { $smokeArgs.Binary = $Binary }
    if ($Data) { $smokeArgs.Data = $Data }
    & ./tools/smoke/slforge-server-smoke.ps1 @smokeArgs
    if ($LASTEXITCODE -ne 0) { throw 'Server smoke failed' }
    $lines = @(Get-Content -LiteralPath $env:SLFORGE_EXAMPLE_LOG)
    if ($lines -contains 'PASS' -and $lines -contains 'plugin-disabled' -and $lines -contains 'module-disabled' -and [Array]::IndexOf($lines, 'plugin-disabled') -lt [Array]::IndexOf($lines, 'module-disabled')) {
        Write-Output 'Unified module integration PASS'
    } else { throw "Unified integration failed: $($lines -join '; ')" }
} finally {
    Remove-Item Env:SLFORGE_EXAMPLE_LOG -ErrorAction SilentlyContinue
    Pop-Location
}
