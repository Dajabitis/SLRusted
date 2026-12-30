# Shared by the egg, which has this file inside, install.sh and update.sh.

releases=https://github.com/Dajabitis/SLRusted/releases
channel=${CHANNEL:-release}
case $channel in
    nightly) from=$releases/download/nightly ;;
    # GitHub never takes a prerelease for the latest.
    *) from=$releases/latest/download ;;
esac
# What update.sh has to remember between two starts.
state=.update

# The checksum of the newest package, which also tells it from the others.
newest() {
    local sum
    sum=$(curl -fsSL --connect-timeout 10 --max-time 30 "$from/slrusted.zip.sha256") || return 1
    sum=${sum%% *}
    [[ $sum =~ ^[0-9a-f]{64}$ ]] && echo "$sum"
}

# download <file> <checksum> <seconds>
download() {
    curl -fsSL --connect-timeout 10 --max-time "$3" -o "$1" "$from/slrusted.zip" \
        && echo "$2  $1" | sha256sum -c --status && return 0
    rm -f "$1"
    return 1
}

# data_version <folder of a package>: the data depends only on these files, which also name the
# supported build of the game.
data_version() {
    (cd "$1" && cat extract/*.py extract/requirements.txt extract/schema-extract | sha256sum)
}
