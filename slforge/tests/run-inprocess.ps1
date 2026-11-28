param([Parameter(Mandatory = $true)][string]$Nethost)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$previousDir = $env:SLFORGE_INPROCESS_DIR
$previousNethost = $env:SLFORGE_NETHOST
Push-Location $root
try {
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    dotnet build slforge/SLForge.InProcess/SLForge.InProcess.csproj -c Release --nologo
    if ($LASTEXITCODE -ne 0) { throw 'Managed component build failed' }
    $env:SLFORGE_INPROCESS_DIR = (Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0').Path
    cargo test -p slforge-inprocess -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'In-process test failed' }
    cargo run --release -p slforge-inprocess --bin ffi-bench -- $env:SLFORGE_NETHOST $env:SLFORGE_INPROCESS_DIR
    if ($LASTEXITCODE -ne 0) { throw 'FFI benchmark failed' }
} finally {
    $env:SLFORGE_INPROCESS_DIR = $previousDir
    $env:SLFORGE_NETHOST = $previousNethost
    Pop-Location
}
