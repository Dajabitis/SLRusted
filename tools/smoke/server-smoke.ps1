#requires -Version 5.1
<#
.SYNOPSIS
    Runs an isolated SLRusted server, verifies readiness, lets it serve for exactly five
    seconds, then requests a graceful shutdown. It never forcibly stops processes.
.DESCRIPTION
    The server uses a generated config in a unique temporary directory, loopback binding,
    offline authentication and ports checked to be free before the launch. Stdout, stderr
    and a short Markdown report are kept for inspection; no game assets or secrets are
    copied or committed by this script.
#>
param(
    [string]$Binary = (Join-Path $PSScriptRoot '..\..\target\release\slrusted.exe'),
    [string]$Repository = (Join-Path $PSScriptRoot '..\..'),
    [string]$DataDirectory = (Join-Path $Repository 'data'),
    [string]$ReportPath = (Join-Path $Repository 'docs\night-smoke-report.md'),
    [int]$StartupTimeoutSeconds = 120,
    [int]$ReadyHoldSeconds = 5,
    [int]$ShutdownTimeoutSeconds = 20
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$Repository = (Resolve-Path -LiteralPath $Repository).Path
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$DataDirectory = (Resolve-Path -LiteralPath $DataDirectory).Path
if (-not [System.IO.Path]::IsPathRooted($ReportPath)) {
    $ReportPath = Join-Path $Repository $ReportPath
}
$ReportPath = [System.IO.Path]::GetFullPath($ReportPath)

function Test-UdpFree {
    param([int]$Port)
    $client = New-Object System.Net.Sockets.UdpClient
    try {
        $client.ExclusiveAddressUse = $true
        $client.Client.Bind([System.Net.IPEndPoint]::new([System.Net.IPAddress]::Loopback, $Port))
        return $true
    } catch {
        return $false
    } finally {
        $client.Close()
    }
}

function Test-TcpFree {
    param([int]$Port)
    $listener = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback), $Port
    try {
        $listener.Start()
        return $true
    } catch {
        return $false
    } finally {
        $listener.Stop()
    }
}

function Find-FreeGamePort {
    $random = New-Object System.Random
    for ($attempt = 0; $attempt -lt 200; $attempt++) {
        $port = $random.Next(20000, 60000)
        # The query server uses the game port plus query_port_shift (default 1) on TCP.
        if ((Test-UdpFree $port) -and (Test-TcpFree $port) -and
            (Test-TcpFree ($port + 1)) -and (Test-UdpFree ($port + 1))) {
            return $port
        }
    }
    throw 'No free loopback game port found for the smoke test.'
}

function Get-DescendantIds {
    param([int]$ParentId)
    $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ParentId" |
        Select-Object -ExpandProperty ProcessId)
    $all = @()
    foreach ($child in $children) {
        $all += $child
        $all += @(Get-DescendantIds -ParentId $child)
    }
    return @($all | Sort-Object -Unique)
}

