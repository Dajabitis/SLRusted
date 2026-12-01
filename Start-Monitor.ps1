param(
    [string]$ConfigPath = (Join-Path $PSScriptRoot 'slrusted.toml'),
    [string]$BinaryPath = 'D:\SLRusted-night\18-round45-final-target\release\sl-monitor.exe',
    [ValidateSet('ru', 'en')][string]$Language = 'ru'
)

$ErrorActionPreference = 'Stop'
$ConfigPath = (Resolve-Path -LiteralPath $ConfigPath).Path
$BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
Write-Host "Monitor: $BinaryPath`nTOML: $ConfigPath`nTelemetry: http://127.0.0.1:9700/v1/snapshot"
& $BinaryPath --config $ConfigPath --telemetry 'http://127.0.0.1:9700/v1/snapshot' --lang $Language
exit $LASTEXITCODE
