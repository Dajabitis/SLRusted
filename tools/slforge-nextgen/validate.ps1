<#
.SYNOPSIS
    Lightweight static validation for the SLForge NextGen increment.

.DESCRIPTION
    Runs only source-level checks. It never invokes dotnet, cargo, the game, the
    server, a network service, or git write operations.

    Checks:
      * expected project layout;
      * the Python contract identity validator, when present;
      * zero-dependency project files (no PackageReference);
      * expected ProjectReference graph and net10.0 target;
      * TODO/FIXME/STUB/NotImplementedException markers in runtime sources;
      * namespace prefixes and file naming;
      * suspicious "always true" assertions and test-skip mechanisms;
      * UTF-8 readability of NextGen sources;
      * the required damage-slice test scenario inventory.

    Exit code 0 only when every check passed. Warnings do not fail unless
    -Strict is supplied.

.PARAMETER RepoRoot
    Repository root. Defaults to two directories above this script.

.PARAMETER ReportPath
    Optional path where a Markdown report is written in addition to the console.

.PARAMETER Strict
    Treat warnings as failures.

.EXAMPLE
    pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1
#>
[CmdletBinding()]
param(
    [string]$RepoRoot = '',
    [string]$ReportPath = '',
    [switch]$Strict
)

$ErrorActionPreference = 'Stop'

# Keep the report readable in both PowerShell 5.1 and PowerShell 7 consoles.
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }

if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
else {
    $RepoRoot = (Resolve-Path $RepoRoot).Path
}

$nextGenRoot = Join-Path $RepoRoot 'slforge\nextgen'
$runtimeRoot = Join-Path $nextGenRoot 'SLForge.NextGen.Runtime'
$contractsRoot = Join-Path $nextGenRoot 'SLForge.NextGen.Contracts'
$testsRoot = Join-Path $nextGenRoot 'SLForge.NextGen.Tests'
$pythonValidator = Join-Path $RepoRoot 'tools\slforge-nextgen\validate_contracts.py'
$testProject = Join-Path $testsRoot 'SLForge.NextGen.Tests.csproj'

$discoveryGuardPath = Join-Path $PSScriptRoot 'test-discovery-guard.ps1'
$discoveryGuardAvailable = Test-Path -LiteralPath $discoveryGuardPath
if ($discoveryGuardAvailable) {
    . $discoveryGuardPath
}

$script:checks = New-Object System.Collections.Generic.List[object]

function Add-Check {
    param(
        [Parameter(Mandatory = $true)][string]$Area,
        [Parameter(Mandatory = $true)][ValidateSet('PASS', 'WARN', 'FAIL', 'SKIP')][string]$Status,
        [Parameter(Mandatory = $true)][string]$Message
    )

    $script:checks.Add([pscustomobject]@{
            Area    = $Area
            Status  = $Status
            Message = $Message
        })
}

function Get-CsFiles {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (-not (Test-Path -LiteralPath $Path)) {
        return @()
    }

    return @(Get-ChildItem -LiteralPath $Path -Recurse -File -Filter '*.cs' -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '\\(bin|obj)\\' })
}

function Get-Status {
    param(
        [Parameter(Mandatory = $true)][bool]$Condition,
        [string]$Pass = 'PASS',
        [string]$Fail = 'FAIL'
    )

    if ($Condition) { return $Pass }
    return $Fail
}

function Read-TextFile {
    param([Parameter(Mandatory = $true)][string]$Path)

    try {
        return [System.IO.File]::ReadAllText($Path, (New-Object System.Text.UTF8Encoding($false, $true)))
    }
    catch {
        return $null
    }
}

