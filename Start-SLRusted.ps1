param(
    [string]$ConfigPath = (Join-Path $PSScriptRoot 'slrusted.toml'),
    [string]$DataPath = (Join-Path $PSScriptRoot 'data'),
    [string]$BinaryPath = 'D:\SLRusted-night\18-round45-final-target\release\round45-production-server.exe',
    [switch]$Diagnostic,
    [string]$ProfilePath = 'D:\SLRusted-night\18-round45-final-target\real-runtime-profiles'
)

$ErrorActionPreference = 'Stop'
if ($Diagnostic -and -not $PSBoundParameters.ContainsKey('BinaryPath')) {
    $BinaryPath = 'D:\SLRusted-night\18-round45-final-target\release\round45-diagnostic-server.exe'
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
& $BinaryPath --config $ConfigPath --data $DataPath
exit $LASTEXITCODE
