param(
    [string]$Binary = (Join-Path $PSScriptRoot '../../target/release/slrusted.exe'),
    [string]$Data = (Join-Path $PSScriptRoot '../../data'),
    [int]$StartupTimeoutSeconds = 120
)

$ErrorActionPreference = 'Stop'
$binaryPath = (Resolve-Path -LiteralPath $Binary).Path
$dataPath = (Resolve-Path -LiteralPath $Data).Path
$runDir = Join-Path ([IO.Path]::GetTempPath()) ('slforge-smoke-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $runDir | Out-Null
$configPath = Join-Path $runDir 'slrusted.toml'
$appPath = Join-Path $runDir 'app'
$stdoutPath = Join-Path $runDir 'stdout.log'
$stderrPath = Join-Path $runDir 'stderr.log'
[IO.File]::WriteAllText($configPath, "[network]`nslots = 20`n[world]`nseed = 12345`n")
$socket = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Loopback, 0))
$port = $socket.Client.LocalEndPoint.Port
$socket.Close()

$process = $null
$stdout = $null
$stderr = $null
$readyAt = $null
$shutdownAt = $null
$startAt = [DateTimeOffset]::Now
$result = 'FAIL'
try {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $binaryPath
    # These paths are generated locally or resolved from existing paths; quote each argument.
    $info.Arguments = '--config "{0}" --bind 127.0.0.1 --offline --port {1} --data "{2}" -appdatapath "{3}"' -f $configPath, $port, $dataPath, $appPath
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $stdout = [IO.FileStream]::new($stdoutPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1)
    $stderr = [IO.FileStream]::new($stderrPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1)
    $process = [Diagnostics.Process]::Start($info)
    $outCopy = $process.StandardOutput.BaseStream.CopyToAsync($stdout)
    $errCopy = $process.StandardError.BaseStream.CopyToAsync($stderr)
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    while ($deadline.Elapsed.TotalSeconds -lt $StartupTimeoutSeconds) {
        if ($process.HasExited) { throw "Server exited before readiness: $($process.ExitCode)" }
        # The server reports the bound UDP endpoint only after initialization finishes.
        $output = Get-Content -Raw -LiteralPath $stdoutPath -ErrorAction SilentlyContinue
        if ($output -match 'Config files loaded from' -and $output -match ('listening on UDP 127\.0\.0\.1:' + $port + ' ')) {
            $readyAt = [DateTimeOffset]::Now
            break
        }
        Start-Sleep -Milliseconds 100
    }
    if ($null -eq $readyAt) { throw 'Server readiness timed out' }
    $uptime = [Diagnostics.Stopwatch]::StartNew()
    while ($uptime.Elapsed.TotalSeconds -lt 5) {
        if ($process.HasExited) { throw "Server exited during smoke test: $($process.ExitCode)" }
        Start-Sleep -Milliseconds 50
    }
    $shutdownAt = [DateTimeOffset]::Now
    $process.StandardInput.WriteLine('quit')
    $process.StandardInput.Flush()
    if (-not $process.WaitForExit(15000)) { throw 'Graceful shutdown timed out' }
    if ($process.ExitCode -ne 0) { throw "Server exit code: $($process.ExitCode)" }
    $result = 'PASS'
} catch {
    Write-Error -ErrorRecord $_ -ErrorAction Continue
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        # Only this direct child is ever stopped. The server does not spawn child processes.
        $process.Kill()
        $process.WaitForExit()
    }
    if ($null -ne $process) {
        if ($null -ne $outCopy) { $null = $outCopy.GetAwaiter().GetResult() }
        if ($null -ne $errCopy) { $null = $errCopy.GetAwaiter().GetResult() }
    }
    if ($null -ne $stdout) { $stdout.Dispose() }
    if ($null -ne $stderr) { $stderr.Dispose() }
    $endAt = [DateTimeOffset]::Now
    [ordered]@{
        result = $result; binary = $binaryPath; data = $dataPath; config = $configPath
        pid = if ($null -ne $process) { $process.Id } else { $null }; port = $port
        started = $startAt.ToString('o'); ready = if ($readyAt) { $readyAt.ToString('o') } else { $null }
        shutdown = if ($shutdownAt) { $shutdownAt.ToString('o') } else { $null }
        ended = $endAt.ToString('o'); exit_code = if ($null -ne $process -and $process.HasExited) { $process.ExitCode } else { $null }
        stdout = $stdoutPath; stderr = $stderrPath
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runDir 'report.json')
    Write-Output "Smoke $result; report: $(Join-Path $runDir 'report.json')"
}
if ($result -ne 'PASS') { exit 1 }
