[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet("windows","linux")][string]$Platform,
    [Parameter(Mandatory)][string]$Managed,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$RoslynCsc,
    [Parameter(Mandatory)][string]$DotnetHost
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutputDirectory) { throw 'OutputDirectory must be new.' }
if ((Split-Path -Leaf $RoslynCsc) -ne 'csc.dll') { throw 'Pass the installed .NET SDK Roslyn csc.dll.' }
if ((Get-FileHash -LiteralPath $DotnetHost).Hash -cne 'D20CC5CD62FAF6A593A19149CB7B6ECD7D3CE7B06C19E6682767EB09E83FF6A2') { throw 'Dotnet host digest mismatch.' }
if ((Get-FileHash -LiteralPath $RoslynCsc).Hash -cne 'DEB0288D0AADC70BB43BDA943401E7A8E4CD284E2645F90141A91378F9DC493B') { throw 'Compiler digest mismatch.' }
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
$defines = @()
if ($Platform -eq 'linux') {
  $defines = @('-define:PB2_LINUX')
  $expected['mscorlib.dll']='257525B0607CBD8B9A854F5BE1CFCB22AFC89E107A0A2DEF28DCC0E63BAF2EF8'
  $expected['System.dll']='FF0FB321DBC70ABD99C3D425F2D018D90AE06A9C89EB8474813A8C947ABF9238'
  $expected['netstandard.dll']='BF0B7EAC9010B75413E4EC1A07A3453BC6A68EEB8E916FBED7C1F2777841F7C7'
  $expected['Northwood.SCPSL.dll']='29352835DBF07B47942E42EBBA014D81FF4EA1BAB73517FB4A803A3D8AA077DB'
  $expected['Northwood.Versioning.dll']='D07CF70DD623C80F62EE7C329377DA77A9177F86C245E371CFF2F1676DA3A270'
  $expected['UnityEngine.CoreModule.dll']='727FDE30763D4F96161B21358EE050DB79F5A6273884EA59F72D4DB88A3260D7'
  $expected['Mirror.dll']='319C9A576425AD890488CF53D670D77E6C46EA6106A374FA75F7E9AA2BFF941E'
}
$expected['UnityEngine.PhysicsModule.dll'] = if ($Platform -eq 'linux') {'933E4FDBB6AA41D01534C0E1D640140FBC8BCC974BBB11579728D924FDBEC47A'} else {'0126F15EA5A3F210A1F0064BF29508B02A3DD8E662B6D8187D47AF4D8C29F5EC'}
$references = foreach ($name in $expected.Keys) {
  $path = Join-Path $Managed $name
  if ((Get-FileHash -LiteralPath $path).Hash -cne $expected[$name]) { throw "Reference digest mismatch: $name" }
  "-reference:$path"
}
$source = Join-Path $PSScriptRoot 'PB2AuthorityObserver.cs'
$module = Join-Path $PSScriptRoot 'ReadyStateModule.cs'
$glassModule = Join-Path $PSScriptRoot 'GlassReadyModule.cs'
$null = New-Item -ItemType Directory -Path $OutputDirectory
$dll = Join-Path $OutputDirectory 'SLRusted.PB2.AuthorityObserver.dll'
& $DotnetHost $RoslynCsc -noconfig -nostdlib -target:library -optimize+ -deterministic+ -warnaserror+ -langversion:10 "-pathmap:$PSScriptRoot=/src" "-out:$dll" @defines @references $source $module $glassModule (Join-Path $PSScriptRoot '../pb2-world-target8/ExactPath.cs')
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
  scope='compile-only'; platform=$Platform; version='15.0.0-public-beta-2-78f82a89'; steam_build=27538155
  observer_sha256=(Get-FileHash -LiteralPath $dll).Hash; observer_mvid=$mvid
  source_sha256=(Get-FileHash -LiteralPath $source).Hash; module_sha256=[ordered]@{'ReadyStateModule.cs'=(Get-FileHash -LiteralPath $module).Hash;'GlassReadyModule.cs'=(Get-FileHash -LiteralPath $glassModule).Hash}; resolver_sha256=(Get-FileHash (Join-Path $PSScriptRoot '../pb2-world-target8/ExactPath.cs')).Hash; compiler_sha256=(Get-FileHash -LiteralPath $RoslynCsc).Hash
  reference_sha256=$expected
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'build-receipt.json'), ($receipt | ConvertTo-Json -Depth 3), [Text.UTF8Encoding]::new($false))
