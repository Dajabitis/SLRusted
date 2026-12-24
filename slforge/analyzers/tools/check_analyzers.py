#!/usr/bin/env python3
"""Static contract checks for slforge/analyzers (DX-02).

Standard library only. No dotnet, NuGet, network, or game process is started. This is the
lightweight check allowed by ARCHITECTURE.md section 3.3 while the analyzer build/test is
queued under Q-DX-03. It validates the source-level contract:

  * stable SLFDEV ids, categories, severity and PROVEN/HEURISTIC tags;
  * release-tracking entries, rule pages, help-link paths and fixture markers;
  * test classes and harness presence (the real analyzer run is queued);
  * dependency/license notes and absence of production references.

Usage (from the repository root):
    python slforge/analyzers/tools/check_analyzers.py
    python slforge/analyzers/tools/check_analyzers.py --json
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ANALYZERS_DIR = Path(__file__).resolve().parents[1]
REPO_ROOT = ANALYZERS_DIR.parents[1]
ANALYZER_PROJECT = ANALYZERS_DIR / "SLForge.Analyzers"
TEST_PROJECT = ANALYZERS_DIR / "SLForge.Analyzers.Tests"
RULES_DOCS = ANALYZERS_DIR / "docs" / "rules"
FIXTURES = TEST_PROJECT / "Fixtures"

EXPECTED = {
    "SLFDEV0001": {"classification": "PROVEN", "category": "Reliability", "fixture": "BlockingInGameCallback"},
    "SLFDEV0002": {"classification": "HEURISTIC", "category": "Threading", "fixture": "OwnerThreadAccess"},
    "SLFDEV0003": {"classification": "PROVEN", "category": "Lifetime", "fixture": "StaleHandleStorage"},
    "SLFDEV0004": {"classification": "PROVEN", "category": "Lifetime", "fixture": "SubscriptionLifetime"},
    "SLFDEV0005": {"classification": "HEURISTIC", "category": "Compatibility", "fixture": "UnsupportedSdkCapability"},
    "SLFDEV0006": {"classification": "PROVEN", "category": "Safety", "fixture": "RiskyOperationInEventHandler"},
    "SLFDEV0007": {"classification": "PROVEN", "category": "Reliability", "fixture": "AsyncVoidCallback"},
}

ALLOWED_CATEGORIES = {"Reliability", "Threading", "Lifetime", "Compatibility", "Safety"}
EXPECTED_FIXTURES = set(v["fixture"] for v in EXPECTED.values()) | {"CleanPlugin"}
HELP_PREFIX = "https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/"

DEPENDENCIES = [
    ("Microsoft.CodeAnalysis.CSharp", "4.8.0", "MIT"),
    ("Microsoft.CodeAnalysis.Analyzers", "3.3.4", "MIT"),
    ("Microsoft.NET.Test.Sdk", "17.11.1", "MIT"),
    ("xunit", "2.9.2", "Apache-2.0"),
    ("xunit.runner.visualstudio", "2.8.2", "Apache-2.0"),
]


class Report:
    def __init__(self) -> None:
        self.passed = 0
        self.failed = 0
        self.failures: list[dict] = []
        self.checks: list[dict] = []

    def check(self, ok: bool, name: str, detail: str = "") -> bool:
        self.checks.append({"name": name, "ok": bool(ok), "detail": detail})
        if ok:
            self.passed += 1
        else:
            self.failed += 1
            self.failures.append({"name": name, "detail": detail})
        return ok

    def render_text(self) -> str:
        lines = []
        for item in self.checks:
            status = "PASS" if item["ok"] else "FAIL"
            line = f"{status}  {item['name']}"
            if item["detail"]:
                line += f" -- {item['detail']}"
            lines.append(line)
        lines.append("")
        lines.append(f"Summary: {self.passed} passed, {self.failed} failed")
        return "\n".join(lines)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8-sig")


def descriptor_tables(analyzer_dir: Path) -> dict[str, dict[str, str]]:
    """Parse SlfDevRules.Create calls and DiagnosticIds constants without a C# compiler."""
    ids_src = read(analyzer_dir / "DiagnosticIds.cs")
    rules_src = read(analyzer_dir / "SlfDevRules.cs")

    id_by_const = dict(re.findall(r'public const string (\w+) = "(SLFDEV\d{4})";', ids_src))
    pattern = re.compile(
        r"public static readonly DiagnosticDescriptor (\w+) = Create\(\s*"
        r"DiagnosticIds\.(\w+),\s*"
        r'title: "([^"]+)",\s*'
        r'messageFormat: "([^"]+)",\s*'
        r"category: (\w+),\s*"
        r"severity: DiagnosticSeverity\.(\w+),\s*"
        r"classification: (\w+),",
        re.S,
    )
    result: dict[str, dict[str, str]] = {}
    for match in pattern.finditer(rules_src):
        var, const_name, title, message, category, severity, classification = match.groups()
        result[var] = {
            "var": var,
            "id": id_by_const.get(const_name, ""),
            "title": title,
            "message": message,
            "category": category.removeprefix("Category"),
            "severity": severity,
            "classification": {"Proven": "PROVEN", "Heuristic": "HEURISTIC"}.get(classification, classification),
        }
    return result


