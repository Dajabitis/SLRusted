param(
    [ValidateSet('Recommended', 'Experiment')][string]$Profile = 'Recommended',
    [string]$ConfigPath,
    [string]$DataPath = (Join-Path $PSScriptRoot 'data'),
    [string]$BinaryPath,
    [ValidateRange(1, 255)][int]$Tickrate,
    [switch]$Diagnostic,
    [string]$ProfilePath = 'D:\SLRusted-night\18-round45-final-target\real-runtime-profiles'
)

$ErrorActionPreference = 'Stop'
$release = 'D:\SLRusted-night\18-round45-final-target\release'
if (-not $ConfigPath) {
    $ConfigPath = Join-Path $PSScriptRoot "configs\round45-$($Profile.ToLowerInvariant()).toml"
}
if (-not $BinaryPath) {
    $file = if ($Diagnostic) { 'round45-diagnostic-server.exe' }
        elseif ($Profile -eq 'Experiment') { 'round45-phase-server.exe' }
        else { 'round45-production-server.exe' }
    $BinaryPath = Join-Path $release $file
}
$ConfigPath = (Resolve-Path -LiteralPath $ConfigPath).Path
$DataPath = (Resolve-Path -LiteralPath $DataPath).Path
$BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
$env:SLRUSTED_MONITOR_TELEMETRY = '127.0.0.1:9700'
if ($Diagnostic) {
    $env:SLRUSTED_RAPIER_PROFILE = '1'
    $env:SLRUSTED_PROFILE_OUT = [System.IO.Path]::GetFullPath($ProfilePath)
}
Write-Host "Binary: $BinaryPath`nTOML: $ConfigPath`nData: $DataPath`nDiagnostic: $Diagnostic"
$serverArgs = @('--config', $ConfigPath, '--data', $DataPath)
if ($PSBoundParameters.ContainsKey('Tickrate')) {
    $serverArgs += @('--tickrate', $Tickrate)
}
& $BinaryPath @serverArgs
exit $LASTEXITCODE
