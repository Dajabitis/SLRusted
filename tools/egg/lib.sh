# Shared by the egg, which has this file inside, install.sh and update.sh.

repo=${REPO_URL:-https://github.com/Dajabitis/SLRusted}
repo=${repo%/}
repo=${repo%.git}
channel=${CHANNEL:-release}
# Where the files of a release are. GitHub, Gitea with Forgejo, and GitLab each have their own
# addresses, and only the first is known by its name, as anyone can run the others.
case $channel in
    nightly) places=(releases/download/nightly -/releases/nightly/downloads) ;;
    # GitHub and Gitea never take a prerelease for the latest. GitLab has none.
    *) places=(releases/latest/download releases/download/latest -/releases/permalink/latest/downloads) ;;
esac
[[ $repo != https://github.com/* ]] || places=("${places[0]}")
# What update.sh has to remember between two starts.
state=.update

valid_repo() {
    [[ $repo =~ ^https://[A-Za-z0-9.-]+(:[0-9]+)?(/[A-Za-z0-9._-]+){2,}$ ]] && return 0
    echo "REPO_URL has to be the link of a repository, such as https://github.com/Dajabitis/SLRusted, and not \"$repo\"."
    return 1
}

# Sets sum to the checksum of the newest package, which also tells it from the others, and from to
# where it is.
newest() {
    local place
    for place in "${places[@]}"; do
        from=$repo/$place
        # Without -S, as a place that is not there is no error.
        sum=$(curl -fsL --connect-timeout 10 --max-time 30 "$from/slrusted.zip.sha256") || continue
        sum=${sum%% *}
        # A page that asks to sign in is no checksum.
        [[ $sum =~ ^[0-9a-f]{64}$ ]] && return 0
    done
    return 1
}

# download <file> <checksum> <seconds>
download() {
    curl -fsSL --connect-timeout 10 --max-time "$3" -o "$1" "$from/slrusted.zip" \
        && echo "$2  $1" | sha256sum -c --status && return 0
    rm -f "$1"
    return 1
}

# The note in the data folder of what made it: the build of the game, and data_version.
stamp=data/world/.made-from

# These take the folder of a package.

# What the data is read with.
data_version() {
    (cd "$1" && cat extract/*.py extract/requirements.txt extract/schema-extract | sha256sum)
}

# The build of the game it supports.
package_build() { sed -n 's/^BUILD = //p' "$1/extract/make_data.py"; }

# Every file that its make_data.py makes is there.
data_complete() {
    local name
    [ -s data/schema/schema.json ] || return 1
    for name in $(sed -n '/^WORLD = (/,/)/p' "$1/extract/make_data.py" | grep -o '"[a-z_]*"' | tr -d '"'); do
        [ -s "data/world/$name.json" ] || { echo "data/world/$name.json is missing"; return 1; }
    done
}

# Data of the supported build stays, also when it was uploaded or an older package made it. Without a
# note of its build, that is the one all packages supported before it was noted.
data_fits() {
    local noted
    noted=$(sed -n 's/^build //p' "$stamp" 2>/dev/null) || true
    data_complete "$1" && [ "${noted:-27538155}" = "$(package_build "$1")" ]
}
