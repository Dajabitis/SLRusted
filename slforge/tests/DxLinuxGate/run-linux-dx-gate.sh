#!/usr/bin/env bash
# Future Linux DX gate preparation. This performs real .NET and Python work.
# Do not run it during a static-only phase. It never launches a game or server.
set -euo pipefail

usage() {
    echo "Usage: $0 [new-work-directory]" >&2
}

if [[ $# -gt 1 ]]; then
    usage
    exit 2
fi

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)"
PYTHON_BIN="${PYTHON_BIN:-python3}"
DOTNET_BIN="${DOTNET_BIN:-dotnet}"

for tool in "$PYTHON_BIN" "$DOTNET_BIN"; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "[linux-gate] missing prerequisite: $tool" >&2
        exit 2
    fi
done
if ! command -v mktemp >/dev/null 2>&1; then
    echo "[linux-gate] missing prerequisite: mktemp" >&2
    exit 2
fi

if [[ $# -eq 1 ]]; then
    work_root="$1"
    if [[ -e "$work_root" ]]; then
        echo "[linux-gate] work directory already exists: $work_root" >&2
        exit 2
    fi
    mkdir -p -- "$work_root"
else
    work_root="$(mktemp -d -t slforge-qdx07-linux-XXXXXX)"
fi
work_root="$(cd -- "$work_root" && pwd)"

cd -- "$repo_root"
cli="$repo_root/tools/slforge-cli/slforge.py"
witness_project="$repo_root/slforge/tests/GeneratedPluginHostWitness/GeneratedPluginHostWitness.csproj"

export DOTNET_NOLOGO=1
export DOTNET_CLI_TELEMETRY_OPTOUT=1

echo "[linux-gate] work directory: $work_root"
echo "[linux-gate] stage 1/6: CLI stdlib tests"
"$PYTHON_BIN" -B -m unittest discover -s tools/slforge-cli/tests

echo "[linux-gate] stage 2/6: Inspector stdlib tests"
"$PYTHON_BIN" -B -I -m unittest discover -s tools/slforge-inspector/tests -t tools/slforge-inspector

echo "[linux-gate] stage 3/6: static DX contract checks"
"$PYTHON_BIN" -I tools/dx-acceptance/check_dx.py

echo "[linux-gate] stage 4/6: analyzer tests"
"$DOTNET_BIN" test slforge/analyzers/SLForge.Analyzers.Tests/SLForge.Analyzers.Tests.csproj -c Release --nologo

echo "[linux-gate] stage 5/6: generate and build all ready templates"
ready_templates=(
    hello-world
    custom-commands
    damage-modifier
    player-events
    scheduler
    configuration
    custom-items
    plugin-services
)
for template in "${ready_templates[@]}"; do
    out="$work_root/templates/$template"
    "$PYTHON_BIN" -I "$cli" new "qdx07.$template" --template "$template" --name "QDX07 $template" --out "$out"
    "$PYTHON_BIN" -I "$cli" build --project "$out" --configuration Release
done

echo "[linux-gate] stage 6/6: Q-DX-07 generated-plugin host witness"
hello="$work_root/templates/hello-world"
entry_assembly="$("$PYTHON_BIN" -c 'import json,sys; print(json.load(open(sys.argv[1], encoding="utf-8"))["entryAssembly"])' "$hello/plugin.json")"
built_dll="$hello/bin/Release/net10.0/$entry_assembly"
if [[ ! -f "$built_dll" ]]; then
    echo "[linux-gate] generated plugin build did not produce $built_dll" >&2
    exit 1
fi

package="$work_root/qdx07-package"
mkdir -p -- "$package"
cp -- "$hello/plugin.json" "$package/plugin.json"
cp -- "$built_dll" "$package/$entry_assembly"

digest() {
    "$PYTHON_BIN" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1"
}
manifest_sha256="$(digest "$package/plugin.json")"
entry_sha256="$(digest "$package/$entry_assembly")"
echo "[linux-gate] manifest SHA-256: $manifest_sha256"
echo "[linux-gate] entry    SHA-256: $entry_sha256"

"$DOTNET_BIN" build "$witness_project" -c Release --nologo
"$DOTNET_BIN" run --project "$witness_project" -c Release --no-build -- \
    --package "$package" \
    --manifest-sha256 "$manifest_sha256" \
    --entry-sha256 "$entry_sha256"

echo "[linux-gate] gate finished; inputs retained at $work_root"
