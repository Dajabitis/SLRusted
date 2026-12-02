param(
    [ValidateSet('Recommended', 'Performance', 'Experiment', 'Diagnostic', 'Safe', 'Sequential')][string]$Profile = 'Recommended',
    [string]$ConfigPath,
    [string]$DataPath = (Join-Path $PSScriptRoot 'data'),
    [string]$BinaryPath,
    [ValidateRange(1, 255)][int]$Tickrate,
    [ValidateRange(1, 65535)][int]$Port,
    [string]$AppDataPath,
    [switch]$Offline,
    [string]$TelemetryAddress = '127.0.0.1:9700',
    [switch]$Diagnostic,
    [string]$ProfilePath = 'D:\SLRusted-night\18-round45-final-target\real-runtime-profiles'
)

$ErrorActionPreference = 'Stop'
$release = 'D:\SLRusted-night\18-round45-final-target\release'
$collect = $Diagnostic -or $Profile -eq 'Diagnostic'
if (-not $ConfigPath) {
    $preset = switch ($Profile) {
        'Performance' { 'performance' }
        { $_ -in 'Experiment', 'Diagnostic' } { 'experiment' }
        default { 'recommended' }
    }
    $ConfigPath = Join-Path $PSScriptRoot "configs\round45-$preset.toml"
    if (-not $PSBoundParameters.ContainsKey('Tickrate')) {
        $Tickrate = if ($Profile -in 'Safe', 'Sequential') { 60 } else { 120 }
    }
}
if (-not $BinaryPath) {
    $file = if ($collect) { 'round45-diagnostic-server.exe' }
        elseif ($Profile -in 'Performance', 'Experiment') { 'round45-phase-server.exe' }
        else { 'round45-production-server.exe' }
    $BinaryPath = Join-Path $release $file
}
$ConfigPath = (Resolve-Path -LiteralPath $ConfigPath).Path
$DataPath = (Resolve-Path -LiteralPath $DataPath).Path
$BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
$env:SLRUSTED_MONITOR_TELEMETRY = $TelemetryAddress
if ($collect) {
    $env:SLRUSTED_RAPIER_PROFILE = '1'
    $runName = '{0:yyyyMMdd-HHmmssfff}-{1}' -f (Get-Date), $PID
    $env:SLRUSTED_PROFILE_OUT = Join-Path ([System.IO.Path]::GetFullPath($ProfilePath)) $runName
}
Write-Host "Profile: $Profile`nBinary: $BinaryPath`nTOML: $ConfigPath`nData: $DataPath`nDiagnostic: $collect`nTelemetry: $TelemetryAddress"
$serverArgs = @('--config', $ConfigPath, '--data', $DataPath)
if ($Tickrate) {
    $serverArgs += @('--tickrate', $Tickrate)
}
if ($Port) { $serverArgs += @('--port', $Port) }
if ($AppDataPath) { $serverArgs += @('-appdatapath', [System.IO.Path]::GetFullPath($AppDataPath)) }
if ($Offline) { $serverArgs += @('--offline', '--bind', '127.0.0.1') }
& $BinaryPath @serverArgs
exit $LASTEXITCODE