$startedUtc = [DateTime]::UtcNow
$status = 'BLOCKED'
$reason = ''
$process = $null
$exitCode = $null
$readyUtc = $null
$shutdownUtc = $null
$graceful = $false
$port = 0
$stdoutSubscription = $null
$stderrSubscription = $null
$tempRoot = Join-Path $env:TEMP 'opencode'
if (-not (Test-Path -LiteralPath $tempRoot)) {
    New-Item -ItemType Directory -Path $tempRoot | Out-Null
}
$runDir = Join-Path $tempRoot ('slrusted-smoke-' + [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Path $runDir | Out-Null
$appDir = Join-Path $runDir 'AppData'
$configDir = Join-Path $runDir 'config'
New-Item -ItemType Directory -Path $appDir | Out-Null
New-Item -ItemType Directory -Path $configDir | Out-Null
$configPath = Join-Path $runDir 'slrusted.toml'
[System.IO.File]::WriteAllText($configPath, "# Isolated smoke configuration`n")
$stdoutPath = Join-Path $runDir 'stdout.log'
$stderrPath = Join-Path $runDir 'stderr.log'
New-Item -ItemType File -Path $stdoutPath | Out-Null
New-Item -ItemType File -Path $stderrPath | Out-Null

function Write-SmokeReport {
    param([string]$FinalStatus, [string]$FinalReason)
    $branch = ((& git -C $Repository rev-parse --abbrev-ref HEAD) -join '').Trim()
    $commit = ((& git -C $Repository rev-parse HEAD) -join '').Trim()
    $readyText = if ($null -ne $readyUtc) { $readyUtc.ToString('o') } else { 'not reached' }
    $shutdownText = if ($null -ne $shutdownUtc) { $shutdownUtc.ToString('o') } else { 'not reached' }
    $servedText = if ($null -ne $readyUtc -and $null -ne $shutdownUtc) {
        [math]::Round(($shutdownUtc - $readyUtc).TotalSeconds, 2).ToString(
            '0.00',
            [System.Globalization.CultureInfo]::InvariantCulture
        ) + ' s'
    } else {
        'n/a'
    }
    $shutdownMode = if ($graceful) {
        'graceful (console quit)'
    } elseif ($null -ne $shutdownUtc) {
        'graceful shutdown incomplete'
    } else {
        'not started'
    }
    $pidText = if ($null -ne $process) { $process.Id } else { 'n/a' }
    $exitText = if ($null -ne $exitCode) { $exitCode } else { 'n/a' }
    $lines = @(
        '# Night smoke report',
        '',
        "- Branch: $branch",
        "- Commit: $commit",
        "- Started (UTC): $($startedUtc.ToString('o'))",
        "- Binary: $Binary",
        "- Configuration: $configPath (generated, loopback, offline, seed 12345)",
        "- App folder: $appDir",
        "- Game port: $port/UDP (query TCP $($port + 1))",
        "- PID: $pidText",
        "- Ready (UTC): $readyText",
        "- Shutdown requested (UTC): $shutdownText",
        "- Time served after readiness: $servedText",
        "- Shutdown: $shutdownMode",
        "- Exit code: $exitText",
        "- Result: $FinalStatus",
        "- Notes: $FinalReason",
        "- Logs: $stdoutPath, $stderrPath",
        ''
    )
    [System.IO.File]::WriteAllLines($ReportPath, $lines)
}

try {
    $port = Find-FreeGamePort
    $arguments = @(
        '--config', ('"' + $configPath + '"'),
        '--bind', '127.0.0.1',
        '--port', $port,
        '--data', ('"' + $DataDirectory + '"'),
        '--seed', '12345',
        '--slots', '4',
        '--tickrate', '30',
        '--offline',
        '-appdatapath', ('"' + $appDir + '"'),
        '-configpath', ('"' + $configDir + '"')
    ) -join ' '

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Binary
    $psi.WorkingDirectory = $Repository
    $psi.Arguments = $arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $psi
    # Register-ObjectEvent works in PowerShell 5.1; plain scriptblock delegates do not receive
    # process output events. The readiness check reads the files these actions append to.
    $stdoutSubscription = Register-ObjectEvent -InputObject $process -EventName OutputDataReceived `
        -MessageData $stdoutPath -Action {
        if ($null -ne $EventArgs.Data) {
            [System.IO.File]::AppendAllText($Event.MessageData, $EventArgs.Data + [Environment]::NewLine)
        }
    }
    $stderrSubscription = Register-ObjectEvent -InputObject $process -EventName ErrorDataReceived `
        -MessageData $stderrPath -Action {
        if ($null -ne $EventArgs.Data) {
            [System.IO.File]::AppendAllText($Event.MessageData, $EventArgs.Data + [Environment]::NewLine)
        }
    }
    if (-not $process.Start()) {
        throw 'The server process did not start.'
    }
    $process.BeginOutputReadLine()
    $process.BeginErrorReadLine()

    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $ready = $false
    while ($watch.Elapsed.TotalSeconds -lt $StartupTimeoutSeconds) {
        if ($process.HasExited) {
            throw ('Server exited before readiness with code ' + $process.ExitCode)
        }
        $text = ''
        if (Test-Path -LiteralPath $stdoutPath) {
            $text = [System.IO.File]::ReadAllText($stdoutPath)
        }
        if ($text -match 'listening on UDP' -and $text -match 'waiting for players') {
            $ready = $true
            $readyUtc = [DateTime]::UtcNow
            break
        }
        Start-Sleep -Milliseconds 200
    }
    if (-not $ready) {
        throw ('Server was not ready within ' + $StartupTimeoutSeconds + ' seconds')
    }

    # A real preauthentication response confirms that the listening socket is servicing packets.
    $udp = [System.Net.Sockets.UdpClient]::new([System.Net.IPEndPoint]::new([System.Net.IPAddress]::Loopback, 0))
    try {
        $udp.Client.ReceiveTimeout = 1500
        $local = $udp.Client.LocalEndPoint
        $request = New-Object byte[] (18 + 16 + 9)
        $request[0] = 5
        [Array]::Copy([BitConverter]::GetBytes([int]13), 0, $request, 1, 4)
        [Array]::Copy([BitConverter]::GetBytes([long][DateTime]::UtcNow.Ticks), 0, $request, 5, 8)
        [Array]::Copy([BitConverter]::GetBytes([int]1), 0, $request, 13, 4)
        $request[17] = 16
        [Array]::Copy([BitConverter]::GetBytes([uint16]2), 0, $request, 18, 2)
        $request[20] = [byte]($local.Port -shr 8)
        $request[21] = [byte]($local.Port -band 0xff)
        $request[22] = 127
        $request[25] = 1
        [Array]::Copy([byte[]]@(0, 14, 2, 9, 0, 0, 0, 0, 0), 0, $request, 34, 9)
        [void]$udp.Send($request, $request.Length, [System.Net.IPEndPoint]::new([System.Net.IPAddress]::Loopback, $port))
        $remote = [System.Net.IPEndPoint]::new([System.Net.IPAddress]::Any, 0)
        $response = $udp.Receive([ref]$remote)
        if ($remote.Address.ToString() -ne '127.0.0.1' -or $remote.Port -ne $port -or
            $response.Length -le 9 -or $response[0] -ne 7 -or $response[9] -ne 13) {
            throw 'Unexpected UDP readiness response.'
        }
    } finally {
        $udp.Dispose()
    }
    $readyUtc = [DateTime]::UtcNow
    Start-Sleep -Seconds $ReadyHoldSeconds
    $descendants = @(Get-DescendantIds -ParentId $process.Id)
    $shutdownUtc = [DateTime]::UtcNow
    $process.StandardInput.WriteLine('quit')
    $process.StandardInput.Flush()
    if ($process.WaitForExit($ShutdownTimeoutSeconds * 1000)) {
        $exitCode = $process.ExitCode
        $graceful = $true
        $remaining = @($descendants | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
        if ($exitCode -eq 0 -and $remaining.Count -eq 0) {
            $status = 'PASS'
            $reason = 'Log and UDP ready; served after readiness and stopped by console quit.'
        } else {
            $status = 'FAIL'
            $reason = 'Nonzero exit or child processes remain: ' + ($remaining -join ', ')
        }
    } else {
        $reason = 'Console quit did not stop the server in time; process was not forcibly stopped.'
        $status = 'FAIL'
    }
} catch {
    $reason = $_.Exception.Message
    $status = 'BLOCKED'
    if ($null -ne $process -and -not $process.HasExited) {
        try { $process.StandardInput.WriteLine('quit'); $process.StandardInput.Flush() } catch { }
        $process.WaitForExit($ShutdownTimeoutSeconds * 1000) | Out-Null
        if ($process.HasExited) {
            $exitCode = $process.ExitCode
        } else {
            $reason += '; server is still running, no force stop was attempted'
        }
    }
} finally {
    if ($null -ne $stdoutSubscription) {
        Unregister-Event -SubscriptionId $stdoutSubscription.Id -ErrorAction SilentlyContinue
    }
    if ($null -ne $stderrSubscription) {
        Unregister-Event -SubscriptionId $stderrSubscription.Id -ErrorAction SilentlyContinue
    }
    Write-SmokeReport -FinalStatus $status -FinalReason $reason
    Write-Host ('SLRusted smoke test: ' + $status + ' - ' + $reason)
    Write-Host ('Report: ' + $ReportPath)
}

if ($status -ne 'PASS') {
    exit 1
}
exit 0
