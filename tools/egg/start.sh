#!/bin/bash
# Starts the server in a panel. The panel gives the port as a variable.
set -eu

# The LabAPI bridge has to be in the folder of the port, and a panel can change the port.
plugins=.config/SLForge/plugins/$SERVER_PORT
mkdir -p "$plugins"
rm -rf "$plugins/LabApi"
cp -r package/LabApi "$plugins/LabApi"

# .NET does not start without ICU unless it is told to do without.
if ! ldconfig -p 2>/dev/null | grep -q libicuuc; then
    export DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1
fi

# Harmony needs this library, and the packaged server does not load it by itself.
exec env LD_PRELOAD=libgcc_s.so.1 ./slrusted --config slrusted.toml --data data -appdatapath .config --bind 0.0.0.0 \
    --port "$SERVER_PORT" "$@"
