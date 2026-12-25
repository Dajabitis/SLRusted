#!/bin/bash
# Starts the server in a panel. The egg gives the port, slots and tickrate as variables.
set -eu

# The LabAPI bridge has to be in the folder of the port, and a panel can change the port.
plugins=AppData/SLForge/plugins/$SERVER_PORT
mkdir -p "$plugins"
rm -rf "$plugins/LabApi"
cp -r package/LabApi "$plugins/LabApi"

# Harmony needs this library, and the packaged server does not load it by itself.
exec env LD_PRELOAD=libgcc_s.so.1 ./slrusted --config slrusted.toml --data data -appdatapath AppData --bind 0.0.0.0 \
    --port "$SERVER_PORT" --slots "$MAX_PLAYERS" --tickrate "$TICKRATE" "$@"
