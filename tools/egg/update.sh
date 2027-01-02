#!/bin/bash
# start.sh runs this first. With AUTO_UPDATE it installs the newest package, and it goes back to the
# one before when the new one has not started. Whatever goes wrong, the server starts with what is there.
set -u
. ./lib.sh
say() { printf '[Update] %s\n' "$*"; }
mkdir -p "$state"

# swap <from> <to>: brings the files in <from> here, and those they replace to <to>.
swap() {
    local file name
    for file in "$1"/*; do
        name=${file##*/}
        if [ -e "$name" ]; then
            mv "$name" "$2/$name" || return 1
        fi
        mv "$file" "$name" || return 1
    done
}

go_back() {
    rm -rf "$state/broken"
    mkdir "$state/broken"
    cp "$state/trial" "$state/bad"
    swap "$state/previous" "$state/broken" && bash install.sh >"$state/log" 2>&1 \
        || say "Going back failed too, press Reinstall. The reason is in $state/log"
    mv -f "$state/installed.previous" "$state/installed"
    rm -rf "$state/broken" "$state/previous" "$state/trial"
}

# start.sh removes this file when the server has started.
if [ -f "$state/trial" ]; then
    say "The new version did not start, going back to the one before"
    go_back
fi

[ "${AUTO_UPDATE:-0}" = 1 ] && [ "${USER_UPLOAD:-0}" != 1 ] || exit 0
valid_repo || exit 0

if ! newest; then
    say "$repo cannot be reached or has no $channel, starting the installed version"
    exit 0
fi
is() { [ "$(cat "$state/$1" 2>/dev/null)" = "$sum" ]; }
if is installed; then
    say "This is the newest $channel"
    exit 0
elif is bad; then
    say "The newest $channel did not start before, waiting for the next one"
    exit 0
elif is reinstall; then
    say "The newest $channel needs new data from the game, press Reinstall to get it"
    exit 0
fi

if [ "$(cat "$state/channel" 2>/dev/null)" != "$channel" ]; then
    say "The channel is now $channel, so this can be an older version than before"
fi
say "Downloading the newest $channel from $repo"
new=$state/new
rm -rf "$new" "$state/previous"
mkdir "$new" "$state/previous"
if ! download "$state/new.zip" "$sum" 300 || ! unzip -qo "$state/new.zip" -d "$new"; then
    say "The download failed, starting the installed version"
elif ! data_fits "$new"; then
    echo "$sum" >"$state/reinstall"
    say "The newest $channel needs new data from the game, press Reinstall to get it"
else
    cp "$state/installed" "$state/installed.previous" 2>/dev/null || : >"$state/installed.previous"
    echo "$sum" >"$state/trial"
    if swap "$new" "$state/previous" && bash install.sh >"$state/log" 2>&1; then
        echo "$sum" >"$state/installed"
        echo "$channel" >"$state/channel"
        say "Updated"
        grep -o 'The data folder is from an older version, .*' "$state/log" || true
    else
        say "The update failed, going back"
        go_back
    fi
fi
rm -rf "$new" "$state/new.zip"
exit 0
