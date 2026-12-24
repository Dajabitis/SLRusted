<#
.SYNOPSIS
    Static guard against [Test] attributes the reflection runner cannot discover.

.DESCRIPTION
    SLForge.NextGen.Tests uses a reflection runner that binds only public instance
    methods with no parameters returning void on non-abstract, non-interface types.
    A test declared on a static class, a static method, a non-public method, a
    method with parameters, a non-void method or an async method would be silently
    absent from the run. This guard parses C# test sources (comments and string
    literals masked) and reports every [Test] occurrence that breaks those rules.

    The guard is intentionally conservative: an attribute it cannot confidently
    resolve to a discoverable synchronous public instance void method is a
    violation, not a pass.

    This file has no param() block so validate.ps1 can dot-source it without
    clobbering its own variables. Run it directly for a manual scan or self-test:

        powershell -NoProfile -File tools/slforge-nextgen/test-discovery-guard.ps1 -TestsRoot <dir>
        powershell -NoProfile -File tools/slforge-nextgen/test-discovery-guard.ps1 -SelfTest

    Direct invocation exits 0 when no violations were found, 1 when violations
    exist, and 2 for an invalid invocation or a failed self-test.

    The self-test writes malformed fixtures only into a unique temporary
    directory, verifies that every bad fixture is rejected (and a good fixture is
    accepted), and removes the directory in a finally block. Nothing is left in
    the repository.
#>

function ConvertTo-TestGuardCSharpCode {
    param([Parameter(Mandatory = $true)][string]$Text)

    # Replace comment and string/char literal content with spaces, preserving
    # newlines so line numbers stay accurate. Preprocessor text is left as-is.
    $chars = $Text.ToCharArray()
    $out = New-Object char[] $chars.Length
    $state = 'Normal'
    for ($i = 0; $i -lt $chars.Length; $i++) {
        $c = $chars[$i]
        $next = if ($i + 1 -lt $chars.Length) { $chars[$i + 1] } else { [char]0 }
        $out[$i] = ' '
        switch ($state) {
            'Normal' {
                if ($c -eq '/' -and $next -eq '/') {
                    $state = 'LineComment'
                    $out[$i] = ' '
                }
                elseif ($c -eq '/' -and $next -eq '*') {
                    $state = 'BlockComment'
                    $out[$i] = ' '
                }
                elseif ($c -eq '@' -and $next -eq '"') {
                    $state = 'VerbatimString'
                    $out[$i] = ' '
                    $i++
                    $out[$i] = ' '
                }
                elseif ($c -eq '"') {
                    $state = 'String'
                    $out[$i] = ' '
                }
                elseif ($c -eq "'") {
                    $state = 'Char'
                    $out[$i] = ' '
                }
                else {
                    $out[$i] = $c
                }
            }
            'LineComment' {
                if ($c -eq "`n" -or $c -eq "`r") {
                    $out[$i] = $c
                    $state = 'Normal'
                }
            }
            'BlockComment' {
                if ($c -eq '*' -and $next -eq '/') {
                    $out[$i] = ' '
                    $i++
                    $out[$i] = ' '
                    $state = 'Normal'
                }
                elseif ($c -eq "`n" -or $c -eq "`r") {
                    $out[$i] = $c
                }
            }
            'String' {
                if ($c -eq '\') {
                    if ($i + 1 -lt $chars.Length) {
                        $i++
                        $out[$i] = ' '
                    }
                }
                elseif ($c -eq '"') {
                    $state = 'Normal'
                }
                elseif ($c -eq "`n" -or $c -eq "`r") {
                    $out[$i] = $c
                }
            }
            'VerbatimString' {
                if ($c -eq '"') {
                    if ($next -eq '"') {
                        $i++
                        $out[$i] = ' '
                    }
                    else {
                        $state = 'Normal'
                    }
                }
                elseif ($c -eq "`n" -or $c -eq "`r") {
                    $out[$i] = $c
                }
            }
            'Char' {
                if ($c -eq '\') {
                    if ($i + 1 -lt $chars.Length) {
                        $i++
                        $out[$i] = ' '
                    }
                }
                elseif ($c -eq "'") {
                    $state = 'Normal'
                }
            }
        }
    }

    return -join $out
}

