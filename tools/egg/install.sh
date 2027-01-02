#!/bin/bash
# Installs an unpacked slrusted package in the current folder. The egg runs it as root in its
# installer container (Debian), after every Reinstall.
set -euo pipefail

root=$PWD
work=$root/.install

. ./lib.sh
branch=${STEAM_BRANCH:-public-beta}
say() { printf '\n== %s\n' "$*"; }

# The server starts only with this file, so never with half an installation.
rm -f .ready
rm -rf "$work"
mkdir -p "$work/steam" "$work/game"
trap 'rm -rf "$work" "$root/data.new"' EXIT

# The folder was called AppData before. A panel's home folder can already have a .config of its own.
if [ -d AppData ]; then
    mkdir -p .config
    find AppData -mindepth 1 -maxdepth 1 -exec mv -n -t .config {} +
    if rmdir AppData 2>/dev/null; then
        say "AppData is now .config"
    else
        say "Some files stayed in AppData, because .config already has them"
    fi
fi

make_data() {
    say "Installing Python"
    export DEBIAN_FRONTEND=noninteractive
    if ! python3 -c 'import ensurepip, venv' 2>/dev/null; then
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends python3 python3-venv >/dev/null
    fi
    python3 -m venv "$work/venv"
    "$work/venv/bin/pip" install --quiet --no-cache-dir --disable-pip-version-check -r extract/requirements.txt

    say "Downloading the SCP:SL dedicated server ($branch)"
    curl -fsSL https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz | tar -xz --no-same-owner -C "$work/steam"
    # steamcmd sometimes gives up right after it has updated itself.
    for try in 1 2 3; do
        if HOME=$work "$work/steam/steamcmd.sh" +force_install_dir "$work/game" +login anonymous \
            +app_update 996560 -beta "$branch" validate +quit; then
            break
        fi
        [ "$try" -lt 3 ] || { echo "Steam did not give the server, try Reinstall later."; exit 1; }
        sleep 5
    done

    say "Making the data folder"
    "$work/venv/bin/python" -I extract/make_data.py "$work/game" "$root/data" "$root/extract/schema-extract"
}

if ! data_fits .; then
    make_data
elif data_is_new .; then
    say "The data folder is there and stays"
elif [ -f "$state/trial" ]; then
    # update.sh is at work, where the game cannot be downloaded.
    say "The data folder is from an older version, press Reinstall to make it anew"
else
    say "The data folder is from an older version and is made anew"
    # Not in an "if": there, bash would go on after an error.
    set +e
    (set -e; make_data)
    made=$?
    set -e
    [ "$made" = 0 ] || say "That failed, so the old data stays. Press Reinstall to try again"
fi

say "Installing SLForge"
forge=.config/SLForge
mkdir -p "$forge"
rm -rf "$forge/runtime"
cp -r package/runtime "$forge/runtime"
# The settings are the owner's from the first installation on.
[ -e "$forge/slforge.toml" ] || cp package/slforge.toml "$forge/slforge.toml"
# Older settings do not know the .NET of the package yet.
grep -q dotnet_root "$forge/slforge.toml" || printf '\n%s\n' "$(grep dotnet_root package/slforge.toml)" >>"$forge/slforge.toml"
[ -e slrusted.toml ] || cp package/slrusted.toml slrusted.toml
chmod +x slrusted

touch .ready
say "slrusted is installed, press Start"
