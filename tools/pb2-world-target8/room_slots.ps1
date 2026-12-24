# Requires PowerShell 7. Pinned authored hierarchy only, never live initialization state.
param($Managed, $Cecil, $Order, $Registration, $Contracts, $OutputPath)
$ErrorActionPreference = 'Stop'
function Assert-Digest($Path, $Digest) {
    if ((Get-FileHash -LiteralPath $Path).Hash -ne $Digest) { throw "Unexpected input $Path" }
}
Assert-Digest $Cecil 831DCA77470D85CB6FFBEA3072DAA7A3DF5B7C9FCFD9C3F43674A9BE99D4BFCF
Assert-Digest $Order 1CAAA9FD767B5371562DD844D417BD857FBB02B8B88DFF1F0EDB2195046BC69B
Assert-Digest $Registration 25C2054BDBF3D0E794C4CE60C77DC3D492F06FA57DE027687B0BA9E9022C85E9
Assert-Digest $Contracts 3441E22E0F398A39AE7BEF5FBD760EAE17CB445E82D8B26745C2DBC947C0A9DC
$data = Get-Content -Raw $Contracts | ConvertFrom-Json
Add-Type -Path $Cecil
$modules = @{}
foreach ($item in $data.inputs) {
    $path = Join-Path $Managed $item.name
    Assert-Digest $path $item.sha256
    $modules[$item.name] = [Mono.Cecil.ModuleDefinition]::ReadModule($path)
}
$orderData = Get-Content -Raw $Order | ConvertFrom-Json -AsHashtable
$rows = $orderData.rows
$known = $data.contracts.behaviours.name
$cache = @{}
function Test-NetworkType($AssemblyName, $Name) {
    if ($cache.ContainsKey("$AssemblyName/$Name")) { return $cache["$AssemblyName/$Name"] }
    $module = $modules["$AssemblyName.dll"]
    $type = $module.GetType($Name)
    while ($true) {
        if (!$type) { throw "Missing type $Name" }
        $base = $type.BaseType.GetElementType()
        if ($base.Scope.Name -eq "Northwood.SCPSL") { $module = $modules["Northwood.SCPSL.dll"] }
        elseif ($base.Scope.Name -ne $module.Name) { break }
        $type = $module.GetType($base.FullName)
    }
    if ($base.FullName -cnotin 'UnityEngine.MonoBehaviour','Mirror.NetworkBehaviour') {
        throw "Unknown ancestry $Name"
    }
    $cache["$AssemblyName/$Name"] = $base.FullName -ceq 'Mirror.NetworkBehaviour'
    return $cache["$AssemblyName/$Name"]
}
$result = foreach ($room in (Get-Content -Raw $Registration | ConvertFrom-Json).rows) {
    $key = $room.source_key
    if (!$rows.Contains($key)) { throw "Unknown owner $key" }
    $detail = $orderData.details[$key]
    $waypoint = $false
    $issues = @()
    $slots = @()
    foreach ($entry in $rows[$key]) {
        $id, $assembly, $name = $entry
        if ($assembly -ceq 'Mirror' -and $name -ceq 'Mirror.NetworkIdentity') {
            if ("sharedassets2.assets:$id" -cne $key) { $issues += 'nested identity' }
        } elseif ($assembly -cin 'Northwood.SCPSL','Assembly-CSharp') {
            if ($name -ceq "RelativePositioning.NetIdWaypoint") { $waypoint = $true }
            if (Test-NetworkType $assembly $name) {
                if ($name -cnotin $known) { $issues += "outside contracts $name" }
                $attached = $detail.attachments[[string]$id]
                $slots += [ordered]@{ component = $id; assembly = $assembly; type = $name; path = $attached.path; enabled = $attached.enabled }
            }
        } elseif ($assembly -cnotin 'UnityEngine.UI','Unity.TextMeshPro','Unity.RenderPipelines.HighDefinition.Runtime') {
            $issues += "unclassified $assembly/$name"
        }
    }
    if (!$slots.Count) { $issues += 'no classified behaviour' }
    [ordered]@{ source_key = $key; authored_asset_id = $room.authored_asset_id
        reserved_candidates = $room.reserved_effective_ids_by_possible_duplicate
        object = $detail.object; local_scale = $detail.local_scale; local_rotation = $detail.local_rotation
        local_position = $detail.local_position; subtree_has_waypoint = $waypoint
        ordered_components = $slots; issues = $issues }
}
if ($result.Count -ne 396) { throw 'Room count mismatch' }
$report = [ordered]@{ build = 27538155; complete_runtime = $false; rows = $result }
$file = [IO.File]::Open($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath), 'CreateNew', 'Write')
try {
    $file.Write([Text.Encoding]::UTF8.GetBytes(($report | ConvertTo-Json -Depth 9)))
} finally { $file.Dispose() }