def run_checks(report: Report) -> None:
    # --- Layout ---------------------------------------------------------
    for name, path in [
        ("README.md exists", ANALYZERS_DIR / "README.md"),
        ("RULE-CATALOG.md exists", ANALYZERS_DIR / "RULE-CATALOG.md"),
        ("THIRD-PARTY-NOTICES.md exists", ANALYZERS_DIR / "THIRD-PARTY-NOTICES.md"),
        ("docs/rules/README.md exists", RULES_DOCS / "README.md"),
        ("analyzer csproj exists", ANALYZER_PROJECT / "SLForge.Analyzers.csproj"),
        ("tests csproj exists", TEST_PROJECT / "SLForge.Analyzers.Tests.csproj"),
        ("test harness exists", TEST_PROJECT / "AnalyzerTestHarness.cs"),
    ]:
        report.check(path.exists(), name)

    # --- Catalog --------------------------------------------------------
    ids_src = read(ANALYZER_PROJECT / "DiagnosticIds.cs") if (ANALYZER_PROJECT / "DiagnosticIds.cs").exists() else ""
    rules_src = read(ANALYZER_PROJECT / "SlfDevRules.cs") if (ANALYZER_PROJECT / "SlfDevRules.cs").exists() else ""

    ids_in_source = set(re.findall(r'"SLFDEV\d{4}"', ids_src))
    ids_in_source = {value.strip('"') for value in ids_in_source}
    report.check(ids_in_source == set(EXPECTED), "DiagnosticIds.cs declares exactly the expected ids",
                 f"found={sorted(ids_in_source)}")

    tables = descriptor_tables(ANALYZER_PROJECT) if (ANALYZER_PROJECT / "SlfDevRules.cs").exists() else {}
    report.check(len(tables) == len(EXPECTED), "SlfDevRules.cs has one Create descriptor per rule", f"found={len(tables)}")

    catalog_ids = {}
    for info in tables.values():
        catalog_ids[info["id"]] = info

    report.check(set(catalog_ids) == set(EXPECTED), "descriptor ids match the expected catalog",
                 f"found={sorted(catalog_ids)}")
    for rule_id, expected in EXPECTED.items():
        info = catalog_ids.get(rule_id)
        if not report.check(info is not None, f"{rule_id} descriptor exists"):
            continue
        report.check(info["classification"] == expected["classification"],
                     f"{rule_id} classification is {expected['classification']}",
                     f"found={info['classification']}")
        report.check(info["category"] == expected["category"],
                     f"{rule_id} category is {expected['category']}", f"found={info['category']}")
        report.check(info["severity"] == "Warning", f"{rule_id} severity is Warning", f"found={info['severity']}")
        report.check(bool(info["title"].strip()), f"{rule_id} title is not empty")
        report.check(bool(info["message"].strip()), f"{rule_id} message is not empty")

    report.check(rules_src.count("description:") == len(EXPECTED) + 1,
                 "every descriptor has a description", f"count={rules_src.count('description:')}")
    report.check(rules_src.count("isEnabledByDefault: true") == 1,
                 "the shared descriptor helper enables rules by default")
    report.check(rules_src.count("helpLinkUri: DiagnosticIds.HelpLink(id)") == 1,
                 "descriptor help links are built from DiagnosticIds.HelpLink")
    report.check(rules_src.count("customTags: new[] { classification }") == 1,
                 "descriptor tags use the classification value")
    report.check("category," in rules_src and "private static DiagnosticDescriptor Create(" in rules_src,
                 "descriptor catalog has a shared Create helper")
    report.check(
        re.search(r"All\s*=\s*ImmutableArray\.Create\((.*?)\);", rules_src, re.S) is not None
        and all(v in re.search(r"All\s*=\s*ImmutableArray\.Create\((.*?)\);", rules_src, re.S).group(1) for v in
                ("BlockingInGameCallback", "OwnerThreadAccess", "StaleHandleStorage", "SubscriptionLifetime",
                 "UnsupportedSdkCapability", "RiskyOperationInEventHandler", "AsyncVoidCallback")),
        "SlfDevRules.All exposes all seven descriptors",
    )
    report.check(HELP_PREFIX in ids_src, "help-link base points at the analyzer rule docs directory")

    # --- Analyzer sources ----------------------------------------------
    rule_files = sorted((ANALYZER_PROJECT / "Rules").glob("*.cs")) if (ANALYZER_PROJECT / "Rules").exists() else []
    report.check(len(rule_files) == len(EXPECTED), "one analyzer source file per rule", f"found={len(rule_files)}")
    analyzer_count = 0
    for path in rule_files:
        src = read(path)
        analyzer_count += src.count("[DiagnosticAnalyzer(LanguageNames.CSharp)]")
        report.check("SupportedDiagnostics" in src, f"{path.name} exposes SupportedDiagnostics")
        report.check("ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None)" in src,
                     f"{path.name} excludes generated code")
        report.check("EnableConcurrentExecution()" in src, f"{path.name} enables concurrent execution")
    report.check(analyzer_count == len(EXPECTED), "each rule file has one [DiagnosticAnalyzer]", f"found={analyzer_count}")
    report.check(all("[DiagnosticAnalyzer" in read(p) for p in (ANALYZER_PROJECT / "Rules").glob("*.cs")),
                 "all rule source files are analyzer classes") if rule_files else None

    main_sources = list(ANALYZER_PROJECT.glob("*.cs")) + rule_files
    sdk_using = [p.name for p in main_sources if re.search(r"using\s+SLForge\.SDK\b", read(p))]
    report.check(not sdk_using, "analyzer assembly has no compile-time SLForge.SDK namespace import", str(sdk_using))
    main_csproj = read(ANALYZER_PROJECT / "SLForge.Analyzers.csproj") if (ANALYZER_PROJECT / "SLForge.Analyzers.csproj").exists() else ""
    report.check("SLForge.SDK" not in main_csproj, "analyzer csproj does not reference SLForge.SDK")
    report.check("netstandard2.0" in main_csproj, "analyzer targets netstandard2.0")

    # --- Release tracking ----------------------------------------------
    for name in ("AnalyzerReleases.Shipped.md", "AnalyzerReleases.Unshipped.md"):
        path = ANALYZER_PROJECT / name
        report.check(path.exists(), f"{name} exists")
    tracked_ids = set()
    for name in ("AnalyzerReleases.Shipped.md", "AnalyzerReleases.Unshipped.md"):
        path = ANALYZER_PROJECT / name
        if path.exists():
            tracked_ids |= set(re.findall(r"SLFDEV\d{4}", read(path)))
    report.check(set(EXPECTED).issubset(tracked_ids), "all rule ids are in the Roslyn release-tracking files",
                 f"missing={sorted(set(EXPECTED) - tracked_ids)}")

    # --- Rule pages and fixture links ----------------------------------
    for rule_id, expected in EXPECTED.items():
        path = RULES_DOCS / f"{rule_id}.md"
        if not report.check(path.exists(), f"{rule_id} rule page exists", str(path.name)):
            continue
        doc = read(path)
        report.check(f"`{rule_id}`" in doc, f"{rule_id} rule page names its id")
        report.check(f"**Classification:** {expected['classification']}" in doc,
                     f"{rule_id} rule page states {expected['classification']}")
        report.check(f"**Severity:** Warning" in doc, f"{rule_id} rule page states Warning severity")
        report.check(f"**Category:** {expected['category']}" in doc, f"{rule_id} rule page states category")
        report.check(f"{HELP_PREFIX}{rule_id}.md" in doc, f"{rule_id} rule page carries the help link")
        fixture = expected["fixture"]
        report.check(f"Fixtures/{fixture}.cs" in doc, f"{rule_id} rule page links to its fixture")
        report.check((FIXTURES / f"{fixture}.cs").exists(), f"{rule_id} fixture file exists")

    rules_index = read(RULES_DOCS / "README.md") if (RULES_DOCS / "README.md").exists() else ""
    report.check(all(rule_id in rules_index for rule_id in EXPECTED), "docs/rules/README.md indexes every rule")

    # --- Fixtures and markers ------------------------------------------
    fixture_files = sorted(FIXTURES.glob("*.cs")) if FIXTURES.exists() else []
    fixture_names = {p.stem for p in fixture_files}
    report.check(fixture_names == EXPECTED_FIXTURES, "fixture set matches the catalog plus CleanPlugin",
                 f"found={sorted(fixture_names)}")

    marker_pattern = re.compile(r"//\s*EXPECT:\s*(SLFDEV\d{4})")
    markers_by_fixture: dict[str, set[str]] = {}
    for path in fixture_files:
        found = set()
        for line in read(path).splitlines():
            found.update(marker_pattern.findall(line))
        markers_by_fixture[path.stem] = found

    all_markers = set().union(*markers_by_fixture.values()) if markers_by_fixture else set()
    report.check(set(EXPECTED).issubset(all_markers), "every rule has at least one // EXPECT marker",
                 f"missing={sorted(set(EXPECTED) - all_markers)}")
    report.check(all_markers.issubset(set(EXPECTED)), "fixtures do not mark unknown rule ids",
                 f"extra={sorted(all_markers - set(EXPECTED))}")
    for rule_id, expected in EXPECTED.items():
        report.check(rule_id in markers_by_fixture.get(expected["fixture"], set()),
                     f"{rule_id} marker appears in {expected['fixture']}.cs")
    report.check(markers_by_fixture.get("CleanPlugin", set()) == set(),
                 "CleanPlugin fixture has no diagnostic markers")

    # --- Test classes ---------------------------------------------------
    behavior = TEST_PROJECT / "DiagnosticBehaviorTests.cs"
    contract = TEST_PROJECT / "DiagnosticContractTests.cs"
    for path in (behavior, contract):
        if report.check(path.exists(), f"{path.name} exists"):
            src = read(path)
            report.check("[Fact]" in src or "[Theory]" in src, f"{path.name} has test methods")
    behavior_src = read(behavior) if behavior.exists() else ""
    report.check(all(rule_id in behavior_src for rule_id in EXPECTED),
                 "behavior tests cover every rule id")
    test_csproj = read(TEST_PROJECT / "SLForge.Analyzers.Tests.csproj") if (TEST_PROJECT / "SLForge.Analyzers.Tests.csproj").exists() else ""
    report.check('Compile Remove="Fixtures\\**\\*.cs"' in test_csproj,
                 "test csproj excludes fixtures from compilation")
    report.check("SLForge.SDK.csproj" in test_csproj, "tests reference the real SDK project")

    # --- Production isolation -------------------------------------------
    production_mentions = []
    for path in REPO_ROOT.rglob("*.csproj"):
        if ANALYZERS_DIR in path.parents:
            continue
        content = read(path)
        if "SLForge.Analyzers" in content:
            production_mentions.append(str(path.relative_to(REPO_ROOT)))
    sln = REPO_ROOT / "slforge" / "nextgen" / "SLForge.NextGen.sln"
    sln_mentions = []
    if sln.exists():
        sln_mentions = [line.strip() for line in read(sln).splitlines() if "SLForge.Analyzers" in line]
    report.check(not production_mentions, "no production csproj references the analyzer projects",
                 str(production_mentions))
    report.check(not sln_mentions, "SLForge.NextGen.sln does not include the analyzer projects",
                 str(sln_mentions))

    # --- Dependencies and license notes ---------------------------------
    readme = read(ANALYZERS_DIR / "README.md") if (ANALYZERS_DIR / "README.md").exists() else ""
    notices = read(ANALYZERS_DIR / "THIRD-PARTY-NOTICES.md") if (ANALYZERS_DIR / "THIRD-PARTY-NOTICES.md").exists() else ""
    main_project_text = read(ANALYZER_PROJECT / "SLForge.Analyzers.csproj") if (ANALYZER_PROJECT / "SLForge.Analyzers.csproj").exists() else ""
    test_project_text = read(TEST_PROJECT / "SLForge.Analyzers.Tests.csproj") if (TEST_PROJECT / "SLForge.Analyzers.Tests.csproj").exists() else ""
    for package, version, license_name in DEPENDENCIES:
        report.check(f"{package}` | {version}" in readme or (package in readme and version in readme),
                     f"README records {package} {version}")
        report.check(package in main_project_text or package in test_project_text,
                     f"csproj declares {package}")
        report.check(package in notices and version in notices and license_name in notices,
                     f"THIRD-PARTY-NOTICES records {package} {version} ({license_name})")
    report.check("Q-DX-03" in readme and "17/17" in readme,
                 "README records the local Q-DX-03 analyzer test result")
    report.check("THIRD-PARTY-NOTICES.md" in readme, "README links the third-party notices")


def main() -> int:
    parser = argparse.ArgumentParser(description="Static contract checks for slforge/analyzers")
    parser.add_argument("--json", action="store_true", help="emit machine-readable JSON")
    args = parser.parse_args()

    report = Report()
    run_checks(report)

    if args.json:
        print(json.dumps({
            "passed": report.passed,
            "failed": report.failed,
            "failures": report.failures,
            "checks": report.checks,
        }, indent=2))
    else:
        print(report.render_text())

    return 0 if report.failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
