[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Managed,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$RoslynCsc
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutputDirectory) { throw 'OutputDirectory must be new.' }
if ((Split-Path -Leaf $RoslynCsc) -ne 'csc.dll') { throw 'Pass the installed .NET SDK Roslyn csc.dll.' }
$expected = [ordered]@{
  'mscorlib.dll'='EAF6B07FD716403E8FEDC054BDD1650142D1DC95D34C01D9485DE97B5A0DD84B'
  'System.dll'='C3C900393EFFD00A0D36F1DFD317FFE0F19744AAD0C3D9C0B10E5F4D5A00BDD7'
  'netstandard.dll'='6AE62E082DC494A2433984177F60CA4DB5FAE69B1F360A8B33754172B310B8C5'
  'Northwood.SCPSL.dll'='06DDFA991973E17487E5382D1010C524A4D0E4200EBCE5D5A4064C8EE470E0F2'
  'Northwood.Versioning.dll'='A3AD8633453AC4FCB803DC1B40502CAEDB0CB7AA431E6EA040A5B3A0941572B3'
  'LabApi.dll'='BB45433C498060DBECD3DD7C3E4BDB5E710D815E05381CCF7B13F11991DB407A'
  'UnityEngine.CoreModule.dll'='2A208074A2131E4C376DECA069ECDD7CD16387658BD3CDD0B04BF9021786FB10'
  'Mirror.dll'='575C65FB0915C23CC5BA0A33FC3940340AAB01B655CA213A8E58CBD88B829DD1'
}
$references = foreach ($name in $expected.Keys) {
  $path = Join-Path $Managed $name
  if ((Get-FileHash -LiteralPath $path).Hash -cne $expected[$name]) { throw "Reference digest mismatch: $name" }
  "-reference:$path"
}
$source = Join-Path $PSScriptRoot 'WeightObserver.cs'
$null = New-Item -ItemType Directory -Path $OutputDirectory
$dll = Join-Path $OutputDirectory 'SLRusted.PB2.WeightObserver.dll'
& dotnet $RoslynCsc -noconfig -nostdlib -target:library -optimize+ -deterministic+ -warnaserror+ -langversion:10 "-pathmap:$PSScriptRoot=/src" "-out:$dll" @references $source
if ($LASTEXITCODE -ne 0) { throw "C# compilation failed: $LASTEXITCODE" }
$stream = [IO.File]::OpenRead($dll)
try {
  $pe = [System.Reflection.PortableExecutable.PEReader]::new($stream)
  try {
    $metadata = [System.Reflection.Metadata.PEReaderExtensions]::GetMetadataReader($pe)
    $mvid = $metadata.GetGuid($metadata.GetModuleDefinition().Mvid).ToString('D')
  } finally { $pe.Dispose() }
} finally { $stream.Dispose() }
$receipt = [ordered]@{
  scope='compile-only'; version='15.0.0-public-beta-2-78f82a89'; steam_build=27538155
  observer_sha256=(Get-FileHash -LiteralPath $dll).Hash; observer_mvid=$mvid
  source_sha256=(Get-FileHash -LiteralPath $source).Hash; compiler_sha256=(Get-FileHash -LiteralPath $RoslynCsc).Hash
  reference_sha256=$expected
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'build-receipt.json'), ($receipt | ConvertTo-Json -Depth 3), [Text.UTF8Encoding]::new($false))