function Get-TestGuardLineNumber {
    param(
        [Parameter(Mandatory = $true)][string]$Text,
        [Parameter(Mandatory = $true)][int]$Index
    )

    $line = 1
    $limit = [Math]::Min($Index, $Text.Length)
    for ($i = 0; $i -lt $limit; $i++) {
        if ($Text[$i] -eq "`n") { $line++ }
    }

    return $line
}

function Get-TestGuardTypeRanges {
    param([Parameter(Mandatory = $true)][string]$Code)

    $types = New-Object System.Collections.Generic.List[object]
    $typePattern = [regex]'(?<![\w.])(?<kw>class|struct|interface|record)\s+(?<name>[A-Za-z_][A-Za-z0-9_]*)'
    foreach ($match in $typePattern.Matches($Code)) {
        $kw = $match.Groups['kw'].Value
        $name = $match.Groups['name'].Value
        if ($name -in @('class', 'struct', 'interface', 'record')) { continue }

        $kwPos = $match.Index
        $declEnd = $match.Index + $match.Length
        $open = $Code.IndexOf('{', $declEnd)
        $semi = $Code.IndexOf(';', $declEnd)
        $paren = $Code.IndexOf('(', $declEnd)
        # Skip positional records / declarations without a body.
        if ($open -lt 0) { continue }
        if ($semi -ge 0 -and $semi -lt $open) { continue }
        # A primary-constructor parameter list may contain ')' but no '{' before
        # the body; IndexOf('{') still finds the body brace. Nothing to do here.

        $depth = 0
        $close = -1
        for ($i = $open; $i -lt $Code.Length; $i++) {
            if ($Code[$i] -eq '{') { $depth++ }
            elseif ($Code[$i] -eq '}') {
                $depth--
                if ($depth -eq 0) { $close = $i; break }
            }
        }

        if ($close -lt 0) { continue }

        # Modifiers live between the previous member/type boundary and the keyword.
        $boundary = -1
        for ($b = $kwPos - 1; $b -ge 0; $b--) {
            $ch = $Code[$b]
            if ($ch -eq ';' -or $ch -eq '{' -or $ch -eq '}') {
                $boundary = $b
                break
            }
        }

        $prefix = ''
        if ($kwPos -gt $boundary + 1) {
            $prefix = $Code.Substring($boundary + 1, $kwPos - $boundary - 1)
        }

        $prefix = [regex]::Replace($prefix, '(?s)\[[^\]]*\]', ' ')
        $tokens = @([regex]::Matches($prefix, '\b[A-Za-z_][A-Za-z0-9_]*\b') | ForEach-Object { $_.Value })

        $types.Add([pscustomobject]@{
                Name        = $name
                Keyword     = $kw
                Start       = $kwPos
                Open        = $open
                Close       = $close
                IsStatic    = ($tokens -contains 'static')
                IsAbstract  = (($tokens -contains 'abstract') -or $kw -eq 'interface')
                IsInterface = ($kw -eq 'interface')
            })
    }

    return $types
}

