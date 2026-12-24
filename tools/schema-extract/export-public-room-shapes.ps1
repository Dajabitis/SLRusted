#requires -Version 7.2
<#
.SYNOPSIS
  Export the public LabAPI Room.Shape enum and qualify the shapes of authored PB2 rooms.
  Metadata only: no game assembly execution, method-body inspection, network or server.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Reference,
    [Parameter(Mandatory)][string]$Mapgen,
    [Parameter(Mandatory)][string]$PrivateDirectory,
    [string]$Cecil = (Join-Path ([Environment]::GetFolderPath('UserProfile')) '.nuget/packages/mono.cecil/0.11.6/lib/netstandard2.0/Mono.Cecil.dll')
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Read-Pinned([string]$Path, [string]$Sha) {
    $bytes = [IO.File]::ReadAllBytes($Path)
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -cne $Sha) {
        throw "Unqualified input: $([IO.Path]::GetFileName($Path))"
    }
    return ,$bytes
}

$version = '15.0.0-public-beta-2-78f82a89'
$pins = [ordered]@{
    inventory = '806784F116F23433E70E079418AC9C6216AF2B4DBF5F7B1CF153B91D052EBD2E'
    version = '455CD12D4D53B10CF619A8EC1B5C3DE724248EBFCC2A2658CCE619CA4ADEA340'
    labapi = 'BB45433C498060DBECD3DD7C3E4BDB5E710D815E05381CCF7B13F11991DB407A'
    game = '06DDFA991973E17487E5382D1010C524A4D0E4200EBCE5D5A4064C8EE470E0F2'
    mapgen = '9E3EB76017B6A8ECEAF08C33FAEE5523618D06ABF0305D309F36B7723B07A39C'
    cecil = '831DCA77470D85CB6FFBEA3072DAA7A3DF5B7C9FCFD9C3F43674A9BE99D4BFCF'
}
$root = Get-Item -LiteralPath $Reference
$output = Get-Item -LiteralPath $PrivateDirectory
if (-not $root.PSIsContainer -or -not $output.PSIsContainer) { throw 'Existing directories required' }
for ($dir = $output; $null -ne $dir; $dir = $dir.Parent) {
    if ($dir.FullName -ieq $root.FullName -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Use an unlinked private output directory outside the reference'
    }
}
$file = Join-Path $output.FullName 'pb2-public-room-shapes.json'
if ([IO.File]::Exists($file)) { throw 'Output already exists' }
[void](Read-Pinned (Join-Path $Reference 'inventory.json') $pins.inventory)
$versionBytes = Read-Pinned (Join-Path $Reference 'version-evidence.json') $pins.version
$evidence = [Text.Encoding]::UTF8.GetString($versionBytes) | ConvertFrom-Json -AsHashtable
if ($evidence.effectiveVersion -cne $version -or $evidence.steamBuildId -ne 27538155) { throw 'Wrong build' }
$map = [Text.Encoding]::UTF8.GetString((Read-Pinned $Mapgen $pins.mapgen)) | ConvertFrom-Json -AsHashtable
$managed = Join-Path $Reference 'SCPSL_Data/Managed'
# Only the pinned metadata-reader library executes. The two game modules are data streams.
[void][Reflection.Assembly]::Load([byte[]](Read-Pinned $Cecil $pins.cecil))
$ls = [IO.MemoryStream]::new((Read-Pinned (Join-Path $managed 'LabApi.dll') $pins.labapi))
$gs = [IO.MemoryStream]::new((Read-Pinned (Join-Path $managed 'Northwood.SCPSL.dll') $pins.game))
$lab = [Mono.Cecil.ModuleDefinition]::ReadModule($ls)
$game = [Mono.Cecil.ModuleDefinition]::ReadModule($gs)
try {
    $room = $lab.GetType('LabApi.Features.Wrappers.Room')
    $property = @($room.Properties | Where-Object Name -ceq 'Shape')
    if (-not $room.IsPublic -or $property.Count -ne 1 -or -not $property[0].GetMethod.IsPublic -or
        $property[0].GetMethod.IsStatic -or $property[0].Parameters.Count -ne 0 -or
        $property[0].PropertyType.Scope.Name -cne 'Northwood.SCPSL' -or
        $property[0].PropertyType.FullName -cne 'MapGeneration.RoomShape') {
        throw 'The verified public instance getter Room.Shape does not have the expected return type'
    }
    $type = $game.GetType($property[0].PropertyType.FullName)
    if (-not $type.IsPublic -or -not $type.IsEnum) { throw 'Not a public room-shape enum' }
    $values = @($type.Fields | Where-Object { $_.IsPublic -and $_.IsStatic -and $_.IsLiteral -and $_.HasConstant } |
        ForEach-Object { [ordered]@{ name = $_.Name; value = [int]$_.Constant } })
    $byValue = @{}
    foreach ($row in $values) {
        if ($byValue.ContainsKey($row.value)) { throw 'Ambiguous room-shape alias' }
        $byValue[$row.value] = $row.name
    }
    function Get-Shape([object]$raw) {
        if (($raw -isnot [int] -and $raw -isnot [long]) -or -not $byValue.ContainsKey([int]$raw)) {
            throw 'Authored shape has no unique public enum member'
        }
        return $byValue[[int]$raw]
    }
    $rooms = @($map.rooms.GetEnumerator() | ForEach-Object {
        [ordered]@{ source = $_.Key; shape = $_.Value.shape; shape_name = Get-Shape $_.Value.shape }
    })
    $index = 0
    $pairs = @($map.pair_definitions | ForEach-Object {
        [ordered]@{ index = $index; shape = $_.shape; shape_name = Get-Shape $_.shape }
        $index++
    })
    $result = [ordered]@{
        format = 'slrusted-pb2-public-room-shapes-v1'; complete_runtime = $false
        build_label = $version; steam_build_id = 27538155; sha256 = $pins
        public_getter = 'LabApi.Features.Wrappers.Room::get_Shape'
        enum = [ordered]@{ name = $type.FullName; values = $values }
        authored_rooms = $rooms; pair_definitions = $pairs
    }
} finally {
    $lab.Dispose(); $game.Dispose(); $ls.Dispose(); $gs.Dispose()
}
$temp = Join-Path $output.FullName ([Guid]::NewGuid().ToString('N') + '.tmp')
try {
    [IO.File]::WriteAllText($temp, (($result | ConvertTo-Json -Depth 8).Replace("`r`n", "`n") + "`n"), [Text.UTF8Encoding]::new($false))
    [IO.File]::Move($temp, $file)
} finally {
    if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
}
Write-Output ("room_shapes={0} authored_rooms={1} pair_definitions={2} complete_runtime=false" -f $values.Count,$rooms.Count,$pairs.Count)
