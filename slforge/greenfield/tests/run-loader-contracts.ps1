[CmdletBinding()]
param(
    [string]$ArtifactsPath = "",
    [string]$Configuration = "Release",
    [string]$Dotnet = "dotnet",
    [string]$SdkVersion = "",
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Selectors
)

$ErrorActionPreference = "Stop"
$project = Join-Path $PSScriptRoot "Host.LoaderContracts\Host.LoaderContracts.csproj"
if (-not (Test-Path -LiteralPath $project)) {
    throw "Missing Host.LoaderContracts project: $project"
}
if ([string]::IsNullOrWhiteSpace($ArtifactsPath)) {
    $ArtifactsPath = Join-Path ([System.IO.Path]::GetTempPath()) "SLForge-LoaderContracts-artifacts"
}
$ArtifactsPath = [System.IO.Path]::GetFullPath($ArtifactsPath)
$feed = Join-Path $ArtifactsPath "feed"
$packages = Join-Path $ArtifactsPath "packages"
New-Item -ItemType Directory -Force -Path $feed, $packages | Out-Null

$env:DOTNET_CLI_TELEMETRY_OPTOUT = "1"
$env:DOTNET_NOLOGO = "1"

$buildArguments = @(
    "build", $project, "-c", $Configuration, "--artifacts-path", $ArtifactsPath,
    "-p:RestoreSources=$feed", "-p:RestorePackagesPath=$packages", "-p:NuGetAudit=false",
    "--disable-build-servers", "-m:1"
)
if ([string]::IsNullOrWhiteSpace($SdkVersion)) {
    & $Dotnet @buildArguments
} else {
    $dotnetRoot = Split-Path -Parent ([System.IO.Path]::GetFullPath($Dotnet))
    $sdkDll = Join-Path $dotnetRoot "sdk\$SdkVersion\dotnet.dll"
    if (-not (Test-Path -LiteralPath $sdkDll)) {
        throw "Missing .NET SDK $SdkVersion at $sdkDll"
    }
    & $Dotnet exec $sdkDll @buildArguments
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$configurationFolder = $Configuration.ToLowerInvariant()
$dll = Join-Path $ArtifactsPath "bin\Host.LoaderContracts\$configurationFolder\Host.LoaderContracts.dll"
if (-not (Test-Path -LiteralPath $dll)) {
    throw "Missing built contract executable: $dll"
}

if ($Selectors -and $Selectors.Count -gt 0) {
    & $Dotnet $dll @Selectors
} else {
    & $Dotnet $dll
}
exit $LASTEXITCODE
