# Pass CommandArguments as an explicit array so PowerShell does not consume `--`.
# Example: ./tools/run-locked.ps1 -Executable cargo -CommandArguments @('fmt','--all','--','--check')
param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$CommandArguments,
    [string]$TargetDirectory,
    [ValidateRange(1, 1024)][int]$BuildJobs = 4
)

$ErrorActionPreference = 'Stop'
$result = 1
$previousTarget = $env:CARGO_TARGET_DIR
$previousJobs = $env:CARGO_BUILD_JOBS
$mutex = [System.Threading.Mutex]::new($false, 'Local\SLRustedNightBuild')
$locked = $false
try {
    try { $locked = $mutex.WaitOne() }
    catch [System.Threading.AbandonedMutexException] { $locked = $true }
    if ($TargetDirectory) { $env:CARGO_TARGET_DIR = $TargetDirectory }
    $env:CARGO_BUILD_JOBS = [string]$BuildJobs
    & $Executable @CommandArguments
    $result = $LASTEXITCODE
} finally {
    $env:CARGO_TARGET_DIR = $previousTarget
    $env:CARGO_BUILD_JOBS = $previousJobs
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
exit $result
