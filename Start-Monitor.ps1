param(
    [ValidateSet('Recommended', 'Performance', 'Experiment', 'Diagnostic', 'Safe', 'Sequential')][string]$Profile = 'Recommended',
    [string]$ConfigPath,
    [string]$BinaryPath = 'D:\SLRusted-night\18-round45-final-target\release\sl-monitor.exe',
    [ValidateSet('ru', 'en')][string]$Language = 'ru',
    [string]$Telemetry = 'http://127.0.0.1:9700/v1/snapshot',
    [switch]$Check,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
if (-not $ConfigPath) {
    $preset = switch ($Profile) {
        'Performance' { 'performance' }
        { $_ -in 'Experiment', 'Diagnostic' } { 'experiment' }
        default { 'recommended' }
    }
    $ConfigPath = Join-Path $PSScriptRoot "configs\round45-$preset.toml"
}
$ConfigPath = (Resolve-Path -LiteralPath $ConfigPath).Path
$BinaryPath = (Resolve-Path -LiteralPath $BinaryPath).Path
$summary = "Profile: $Profile`nMonitor: $BinaryPath`nTOML: $ConfigPath`nTelemetry: $Telemetry"
if ($Json) { [Console]::Error.WriteLine($summary) } else { Write-Host $summary }
$monitorArgs = @('--config', $ConfigPath, '--telemetry', $Telemetry, '--lang', $Language)
if ($Check -or $Json) { $monitorArgs += '--check' }
if ($Json) { $monitorArgs += '--json' }
& $BinaryPath @monitorArgs
exit $LASTEXITCODE
