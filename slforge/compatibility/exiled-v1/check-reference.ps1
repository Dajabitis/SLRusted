# Source type check only. Reads references as metadata; never loads a game/plugin into a host.
[CmdletBinding()]
param([Parameter(Mandatory = $true)][string]$References)
$ErrorActionPreference = 'Stop'
if (!$env:CARGO_TARGET_DIR) { throw 'Set the shared CARGO_TARGET_DIR first.' }
$dotnet = (Get-Command dotnet -CommandType Application | Select-Object -First 1).Source
$sdk = Get-ChildItem (Join-Path (Split-Path $dotnet) 'sdk') -Directory -Filter '8.0.*' |
    Where-Object { $_.Name -match '^8\.0\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw 'Requires .NET SDK 8 and .NET Framework 4.8 reference assemblies.' }
$csc = Join-Path $sdk.FullName 'Roslyn\bincore\csc.dll'
$framework = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies\Microsoft\Framework\.NETFramework\v4.8'
$refs = foreach ($dll in 'mscorlib', 'System', 'System.Core', 'Facades\netstandard') {
    (Resolve-Path -LiteralPath (Join-Path $framework "$dll.dll")).Path
}
$refs += foreach ($dll in 'Exiled.API', 'Exiled.Events', 'Assembly-CSharp', 'LabApi', 'UnityEngine.CoreModule') {
    (Resolve-Path -LiteralPath (Join-Path $References "$dll.dll")).Path
}
foreach ($dll in $refs) {
    $id = [Reflection.AssemblyName]::GetAssemblyName($dll)
    Write-Output "$($id.Name) $($id.Version) $((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash)"
}
$destination = Join-Path $env:CARGO_TARGET_DIR "slforge-source-port/$([guid]::NewGuid())"
New-Item -ItemType Directory -Path $destination | Out-Null
$out = Join-Path $destination 'WelcomeAndCare.Reference.dll'
$inputs = @($refs | ForEach-Object { "/reference:$_" })
& $dotnet $csc /nologo /noconfig /nostdlib+ /target:library /warnaserror+ /deterministic+ /define:EXILED_REFERENCE "/out:$out" @inputs (Join-Path $PSScriptRoot 'WelcomeAndCare.cs')
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $out -PathType Leaf)) { throw 'Legacy source type check failed.' }
Write-Output 'EXILED_REFERENCE_COMPILED=1 (not executed)'
