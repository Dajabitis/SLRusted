# Reproduce the comparison of equivalent handlers in the current checkout.
# Default: source only, no compiles. -Execute: sequential warmed paired microbenchmarks.
# Optional -RustRelease is slow on a cold machine. Never compare Rust test timings to CoreCLR.
param([switch]$Execute, [switch]$RustRelease)
$ErrorActionPreference = 'Stop'
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
$previous = @{}
foreach ($name in 'SLFORGE_DX_BENCH','SLRUSTED_STRICT_FIXTURES','CARGO_TARGET_DIR') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    # Explicit, auditable ranges of code used by the paired benchmarks. Do
    # not compare aggregate lines across different plugins, tests or languages.
    $snippets = @{}
    foreach ($path in 'crates/sl-game/tests/custom_items/bench.rs','slforge/tests/SLForge.SDK.Tests/PublicApiBench.cs') {
        $key = $null
        foreach ($line in [IO.File]::ReadAllLines((Resolve-Path -LiteralPath $path).Path)) {
            if ($line -match '^\s*//\s*dx-begin:([\w-]+)\s*$') {
                $next = $Matches[1]
                if ($key -or $snippets.ContainsKey($next)) { throw "Duplicate/nested marker $next in $path" }
                $key = $next
                $snippets[$key] = @()
            } elseif ($line -match '^\s*//\s*dx-end:([\w-]+)\s*$') {
                if ($key -ne $Matches[1]) { throw "Unmatched marker in $path" }
                $key = $null
            } elseif ($key -and $line -notmatch '^\s*(//.*)?$') {
                $snippets[$key] += $line.Trim()
            }
        }
        if ($key) { throw "Unterminated marker $key in $path" }
    }
    foreach ($required in 'rs-old','rs-new','rs-health-old','rs-health-new','cs-old','cs-new') {
        if (!$snippets[$required]) { throw "Missing $required" }
    }
    Write-Output 'Source: nonblank, non-comment lines including braces; compact excludes brace-only lines. Branches = explicit if tokens, not safety checks inside the SDK.'
    Write-Output 'Resolve = explicit identity API references; post = explicit owner scheduling sites. Static counts are source indicators, not dynamic calls.'
    foreach ($key in ($snippets.Keys | Sort-Object)) {
        $lines = $snippets[$key]
        $source = $lines -join ' '
        $compact = @($lines | Where-Object { $_ -notmatch '^[{}]+$' }).Count
        $branches = [regex]::Matches($source, '\bif\b').Count
        $resolve = [regex]::Matches($source, '\b(?:TryResolve|Resolve|TryGetPlayer|GetPlayer|GetByConnectionId|TryGetByConnectionId|plugin_player_incarnation|players\.get)\s*\(').Count
        $post = [regex]::Matches($source, '\b(?:RunOnServerAsync|TryPostToOwner)\s*\(').Count
        Write-Output "SLFORGE_DX_LOC snippet=$key lines=$($lines.Count) compact=$compact branches=$branches resolve=$resolve post=$post"
    }
    if ($Execute) {
        $env:SLRUSTED_STRICT_FIXTURES = '1'
        if (!$env:CARGO_TARGET_DIR) {
            $env:CARGO_TARGET_DIR = (Resolve-Path -LiteralPath 'D:\SLRusted-build-cache\target').Path
        }
        $env:SLFORGE_DX_BENCH = '1'
        $managed = dotnet run --no-restore -c Release --project slforge/tests/SLForge.SDK.Tests
        $code = $LASTEXITCODE
        $managed | Write-Output
        if ($code -or !($managed -match 'SLFORGE_DX_CS_VERIFIED')) {
            throw 'Managed paired benchmark failed or the benchmark entry point was not reached'
        }
        $rustArgs = @('test','--locked','--offline','--jobs','2','-p','sl-game','--test','custom_items')
        if ($RustRelease) { $rustArgs += '--release' }
        $rustArgs += @('--','--ignored','--exact','bench::paired_public_api','--nocapture','--test-threads=1')
        $native = cargo @rustArgs
        $code = $LASTEXITCODE
        $native | Write-Output
        if ($code -or !($native -match 'SLFORGE_DX_RUST_VERIFIED')) {
            throw 'Rust benchmark failed or no test matched'
        }
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
    Pop-Location
}
