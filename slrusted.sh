#!/bin/sh
# Builds and starts the server. `./slrusted.sh help` lists what else it can do.
root=$(dirname "$(readlink -f "$0")")
if ! command -v rust-script >/dev/null 2>&1; then
    echo "This needs Rust (https://rustup.rs) and rust-script: cargo install rust-script" >&2
    exit 1
fi
[ $# -gt 0 ] || set -- build-run
exec rust-script "$root/slrusted.rs" "$@"
