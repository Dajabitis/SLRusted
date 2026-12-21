param(
    [Parameter(Mandatory=$true)][string]$Nethost,
    [switch]$TestProfile,
    [switch]$Baseline21,
    [switch]$RequireStableAllocations
)
# Launch in a separate PowerShell process. Uses only local dependencies,
# the existing target, and one matching managed build per checked-out snapshot.
$ErrorActionPreference='Stop'
$previous=@{}
foreach ($name in 'CARGO_TARGET_DIR','SLFORGE_NETHOST','SLRUSTED_STRICT_FIXTURES','CARGO_NET_OFFLINE',
    'CARGO_BUILD_JOBS','DOTNET_CLI_TELEMETRY_OPTOUT','DOTNET_TieredCompilation','RestoreSources','NuGetAudit',
    'SLFORGE_INPROCESS_DIR','SLFORGE_DAMAGE_FIXTURES','SLFORGE_DAMAGE_MATRIX') {
    $previous[$name]=[Environment]::GetEnvironmentVariable($name)
}
Push-Location (Resolve-Path (Join-Path $PSScriptRoot '../..'))
try {
    if (!$env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR='D:\SLRusted-build-cache\target' }
    $env:CARGO_TARGET_DIR=(Resolve-Path -LiteralPath $env:CARGO_TARGET_DIR).Path
    $env:SLFORGE_NETHOST=(Resolve-Path -LiteralPath $Nethost).Path
    if ([IO.Path]::GetFileName($env:SLFORGE_NETHOST) -ine 'nethost.dll') {throw 'Expected nethost.dll'}
    $env:SLRUSTED_STRICT_FIXTURES='1'
    $env:CARGO_NET_OFFLINE='true'
    $env:CARGO_BUILD_JOBS='2'
    $env:DOTNET_CLI_TELEMETRY_OPTOUT='1'
    $env:DOTNET_TieredCompilation='0'
    $env:RestoreSources=(Resolve-Path 'slforge').Path
    $env:NuGetAudit='false'
    if (Test-Path 'damage-source-sha.txt') {
        $revision=(Get-Content 'damage-source-sha.txt' -Raw).Trim()
        if (!$env:SLRUSTED_TEST_DATA) { throw 'Point SLRUSTED_TEST_DATA at extracted data' }
        $data=$env:SLRUSTED_TEST_DATA
        # The same path-relative Cargo fingerprints can be reused across two
        # freshly extracted trees in one physical target. Invalidate the affected
        # *temporary* roots, without cargo clean, future dates or compiler flags.
        if (Test-Path '.git') {throw 'Expected an extracted, not a live checkout'}
        foreach ($rel in 'sl-plugin-api/src/lib.rs','sl-game/src/lib.rs','slforge-inprocess/src/lib.rs',
            'slforge-modules/src/lib.rs','sl-game/tests/custom_items.rs') {
            (Get-Item -LiteralPath "crates/$rel").LastWriteTimeUtc=[DateTime]::UtcNow
        }
    } else {
        $revision=git rev-parse HEAD
        if ($LASTEXITCODE) {throw 'Expected a Git checkout or a prepared snapshot'}
        if (git status --porcelain --untracked-files=normal) { $revision="$revision+worktree" }
        $data=(Resolve-Path 'data').Path
    }
    $version=if ($Baseline21) {21} else {22}
    if (!(Select-String 'crates/slforge-inprocess/src/lib.rs' -Pattern "const MANAGED_ABI_VERSION: i32 = $version;")) {throw 'Wrong source ABI/mode'}
    Write-Output "SLFORGE_MATRIX source=$revision abi=$version testProfile=$TestProfile tiered=0 jobs=2 ns=per-event"
    rustc -V
    dotnet --version
    foreach($path in 'crates/sl-game/tests/custom_items/damage_matrix.rs','slforge/tests/FixturePlugin/DamageCostProbe.cs',
        'slforge/tests/SLForge.SDK.Tests/DamageMatrix.cs','slforge/tests/measure-damage.ps1','Cargo.lock') {
        Write-Output "SLFORGE_SOURCE path=$path sha256=$((Get-FileHash $path).Hash)"
    }
    foreach($file in 'schema/schema.json','world/identities.json','world/mapgen.json','world/roles.json','world/items.json') {
        Write-Output "SLFORGE_FIXTURE path=$file sha256=$((Get-FileHash (Join-Path $data $file)).Hash)"
    }
    $props=@()
    $modes=@('legacy','facade')
    if ($Baseline21) { $props=@('-p:DefineConstants=SLFORGE_BASELINE_21'); $modes=@('legacy') }
    foreach($project in 'slforge/SLForge.InProcess','slforge/tests/FixturePlugin','slforge/tests/SLForge.SDK.Tests'){
        dotnet build $project -c Release -m:2 --nologo @props
        if ($LASTEXITCODE) {throw "dotnet build failed: $project"}
    }
    $env:SLFORGE_INPROCESS_DIR=(Resolve-Path 'slforge/SLForge.InProcess/bin/Release/net8.0').Path
    $env:SLFORGE_DAMAGE_FIXTURES=Join-Path $env:CARGO_TARGET_DIR "slforge-damage/$([guid]::NewGuid())"
    foreach ($mode in $modes) {
        foreach ($n in 0,1,10,100) {
            $id='{0}-{1:D3}' -f $mode,$n
            $dir=Join-Path $env:SLFORGE_DAMAGE_FIXTURES $id
            New-Item -ItemType Directory -Path $dir -Force|Out-Null
            Copy-Item 'slforge/tests/FixturePlugin/bin/Release/net8.0/FixturePlugin.dll' $dir
            $json=@{id=$id;entryAssembly='FixturePlugin.dll';entryType='DamageCostProbe';apiVersion=2} | ConvertTo-Json -Compress
            [IO.File]::WriteAllText((Join-Path $dir 'plugin.json'), $json)
        }
    }
    $env:SLFORGE_DAMAGE_MATRIX='1'
    $managed=dotnet slforge/tests/SLForge.SDK.Tests/bin/Release/net8.0/SLForge.SDK.Tests.dll
    $exitCode=$LASTEXITCODE
    $managed | Write-Output
    if ($exitCode -or !($managed -match 'SLFORGE_MANAGED_MATRIX_VERIFIED')) {throw 'Managed probes failed'}
    $profile=@('--release')
    if ($TestProfile) { $profile=@() }
    $artifacts=cargo test --locked --offline --jobs 2 @profile -p sl-game --test custom_items --no-run --message-format=json
    if ($LASTEXITCODE) {throw 'Driver build failed'}
    $driver=@($artifacts | ForEach-Object {ConvertFrom-Json $_} | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'custom_items' -and $_.executable
    })
    if ($driver.Count -ne 1 -or $driver[0].target.src_path -ine (Resolve-Path 'crates/sl-game/tests/custom_items.rs').Path) {
        throw 'Unexpected probe source'
    }
    $driverHash=(Get-FileHash $driver[0].executable).Hash
    Write-Output "SLFORGE_DRIVER sha256=$driverHash"
    $output=cargo test --locked --offline --jobs 2 @profile -p sl-game --test custom_items -- --ignored --exact damage_matrix::costs --test-threads=1 --nocapture
    $exitCode=$LASTEXITCODE
    $output|Write-Output
    if ((Get-FileHash $driver[0].executable).Hash -ne $driverHash) {throw 'Driver changed after attestation'}
    if ($exitCode -or !($output -match 'SLFORGE_DAMAGE_MATRIX_VERIFIED')) {throw 'Native probes failed'}
    foreach ($mode in $modes) {
        foreach ($n in 0,1,10,100) {
            $id='{0}-{1:D3}' -f $mode,$n
            foreach($path in 'rust','bridge') {
                $rows=@($output -match "SLFORGE_COST path=$path mode=$mode n=$n ")
                if ($rows.Count -ne 1) {throw "Missing or duplicate $path row: $id"}
                if ($RequireStableAllocations -and $rows[0] -notmatch 'requests=0\.0000 native_B=0\.0000 ') {
                    throw "Steady-state native allocation: $id ($path)"
                }
            }
            foreach($path in 'managed-new','managed-reuse') {
                $rows=@($managed -match "SLFORGE_COST path=$path mode=$mode n=$n ")
                if ($rows.Count -ne 1) {throw "Missing or duplicate $path row: $id"}
                if ($RequireStableAllocations) {
                    $limit=if ($path -eq 'managed-new') {104} else {0}
                    if ($rows[0] -notmatch 'managed_B=(\d+)\.000 ' -or [int]$Matches[1] -gt $limit) {
                        throw "Unexpected managed event footprint: $id"
                    }
                }
            }
            $gcs=@($output -match "SLFORGE_GC id=$id ")
            $calls=@($output -match "SLFORGE_CALLS id=$id ")
            if ($gcs.Count -ne 2 -or $calls.Count -ne 1 -or $gcs[1] -notmatch 'measured=(\d+)') {throw "Invalid marker pair: $id"}
            $delta=[long]$Matches[1]
            if ($calls[0] -notmatch 'allocated_sample=(\d+)') {throw "Invalid sample: $id"}
            $bytes=$delta/[double]$Matches[1]
            if ($n -eq 0 -and $bytes -ne 0) {throw "Unexpected idle GC result: $id"}
            Write-Output "SLFORGE_BRIDGE_GC id=$id B=$bytes"
        }
    }
    'SLFORGE_MATRIX_COMPLETE'
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name,$previous[$name]) }
    Pop-Location
}