function Get-TestDiscoveryViolations {
    <#
    .SYNOPSIS
        Returns a list of strings describing [Test] declarations that the runner
        would not discover or safely execute. An empty result means the scan
        found no problem; it does not prove the code compiles or runs.
    #>
    param(
        [Parameter(Mandatory = $true)][string]$TestsRoot,
        [string]$RepoRoot = ''
    )

    $violations = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $TestsRoot)) {
        $violations.Add("tests root not found: $TestsRoot")
        return $violations
    }

    $files = @(Get-ChildItem -LiteralPath $TestsRoot -Recurse -File -Filter '*.cs' -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '\\(bin|obj)\\' })
    if ($files.Count -eq 0) {
        $violations.Add("no C# test sources under $TestsRoot")
        return $violations
    }

    $declarationPattern = [regex]('^(?<mods>(?:(?:public|private|protected|internal|static|virtual|override|abstract|sealed|async|extern|unsafe|new|partial|readonly)\s+)*)' +
        '(?<ret>[A-Za-z_][A-Za-z0-9_\.]*(?:\s*<[^;{}()]*>)?(?:\s*\[\s*\])*\??)\s+' +
        '(?<name>[A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>]*>)?\s*\((?<params>[^)]*)\)')
    $attributePattern = [regex]'\[\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*\.\s*)*Test(?:Attribute)?\s*(?:\([^)]*\))?\s*\]'

    foreach ($file in $files) {
        $relative = $file.FullName
        if (-not [string]::IsNullOrWhiteSpace($RepoRoot) -and $file.FullName.StartsWith($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $relative = $file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
        }
        else {
            $relative = $file.Name
        }

        $raw = [System.IO.File]::ReadAllText($file.FullName, [System.Text.Encoding]::UTF8)
        $code = ConvertTo-TestGuardCSharpCode -Text $raw
        $types = @(Get-TestGuardTypeRanges -Code $code)

        foreach ($attr in $attributePattern.Matches($code)) {
            $attrPos = $attr.Index
            $line = Get-TestGuardLineNumber -Text $code -Index $attrPos
            $where = "${relative}:${line}"
            $label = $attr.Value -replace '\s+', ' '
            if ($label.Length -gt 80) { $label = $label.Substring(0, 77) + '...' }

            $enclosing = $null
            foreach ($type in $types) {
                if ($type.Open -lt $attrPos -and $attrPos -lt $type.Close) {
                    if ($null -eq $enclosing -or ($type.Close - $type.Open) -lt ($enclosing.Close - $enclosing.Open)) {
                        $enclosing = $type
                    }
                }
            }

            if ($null -eq $enclosing) {
                $violations.Add("${where}: [Test] is not inside a class/struct body; runner cannot discover it")
                continue
            }

            if ($enclosing.IsStatic) {
                $violations.Add("${where}: [Test] is inside static class '$($enclosing.Name)'; the reflection runner skips abstract/static types")
            }
            elseif ($enclosing.IsInterface) {
                $violations.Add("${where}: [Test] is inside interface '$($enclosing.Name)'; the reflection runner skips interfaces")
            }
            elseif ($enclosing.IsAbstract) {
                $violations.Add("${where}: [Test] is inside abstract class '$($enclosing.Name)'; the reflection runner skips abstract types")
            }

            # Skip further stacked attributes after the [Test] attribute.
            $pos = $attrPos + $attr.Length
            while ($true) {
                while ($pos -lt $code.Length -and [char]::IsWhiteSpace($code[$pos])) { $pos++ }
                if ($pos -lt $code.Length -and $code[$pos] -eq '[') {
                    $depthB = 0
                    $endAttr = -1
                    for ($k = $pos; $k -lt $code.Length; $k++) {
                        if ($code[$k] -eq '[') { $depthB++ }
                        elseif ($code[$k] -eq ']') {
                            $depthB--
                            if ($depthB -eq 0) { $endAttr = $k; break }
                        }
                    }
                    if ($endAttr -lt 0) { break }
                    $pos = $endAttr + 1
                    continue
                }
                break
            }

            $tailLength = [Math]::Min(1500, $code.Length - $pos)
            $tail = if ($tailLength -gt 0) { $code.Substring($pos, $tailLength) } else { '' }
            $decl = $declarationPattern.Match($tail)
            if (-not $decl.Success) {
                $violations.Add("${where}: ${label} is not followed by a method declaration (type/property/field or unsupported syntax)")
                continue
            }

            $mods = @([regex]::Matches($decl.Groups['mods'].Value, '\b[A-Za-z_][A-Za-z0-9_]*\b') | ForEach-Object { $_.Value })
            $ret = $decl.Groups['ret'].Value.Trim()
            $name = $decl.Groups['name'].Value
            $params = $decl.Groups['params'].Value.Trim()
            $kind = if ($enclosing.Keyword -eq 'interface') { 'interface' } elseif ($enclosing.Keyword -eq 'struct') { 'struct' } else { 'class' }

            if ($name -in @('class', 'struct', 'interface', 'record', 'enum', 'delegate')) {
                $violations.Add("${where}: [Test] is attached to a type/non-method declaration")
                continue
            }
            if ($mods -notcontains 'public') {
                $violations.Add("${where}: test method '${name}' is not public; runner binds public instance methods only")
            }
            if ($mods -contains 'static') {
                $violations.Add("${where}: test method '${name}' is static; runner binds public instance methods only")
            }
            if ($mods -contains 'abstract') {
                $violations.Add("${where}: test method '${name}' is abstract and has no body to run")
            }
            if ($mods -contains 'extern') {
                $violations.Add("${where}: test method '${name}' is extern; no managed body to run")
            }
            if ($mods -contains 'async') {
                $violations.Add("${where}: test method '${name}' is async; the runner does not await tests")
            }
            if ($ret -ne 'void') {
                $violations.Add("${where}: test method '${name}' returns '${ret}'; runner requires void")
            }
            if ($params.Length -ne 0) {
                $violations.Add("${where}: test method '${name}' takes parameters; runner requires a parameterless method")
            }
        }
    }

    return $violations
}

