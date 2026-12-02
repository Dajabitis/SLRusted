param(
    [ValidateSet('Recommended', 'Experiment')][string]$Profile = 'Recommended',
    [string]$ConfigPath,
    [string]$BinaryPath = 'D:\SLRusted-night\18-round45-final-target\release\sl-monitor.exe',
    [ValidateSet('ru', 'en')][string]$Language = 'ru'
)

$ErrorActionPreference = 'Stop'
if (-not $ConfigPath) {
    $ConfigPath = Join-Path $PSScriptRoot "configs\round45-$($Profile.ToLowerInvariant()).toml"
}
$ConfigPath = (Resolve-Path -LiteralPath $ConfigPath).Path
$BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
Write-Host "Monitor: $BinaryPath`nTOML: $ConfigPath`nTelemetry: http://127.0.0.1:9700/v1/snapshot"
& $BinaryPath --config $ConfigPath --telemetry 'http://127.0.0.1:9700/v1/snapshot' --lang $Language
exit $LASTEXITCODE