try {
    $utf8Strict = New-Object System.Text.UTF8Encoding($false, $true)

    # ------------------------------------------------------------------ layout
    Add-Check 'layout' (Get-Status (Test-Path -LiteralPath $runtimeRoot)) "runtime project directory: $runtimeRoot"
    Add-Check 'layout' (Get-Status (Test-Path -LiteralPath $contractsRoot)) "contracts project directory: $contractsRoot"
    Add-Check 'layout' (Get-Status (Test-Path -LiteralPath $testsRoot)) "tests project directory: $testsRoot"
    Add-Check 'layout' (Get-Status (Test-Path -LiteralPath $testProject)) "tests project file: $testProject"

    $solution = Join-Path $nextGenRoot 'SLForge.NextGen.sln'
    Add-Check 'layout' (Get-Status (Test-Path -LiteralPath $solution) -Fail 'WARN') "solution file: $solution"

    # ------------------------------------------------- Python contract validator
    if (Test-Path -LiteralPath $pythonValidator) {
        $python = Get-Command 'python' -ErrorAction SilentlyContinue
        if ($null -eq $python) {
            Add-Check 'contracts' 'WARN' 'tools/slforge-nextgen/validate_contracts.py exists but python was not found on PATH; contract identity check not run.'
        }
        else {
            $validatorOutput = @()
            $validatorExit = -1
            try {
                # -I isolates the validator from user site-packages and PYTHONPATH.
                $validatorOutput = @(& $python.Source -I $pythonValidator 2>&1 | ForEach-Object { $_.ToString() })
                $validatorExit = $LASTEXITCODE
            }
            catch {
                $validatorOutput = @($_.Exception.Message)
                $validatorExit = 1
            }

            if ($validatorExit -eq 0) {
                Add-Check 'contracts' 'PASS' 'Python contract identity validator passed.'
            }
            else {
                $tail = ($validatorOutput | Select-Object -Last 12) -join ' | '
                Add-Check 'contracts' 'FAIL' "Python contract identity validator failed (exit $validatorExit): $tail"
            }
        }
    }
    else {
        Add-Check 'contracts' 'FAIL' "Python contract validator not found: $pythonValidator"
    }

    # ---------------------------------------------------------- forbidden markers
    $forbiddenPatterns = @(
        @{ Name = 'TODO'; Pattern = '\bTODO\b' },
        @{ Name = 'FIXME'; Pattern = '\bFIXME\b' },
        @{ Name = 'HACK'; Pattern = '\bHACK\b' },
        @{ Name = 'STUB'; Pattern = '\bSTUB\b' },
        @{ Name = 'NotImplementedException'; Pattern = 'NotImplementedException' }
    )

    $criticalRoots = @($runtimeRoot, $contractsRoot) | Where-Object { Test-Path -LiteralPath $_ }
    $criticalFiles = @($criticalRoots | ForEach-Object { Get-CsFiles -Path $_ })
    $markerHits = New-Object System.Collections.Generic.List[string]

    foreach ($file in $criticalFiles) {
        $lineNumber = 0
        foreach ($line in [System.IO.File]::ReadLines($file.FullName)) {
            $lineNumber++
            foreach ($pattern in $forbiddenPatterns) {
                if ($line -match $pattern.Pattern) {
                    $relative = $file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
                    $markerHits.Add("${relative}:${lineNumber}: $($pattern.Name)")
                }
            }
        }
    }

    if ($criticalFiles.Count -eq 0) {
        Add-Check 'markers' 'FAIL' 'No C# files found under Runtime/Contracts; cannot check for forbidden markers.'
    }
    elseif ($markerHits.Count -eq 0) {
        Add-Check 'markers' 'PASS' "No TODO/FIXME/HACK/STUB/NotImplementedException markers in $($criticalFiles.Count) runtime+contracts C# file(s)."
    }
    else {
        $sample = ($markerHits | Select-Object -First 20) -join '; '
        Add-Check 'markers' 'FAIL' "$($markerHits.Count) forbidden marker(s) in runtime/contracts critical path: $sample"
    }

    # ----------------------------------------------------- project file checks
    $projectFiles = @(
        (Join-Path $contractsRoot 'SLForge.NextGen.Contracts.csproj'),
        (Join-Path $runtimeRoot 'SLForge.NextGen.Runtime.csproj'),
        $testProject
    )

    foreach ($projectFile in $projectFiles) {
        $name = Split-Path -Leaf $projectFile
        if (-not (Test-Path -LiteralPath $projectFile)) {
            Add-Check 'projects' 'FAIL' "Missing project file: $name"
            continue
        }

        $xml = $null
        try {
            $xml = [xml](Get-Content -LiteralPath $projectFile -Raw)
        }
        catch {
            Add-Check 'projects' 'FAIL' "${name}: not valid XML: $($_.Exception.Message)"
            continue
        }

        # SDK-style project files have no XML namespace; local-name() matches
        # both namespaced and namespace-free project formats.
        $packageRefs = @($xml.SelectNodes('//*[local-name()="PackageReference"]'))
        $projectRefs = @($xml.SelectNodes('//*[local-name()="ProjectReference"]') | ForEach-Object { $_.Include })
        $targets = @($xml.SelectNodes('//*[local-name()="TargetFramework"]') | ForEach-Object { $_.InnerText })

        if ($packageRefs.Count -eq 0) {
            Add-Check 'projects' 'PASS' "${name}: zero PackageReference (no NuGet dependencies)."
        }
        else {
            Add-Check 'projects' 'FAIL' "${name}: $($packageRefs.Count) PackageReference entries found; NextGen must stay dependency-free."
        }

        if ($targets.Count -eq 0) {
            Add-Check 'projects' 'WARN' "${name}: no TargetFramework element found."
        }
        elseif ($targets -contains 'net10.0') {
            Add-Check 'projects' 'PASS' "${name}: targets net10.0."
        }
        else {
            Add-Check 'projects' 'FAIL' "${name}: expected net10.0, found $($targets -join ', ')."
        }

        if ($name -eq 'SLForge.NextGen.Tests.csproj') {
            $needsRuntime = @($projectRefs | Where-Object { $_ -match 'SLForge\.NextGen\.Runtime\.csproj$' }).Count -gt 0
            $needsContracts = @($projectRefs | Where-Object { $_ -match 'SLForge\.NextGen\.Contracts\.csproj$' }).Count -gt 0
            Add-Check 'references' (Get-Status $needsRuntime) 'Tests project references SLForge.NextGen.Runtime.'
            Add-Check 'references' (Get-Status $needsContracts) 'Tests project references SLForge.NextGen.Contracts.'
            Add-Check 'references' 'PASS' ("Tests project ProjectReference(s): " + ($(if ($projectRefs.Count -gt 0) { $projectRefs -join ', ' } else { '<none>' })))
        }

        if ($name -eq 'SLForge.NextGen.Runtime.csproj') {
            $needsContracts = @($projectRefs | Where-Object { $_ -match 'SLForge\.NextGen\.Contracts\.csproj$' }).Count -gt 0
            Add-Check 'references' (Get-Status $needsContracts) 'Runtime project references SLForge.NextGen.Contracts.'
        }
    }

    if (Test-Path -LiteralPath $solution) {
        $solutionText = Get-Content -LiteralPath $solution -Raw
        foreach ($projectName in @('SLForge.NextGen.Contracts', 'SLForge.NextGen.Runtime', 'SLForge.NextGen.Tests')) {
            Add-Check 'references' (Get-Status ($solutionText -match [regex]::Escape($projectName))) "solution includes $projectName"
        }
    }

    # ---------------------------------------------------- namespaces + naming
    $namespaceIssues = New-Object System.Collections.Generic.List[string]
    $namingIssues = New-Object System.Collections.Generic.List[string]
    $encodingIssues = New-Object System.Collections.Generic.List[string]

    $allNextGenFiles = @(Get-ChildItem -LiteralPath $nextGenRoot -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '\\(bin|obj)\\' })

    foreach ($file in $allNextGenFiles) {
        if ($file.Extension -notin @('.cs', '.csproj', '.md', '.json', '.sln')) {
            continue
        }

        try {
            [void]$utf8Strict.GetString([System.IO.File]::ReadAllBytes($file.FullName))
        }
        catch {
            $relative = $file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
            $encodingIssues.Add($relative)
        }
    }

    if ($encodingIssues.Count -eq 0) {
        Add-Check 'encoding' 'PASS' "All $($allNextGenFiles.Count) NextGen text files decode as UTF-8."
    }
    else {
        Add-Check 'encoding' 'FAIL' "Non-UTF-8 file(s): $($encodingIssues -join ', ')"
    }

    foreach ($file in $criticalFiles) {
        $text = Read-TextFile -Path $file.FullName
        if ($null -eq $text) {
            continue
        }

        $relative = $file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
        $baseName = [System.IO.Path]::GetFileNameWithoutExtension($file.Name)
        # Source-generated *.g.cs files use the generator's naming (e.g. Contracts.g.cs)
        # and are exempt from the hand-written PascalCase check.
        if ($file.Name -notmatch '\.g\.cs$' -and $baseName -notmatch '^[A-Za-z][A-Za-z0-9]*$') {
            $namingIssues.Add("${relative}: file name is not PascalCase alphanumeric")
        }

        if ($text -notmatch '(?m)^\s*namespace\s+SLForge\.NextGen(\.|\s|;|\{)') {
            $namespaceIssues.Add("${relative}: does not declare a SLForge.NextGen.* namespace")
        }
    }

    foreach ($file in $testsRoot | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Get-CsFiles -Path $_ }) {
        $text = Read-TextFile -Path $file.FullName
        if ($null -eq $text) {
            continue
        }

        $baseName = [System.IO.Path]::GetFileNameWithoutExtension($file.Name)
        if ($baseName -eq 'Program') {
            # Top-level statement entry point; no namespace declaration is possible.
            continue
        }

        if ($text -notmatch 'namespace\s+SLForge\.NextGen\.Tests') {
            $namespaceIssues.Add("$($file.Name): does not declare namespace SLForge.NextGen.Tests")
        }

        if ($file.Name -notmatch '\.g\.cs$' -and $baseName -notmatch '^[A-Za-z][A-Za-z0-9]*$') {
            $namingIssues.Add("$($file.Name): file name is not PascalCase alphanumeric")
        }
    }

    Add-Check 'naming' (Get-Status ($namespaceIssues.Count -eq 0)) $(if ($namespaceIssues.Count -eq 0) { 'Runtime/contracts/test C# files use the SLForge.NextGen.* namespace prefix.' } else { ($namespaceIssues | Select-Object -First 10) -join '; ' })
    Add-Check 'naming' (Get-Status ($namingIssues.Count -eq 0) -Fail 'WARN') $(if ($namingIssues.Count -eq 0) { 'C# file names are PascalCase.' } else { ($namingIssues | Select-Object -First 10) -join '; ' })

    # ----------------------------------------------------------- test inventory
    $testFiles = @(Get-CsFiles -Path $testsRoot)
    $testMethods = New-Object System.Collections.Generic.List[string]
    $suspicious = New-Object System.Collections.Generic.List[string]

    foreach ($file in $testFiles) {
        $text = Read-TextFile -Path $file.FullName
        if ($null -eq $text) {
            continue
        }

        $relative = $file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
        $lineNumber = 0
        foreach ($line in [System.IO.File]::ReadLines($file.FullName)) {
            $lineNumber++
            if ($line -match '\[\s*Test(Attribute)?\s*(\(|\])') {
                $next = $line
                if ($line -match 'void\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(') {
                    $testMethods.Add($Matches[1])
                }
                elseif ($line -match '\[\s*Test(Attribute)?\s*\(\s*"([^"]+)"') {
                    $testMethods.Add($Matches[2])
                }
            }

            if ($line -match 'Assert\.(True|False)\s*\(\s*(true|false)\s*[,)]') {
                $suspicious.Add("${relative}:${lineNumber}: constant assertion")
            }

            if ($line -match '\[(Fact|Theory|Test|TestMethod)\b' -and $line -match 'Skip\s*=') {
                $suspicious.Add("${relative}:${lineNumber}: test skip marker")
            }

            if ($line -match 'Thread\.Sleep|Task\.Delay\s*\(\s*[0-9]{3,}') {
                $suspicious.Add("${relative}:${lineNumber}: sleep-based timing")
            }
        }
    }

    # A [Test] attribute may sit on the line above the method. Count method
    # declarations that carry the attribute on either the same or prior line.
    $declaredTests = 0
    foreach ($file in $testFiles) {
        $lines = @(Get-Content -LiteralPath $file.FullName)
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -match '\[\s*Test(Attribute)?\s*(\([^\)]*\))?\s*\]') {
                for ($j = $i; $j -lt [Math]::Min($i + 3, $lines.Count); $j++) {
                    if ($lines[$j] -match 'void\s+[A-Za-z_][A-Za-z0-9_]*\s*\(') {
                        $declaredTests++
                        break
                    }
                }
            }
        }
    }

    $testBearingFiles = @($testFiles | Where-Object { (Read-TextFile -Path $_.FullName) -match '\[\s*Test\s*\("' })

    if ($declaredTests -gt 0) {
        Add-Check 'tests' 'PASS' "Found $declaredTests [Test] method(s) across $($testBearingFiles.Count) test-bearing file(s) ($($testFiles.Count) C# files in the tests project). This is a static inventory, not a test run."
    }
    else {
        Add-Check 'tests' 'FAIL' 'No [Test] methods found.'
    }

    if ($suspicious.Count -eq 0) {
        Add-Check 'tests' 'PASS' 'No constant assertions, skip markers or sleep-based timing detected.'
    }
    else {
        Add-Check 'tests' 'FAIL' "Suspicious test constructs: $(($suspicious | Select-Object -First 10) -join '; ')"
    }

    # Automatic discovery guard: a [Test] on a static/abstract class, a static or
    # non-public method, a method with parameters or a non-void/async method is
    # invisible to the reflection runner and would silently reduce the run. The
    # guard also runs a self-test with deliberately malformed fixtures.
    if ($discoveryGuardAvailable) {
        $discoveryViolations = @(Get-TestDiscoveryViolations -TestsRoot $testsRoot -RepoRoot $RepoRoot)
        if ($discoveryViolations.Count -eq 0) {
            Add-Check 'tests' 'PASS' 'Discovery guard: every [Test] is a public instance void method on a non-abstract, non-static, non-interface type.'
        }
        else {
            Add-Check 'tests' 'FAIL' "Discovery guard found $($discoveryViolations.Count) non-discoverable [Test] declaration(s): $(($discoveryViolations | Select-Object -First 10) -join '; ')"
        }

        $guardSelfTest = Invoke-TestDiscoveryGuardSelfTest
        if ($guardSelfTest.Passed) {
            Add-Check 'tests' 'PASS' "Discovery guard self-test: $($guardSelfTest.Detail). Temporary fixtures removed."
        }
        else {
            Add-Check 'tests' 'FAIL' "Discovery guard self-test failed: $($guardSelfTest.Detail)"
        }
    }
    else {
        Add-Check 'tests' 'FAIL' "Discovery guard script not found: $discoveryGuardPath"
    }

    # Required damage-slice scenario markers. Each must appear in a test source
    # file; the TESTING.md coverage matrix maps them to named test cases.
    $requiredScenarioTokens = @(
        'PositiveDamage',
        'AmountModification',
        'Cancel',
        'Stale',
        'RevisionMismatch',
        'Rollback',
        'ExceptionIsolation',
        'StickyCancel',
        'DeterministicOrder',
        'AfterDamageImmutable',
        'NoPostForCancelled',
        'Unload',
        'OwnerThread',
        'RoundEpoch',
        'CommandIdempotency',
        'ContractParity'
    )

    $allTestText = ($testFiles | ForEach-Object { Read-TextFile -Path $_.FullName }) -join "`n"
    $missingScenarios = @($requiredScenarioTokens | Where-Object { $allTestText -notmatch [regex]::Escape($_) })

    if ($missingScenarios.Count -eq 0) {
        Add-Check 'coverage' 'PASS' "All $($requiredScenarioTokens.Count) required scenario markers are present in test sources (static check only)."
    }
    else {
        Add-Check 'coverage' 'FAIL' "Missing required test scenario markers: $($missingScenarios -join ', ')"
    }

    # ------------------------------------------------------ Rust documentation
    $rustTests = Join-Path $RepoRoot 'crates\slforge-nextgen-runtime\tests'
    if (Test-Path -LiteralPath $rustTests) {
        $rustTestFiles = @(Get-ChildItem -LiteralPath $rustTests -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue)
        Add-Check 'contracts' (Get-Status ($rustTestFiles.Count -gt 0) -Fail 'WARN') "Rust runtime tests directory contains $($rustTestFiles.Count) test file(s)."
    }
    else {
        Add-Check 'contracts' 'WARN' "Rust runtime tests directory not found (deferred if the Rust mirror has not landed): $rustTests"
    }

    # ------------------------------------------------------------------ report
    $failCount = @($script:checks | Where-Object { $_.Status -eq 'FAIL' }).Count
    $warnCount = @($script:checks | Where-Object { $_.Status -eq 'WARN' }).Count
    $passCount = @($script:checks | Where-Object { $_.Status -eq 'PASS' }).Count

    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('# SLForge NextGen - static validation report')
    $lines.Add('')
    $lines.Add("- Generated: $((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))")
    $lines.Add("- Repo root: ``$RepoRoot``")
    $lines.Add('- Scope: static source checks only. No build, test execution, game/server, or network was invoked by this script.')
    $lines.Add('')
    $lines.Add('| Area | Status | Detail |')
    $lines.Add('|---|---|---|')
    foreach ($check in $script:checks) {
        $detail = $check.Message.Replace('|', '\|')
        $lines.Add("| $($check.Area) | $($check.Status) | $detail |")
    }
    $lines.Add('')
    $lines.Add("**Summary:** $passCount passed, $warnCount warning(s), $failCount failed.")

    $reportText = ($lines -join [Environment]::NewLine) + [Environment]::NewLine
    Write-Output $reportText

    if (-not [string]::IsNullOrWhiteSpace($ReportPath)) {
        $parent = Split-Path -Parent $ReportPath
        if ($parent -and -not (Test-Path -LiteralPath $parent)) {
            New-Item -ItemType Directory -Path $parent -Force | Out-Null
        }
        [System.IO.File]::WriteAllText($ReportPath, $reportText, (New-Object System.Text.UTF8Encoding($false)))
        Write-Output "Report written to: $ReportPath"
    }

    if ($failCount -gt 0) {
        exit 1
    }
    if ($Strict -and $warnCount -gt 0) {
        exit 1
    }

    exit 0
}
catch {
    Write-Error "Static validation crashed: $($_.Exception.Message)"
    exit 1
}
