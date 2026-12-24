# Requires PowerShell 7. Pinned authored hierarchy only, never live initialization state.
param($Managed, $Cecil, $Order, $Contracts, $OutputPath)
$ErrorActionPreference = 'Stop'
function Assert-Digest($Path, $Digest) {
    if ((Get-FileHash -LiteralPath $Path).Hash -ne $Digest) { throw "Unexpected input $Path" }
}
Assert-Digest $Cecil 831DCA77470D85CB6FFBEA3072DAA7A3DF5B7C9FCFD9C3F43674A9BE99D4BFCF
Assert-Digest $Order 89F2A65305357F74A4333470863ED80DB5B1799F7E31E53DCF19979811E709D4

Assert-Digest $Contracts 378DE288CD4D0F84C6CB1CADC10A1C4BE2FCC2D050B8E86F0E1FA9F977EDDC0C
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
# Only base type and native membership are used for out-of-scope scripts.
$boundary = @{
    'CentralAuth.PlayerAuthenticationManager' = 'authentication'
    'EncryptedChannelManager' = 'channel'
    'Security.PlayerRateLimitHandler' = 'rate-limit'
    'ServerRoles' = 'roles'
    'RemoteAdmin.QueryProcessor' = 'administration'
    'GameConsoleTransmission' = 'console'
    'CheaterReport' = 'reporting'
    'VersionCheck' = 'version'
    'PlayerIpOverride' = 'address'
}
$key = 'resources.assets:78142'
$slots = @()
foreach ($item in $rows[$key]) {
    if ($item.assembly -cin 'Mirror','UnityEngine.UI','Unity.RenderPipelines.Core.Runtime','Unity.RenderPipelines.HighDefinition.Runtime') {
        if ($item.assembly -ceq 'Mirror' -and $item.script -cne 'Mirror.NetworkIdentity') { throw 'Unexpected Mirror script' }
        continue
    }
    if ($item.assembly -cne 'Northwood.SCPSL') { throw 'Unknown Player module' }
    if (!(Test-NetworkType $item.assembly $item.script)) { continue }
    $scope = $boundary[$item.script]
    if (!$scope) {
        if ($item.script -cnotin $known) { throw "Unclassified Player slot $($item.script)" }
        $scope = 'gameplay'
    } elseif ($item.script -cin $known) { throw 'Unexpected scope overlap' }
    $slots += [ordered]@{ index=$slots.Count; scope=$scope; component=$item.component
        script=$item.script; path=$item.path; enabled=$item.enabled }
}
if ($slots.Count -ne 24 -or @($slots | Where-Object scope -eq 'gameplay').Count -ne 15) { throw 'Slot count' }
$report = [ordered]@{ build=27538155; complete_runtime=$false; source_key=$key; slots=$slots }
$file = [IO.File]::Open($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath), 'CreateNew', 'Write')
try {
    $file.Write([Text.Encoding]::UTF8.GetBytes(($report | ConvertTo-Json -Depth 9)))
} finally { $file.Dispose() }