function Invoke-TestDiscoveryGuardSelfTest {
    <#
    .SYNOPSIS
        Proves the guard rejects known-bad fixtures and accepts a good one. The
        temporary fixture directory is always removed; returns a result object
        with Passed and Detail.
    #>
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('slforge-discovery-guard-' + [guid]::NewGuid().ToString('N'))
    $result = [pscustomobject]@{ Passed = $false; Detail = ''; Violations = $null }
    try {
        New-Item -ItemType Directory -Path (Join-Path $tempRoot 'bad') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $tempRoot 'good') -Force | Out-Null

        $badSource = @'
using System.Threading.Tasks;
namespace SLForge.NextGen.Tests;

public static class BadStaticClass
{
    [Test("BadStaticClass.Runs")]
    public static void Runs() { }

    [Test("BadStaticClass.InstanceMethod")]
    public void InstanceMethod() { }
}

public abstract class BadAbstractClass
{
    [Test("BadAbstractClass.Runs")]
    public void Runs() { }
}

public interface IBadInterface
{
    [Test("IBadInterface.Runs")]
    public void Runs() { }
}

public sealed class BadSignatures
{
    [Test("BadSignatures.NotPublic")]
    void NotPublic() { }

    [Test("BadSignatures.Static")]
    public static void Static() { }

    [Test("BadSignatures.Parameter")]
    public void Parameter(int value) { }

    [Test("BadSignatures.NonVoid")]
    public int NonVoid() => 0;

    [Test("BadSignatures.Async")]
    public async void Async() { await Task.CompletedTask; }

    [Test("BadSignatures.OnProperty")]
    public int Property { get; set; }
}
'@
        Set-Content -LiteralPath (Join-Path $tempRoot 'bad\BadTests.cs') -Value $badSource -Encoding UTF8

        $goodSource = @'
namespace SLForge.NextGen.Tests;

// [Test("Comment.Fake")] public static void FakeInComment() { }
public sealed class GoodTests
{
    private const string Fake = "[Test(\"String.Fake\")] public static void FakeInString() { }";

    [Test("GoodTests.RunsOnce")]
    public void RunsOnce() { }

    [Test("GoodTests.MultilineAttribute")]
    public void MultilineAttribute()
    {
    }
}
'@
        Set-Content -LiteralPath (Join-Path $tempRoot 'good\GoodTests.cs') -Value $goodSource -Encoding UTF8

        $badViolations = @(Get-TestDiscoveryViolations -TestsRoot (Join-Path $tempRoot 'bad'))
        $goodViolations = @(Get-TestDiscoveryViolations -TestsRoot (Join-Path $tempRoot 'good'))

        $expected = @(
            'static class',
            'abstract class',
            'interface',
            'not public',
            'is static',
            'takes parameters',
            'returns',
            'is async',
            'not followed by a method'
        )
        $missing = New-Object System.Collections.Generic.List[string]
        foreach ($needle in $expected) {
            $found = $false
            foreach ($violation in $badViolations) {
                if ($violation -like "*$needle*") { $found = $true; break }
            }
            if (-not $found) { $missing.Add($needle) }
        }

        $ok = ($badViolations.Count -gt 0) -and ($missing.Count -eq 0) -and ($goodViolations.Count -eq 0)
        $detail = "bad fixtures rejected ($($badViolations.Count) violation(s)); good fixture accepted with $($goodViolations.Count) violation(s)"
        if ($missing.Count -gt 0) { $detail += "; missing checks: $($missing -join ', ')" }
        if ($goodViolations.Count -gt 0) { $detail += "; unexpected good-fixture findings: $($goodViolations -join '; ')" }
        $result.Passed = $ok
        $result.Detail = $detail
        $result.Violations = $badViolations
        return $result
    }
    catch {
        $result.Detail = "self-test threw: $($_.Exception.Message)"
        return $result
    }
    finally {
        # Remove-Item can report "Access is denied" for a fresh Windows temp
        # directory in this environment while the .NET directory delete works;
        # try both and retry briefly before declaring cleanup failed.
        for ($attempt = 0; $attempt -lt 6; $attempt++) {
            if (-not (Test-Path -LiteralPath $tempRoot)) { break }
            try {
                [System.IO.Directory]::Delete($tempRoot, $true)
            }
            catch {
                Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
            }
            if (-not (Test-Path -LiteralPath $tempRoot)) { break }
            Start-Sleep -Milliseconds 150
        }
        if (Test-Path -LiteralPath $tempRoot) {
            $result.Detail += "; cleanup failed for $tempRoot"
            $result.Passed = $false
        }
    }
}

