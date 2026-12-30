#!/bin/bash
# Starts the server in a panel. The panel gives the port as a variable.
set -eu

# An update replaces this file too, so the new one takes over.
if [ -z "${SLRUSTED_UPDATED:-}" ]; then
    bash update.sh || true
    SLRUSTED_UPDATED=1 exec bash start.sh "$@"
fi
unset SLRUSTED_UPDATED

# The LabAPI bridge has to be in the folder of the port, and a panel can change the port.
plugins=.config/SLForge/plugins/$SERVER_PORT
mkdir -p "$plugins"
rm -rf "$plugins/LabApi"
cp -r package/LabApi "$plugins/LabApi"

# .NET does not start without ICU unless it is told to do without.
if ! ldconfig -p 2>/dev/null | grep -q libicuuc; then
    export DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1
fi

# The first start after an update: without "Server started" the next start goes back.
if [ -f .update/trial ]; then
    touch .update/trial
    (
        for _ in $(seq 300); do
            sleep 1
            log=$(find ".config/ServerLogs/$SERVER_PORT" -name 'Console*' -newer .update/trial 2>/dev/null | head -n 1)
            if [ -n "$log" ] && grep -q "Server started in" "$log"; then
                rm -rf .update/trial .update/previous .update/installed.previous
                break
            fi
        done
    ) </dev/null >/dev/null 2>&1 &
fi

# Harmony needs this library, and the packaged server does not load it by itself.
exec env LD_PRELOAD=libgcc_s.so.1 ./slrusted --config slrusted.toml --data data -appdatapath .config --bind 0.0.0.0 \
    --port "$SERVER_PORT" "$@"
