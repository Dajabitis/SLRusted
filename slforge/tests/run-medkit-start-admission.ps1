param(
    [Parameter(Mandatory = $true)][string]$Nethost,
    [Parameter(Mandatory = $true)][string]$Data,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{40}$')][string]$SourceCommit
)
# One Windows embedded .NET/Session fixture. No sockets or game executable.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location -LiteralPath $repo
$previous = @{}
foreach ($name in 'SLFORGE_NETHOST', 'SLFORGE_MEDKIT_START_HOST', 'SLFORGE_MEDKIT_START_CASES',
    'SLFORGE_MEDKIT_START_TRACE', 'SLFORGE_MEDKIT_START_SOURCE', 'SLRUSTED_TEST_DATA',
    'SLRUSTED_STRICT_FIXTURES', 'DOTNET_CLI_TELEMETRY_OPTOUT',
    'DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE', 'DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
try {
    if ((git rev-parse HEAD) -ne $SourceCommit -or (git status --porcelain)) {
        throw 'Use the exact clean composed source containing both the bridge and this fixture.'
    }
    if ((Get-PSDrive C).Free -lt 25GB -or (Get-PSDrive D).Free -lt 50GB) {
        throw 'Preserve at least 25 GiB on C: and 50 GiB on D:.'
    }
    if (Get-Process cargo,rustc,dotnet,clippy-driver,MSBuild,VBCSCompiler -ErrorAction SilentlyContinue) {
        throw 'A compilation is already active. Acquire the single shared build slot first.'
    }
    if (!$env:CARGO_TARGET_DIR) { throw 'Set the existing shared CARGO_TARGET_DIR first.' }
    $target = (Resolve-Path -LiteralPath $env:CARGO_TARGET_DIR).Path
    if ($target -ine 'D:\SLRusted-build-cache\target') { throw 'Use the existing shared Cargo target.' }
    $env:SLFORGE_NETHOST = (Resolve-Path -LiteralPath $Nethost).Path
    if ([IO.Path]::GetFileName($env:SLFORGE_NETHOST) -ine 'nethost.dll') { throw 'Expected local nethost.dll.' }
    $env:SLRUSTED_TEST_DATA = (Resolve-Path -LiteralPath $Data).Path
    foreach ($file in 'schema/schema.json','world/identities.json','world/mapgen.json','world/roles.json','world/items.json') {
        $path = Join-Path $env:SLRUSTED_TEST_DATA $file
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $file" }
        Write-Output "fixture $file SHA256=$((Get-FileHash -LiteralPath $path).Hash)"
    }
    $env:SLRUSTED_STRICT_FIXTURES = '1'
    $env:SLFORGE_MEDKIT_START_SOURCE = $SourceCommit
    $env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
    $env:DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE = '1'
    $env:DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER = '1'
    $rustHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
    if (!(Test-Path -LiteralPath (Join-Path $rustHome 'toolchains/1.99.1-x86_64-pc-windows-msvc/bin/cargo.exe') -PathType Leaf)) {
        throw 'Rust 1.99.1 x64 MSVC must already be installed.'
    }

    $run = Join-Path $target "managed-medkit-start/$([guid]::NewGuid().ToString('N'))"
    if (Test-Path -LiteralPath $run) { throw 'Fixture directory already exists.' }
    [void][IO.Directory]::CreateDirectory($run)
    $managed = Join-Path $run 'managed'
    $feed = Join-Path $run 'empty-feed'
    $packages = Join-Path $run 'packages'
    $env:SLFORGE_MEDKIT_START_CASES = Join-Path $run 'cases'
    $env:SLFORGE_MEDKIT_START_TRACE = Join-Path $run 'trace'
    New-Item -ItemType Directory -Path $feed,$packages,$env:SLFORGE_MEDKIT_START_CASES,$env:SLFORGE_MEDKIT_START_TRACE | Out-Null
    $nuget = Join-Path $run 'NuGet.Config'
    $encoding = [Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText($nuget,
        '<configuration><packageSources><clear /></packageSources><fallbackPackageFolders><clear /></fallbackPackageFolders></configuration>',
        $encoding)
    Write-Output "managed fixture SOURCE=$SourceCommit evidence=$run"
    $props = @("-p:ArtifactsPath=$managed", '-p:ImportDirectoryBuildProps=false',
        '-p:ImportDirectoryBuildTargets=false', '-p:ImportDirectoryPackagesProps=false')
    # The checkout intentionally lacks global.json, and Windows may have newer
    # .NET SDKs. Pin only this fresh launcher directory, not the repository.
    [IO.File]::WriteAllText((Join-Path $run 'global.json'),
        '{"sdk":{"version":"8.0.419","rollForward":"disable","allowPrerelease":false}}', $encoding)
    Push-Location -LiteralPath $run
    try {
        if ((dotnet --version) -ne '8.0.419' -or $LASTEXITCODE) { throw 'Use the already installed .NET SDK 8.0.419.' }
        foreach ($project in 'slforge/SLForge.InProcess/SLForge.InProcess.csproj',
            'slforge/tests/MedkitStartAdmissionFixture/MedkitStartAdmissionFixture.csproj') {
            $projectPath = Join-Path $repo $project
            dotnet restore $projectPath --configfile $nuget --source $feed --packages $packages --no-cache --disable-parallel -p:NuGetAudit=false -p:Configuration=Release @props
            if ($LASTEXITCODE) { throw "Local restore failed for $project" }
            dotnet build $projectPath --no-restore -c Release --nologo -m:2 -nodeReuse:false -p:UseSharedCompilation=false "-p:SourceRevisionId=$SourceCommit" @props
            if ($LASTEXITCODE) { throw "Build failed for $project" }
        }
    } finally { Pop-Location }
    $env:SLFORGE_MEDKIT_START_HOST = (Resolve-Path (Join-Path $managed 'bin/SLForge.InProcess/release')).Path
    $probe = Join-Path $managed 'bin/MedkitStartAdmissionFixture/release/MedkitStartAdmissionFixture.dll'
    foreach ($id in 'medkit-start-absent','medkit-start-rule','medkit-start-throw','medkit-start-owner-control') {
        $plugin = Join-Path $env:SLFORGE_MEDKIT_START_CASES $id
        New-Item -ItemType Directory -Path $plugin | Out-Null
        Copy-Item -LiteralPath $probe -Destination $plugin
        $manifest = @{
            id = $id; entryAssembly = 'MedkitStartAdmissionFixture.dll';
            entryType = 'MedkitStartAdmissionFixture'; apiVersion = 2
        } | ConvertTo-Json -Compress
        [IO.File]::WriteAllText((Join-Path $plugin 'plugin.json'), $manifest, $encoding)
    }
    foreach ($leaf in 'SLForge.InProcess.dll','SLForge.InProcess.runtimeconfig.json','SLForge.InProcess.deps.json','SLForge.SDK.dll') {
        $file = Join-Path $env:SLFORGE_MEDKIT_START_HOST $leaf
        Write-Output "$leaf SHA256=$((Get-FileHash -LiteralPath $file).Hash)"
    }
    Write-Output "nethost.dll SHA256=$((Get-FileHash -LiteralPath $env:SLFORGE_NETHOST).Hash)"
    Write-Output "MedkitStartAdmissionFixture.dll SHA256=$((Get-FileHash -LiteralPath $probe).Hash)"

    $name = 'medkit_start_admission::managed_stock_medkit_admission_retries_same_serial'
    $result = cargo +1.99.1 test --locked --offline --jobs 2 -p sl-game --test custom_items -- --ignored --exact $name --test-threads 1 --nocapture
    $code = $LASTEXITCODE
    $result | Tee-Object -FilePath (Join-Path $run 'cargo-stdout.txt')
    if ($code -or !($result -match "SLFORGE_MANAGED_MEDKIT_START=ok source=$SourceCommit") -or
        !($result -match '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Real Medkit start check failed or the exact test did not run.'
    }
} finally {
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
    Pop-Location
}
