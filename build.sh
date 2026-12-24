#!/usr/bin/env bash
# Build and package SLRusted and SLForge from one Git revision on Linux.
# Runs the shared pipeline behind build.ps1. Output goes to dist/. Nothing is
# pushed, published or uploaded. The worktree must be clean.
#
# Usage: ./build.sh [--tests] [--strict-fixtures] [--smoke --data DIR --smoke-profile FILE]
#                   [--skip-sdk] [--skip-server] [--skip-verify]
#                   [--e2e [--e2e-data DIR]]
#                   [--private-runtime-archive FILE --private-runtime-receipt FILE]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
python="${SLRUSTED_PYTHON:-}"
if [ -z "$python" ]; then
    if command -v python3 >/dev/null 2>&1; then
        python="$(command -v python3)"
    elif command -v python >/dev/null 2>&1; then
        python="$(command -v python)"
    else
        echo "Python 3.11+ is required (set SLRUSTED_PYTHON)" >&2
        exit 1
    fi
fi

pipeline_args=()
while [ "$#" -gt 0 ]; do
    case "$1" in
        --tests) pipeline_args+=("--tests"); shift ;;
        --strict-fixtures) pipeline_args+=(--strict-fixtures); shift ;;
        --smoke)
            shift
            if [ "$#" -lt 2 ] || [ "$1" != "--data" ]; then
                echo "--smoke requires --data DIR" >&2
                exit 2
            fi
            pipeline_args+=(--smoke-data "$2"); shift 2 ;;
        --smoke-profile)
            if [ "$#" -lt 2 ]; then
                echo "--smoke-profile requires FILE" >&2
                exit 2
            fi
            pipeline_args+=(--smoke-profile "$2"); shift 2 ;;
        --private-runtime-archive|--private-runtime-receipt)
            if [ "$#" -lt 2 ]; then
                echo "$1 requires FILE" >&2
                exit 2
            fi
            pipeline_args+=("$1" "$2"); shift 2 ;;
        --skip-sdk) pipeline_args+=(--skip-sdk); shift ;;
        --skip-server) pipeline_args+=(--skip-server); shift ;;
        --skip-verify) pipeline_args+=(--skip-verify); shift ;;
        --e2e) pipeline_args+=(--e2e); shift ;;
        --e2e-data)
            if [ "$#" -lt 2 ]; then
                echo "--e2e-data requires DIR" >&2
                exit 2
            fi
            pipeline_args+=(--e2e-data "$2"); shift 2 ;;
        --help|-h)
            sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
            exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

exec "$python" -I "$root/tools/build/pipeline.py" "${pipeline_args[@]}"