# Direct invocation (not dot-sourced). validate.ps1 dot-sources this file and calls
# the functions above, so this block must never run there.
if ($MyInvocation.InvocationName -ne '.') {
    $testsRootArg = $null
    $selfTestArg = $false
    for ($a = 0; $a -lt $args.Count; $a++) {
        switch ($args[$a]) {
            '-TestsRoot' {
                if ($a + 1 -ge $args.Count) { Write-Error '-TestsRoot requires a value'; exit 2 }
                $testsRootArg = [string]$args[++$a]
            }
            '-SelfTest' { $selfTestArg = $true }
            default { Write-Error "Unknown argument: $($args[$a])"; exit 2 }
        }
    }

    if ($selfTestArg) {
        $st = Invoke-TestDiscoveryGuardSelfTest
        if ($st.Passed) { Write-Output "PASS: discovery guard self-test -- $($st.Detail)"; exit 0 }
        Write-Output "FAIL: discovery guard self-test -- $($st.Detail)"; exit 2
    }

    if ([string]::IsNullOrWhiteSpace($testsRootArg)) {
        $repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
        $testsRootArg = Join-Path $repoRoot 'slforge\nextgen\SLForge.NextGen.Tests'
    }

    $violations = @(Get-TestDiscoveryViolations -TestsRoot $testsRootArg)
    if ($violations.Count -eq 0) {
        Write-Output "PASS: all [Test] declarations are discoverable and runnable by the reflection runner."
        exit 0
    }

    foreach ($violation in $violations) { Write-Output "VIOLATION: $violation" }
    Write-Output "FAIL: $($violations.Count) non-discoverable or unsafe [Test] declaration(s)."
    exit 1
}
