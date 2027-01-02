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

# The notes in the data folder of what made it. Packages before the first wrote the second.
version=data/world/version.json
old_note=data/world/.made-from

# noted <build or data>: what the data folder says about itself, or nothing.
noted() {
    sed -n "s/.*\"$1\": *\([0-9]*\).*/\1/p" "$version" 2>/dev/null || true
}

# These take the folder of a package.

# The build of the game it supports, and the version of the data it makes.
package_build() { sed -n 's/^BUILD = //p' "$1/extract/make_data.py"; }
package_data() { sed -n 's/^DATA = //p' "$1/extract/make_data.py"; }

# Every file that its make_data.py makes is there.
data_complete() {
    local name
    [ -s data/schema/schema.json ] || return 1
    for name in $(sed -n '/^WORLD = (/,/)/p' "$1/extract/make_data.py" | grep -o '"[a-z_]*"' | tr -d '"'); do
        [ -s "data/world/$name.json" ] || { echo "data/world/$name.json is missing"; return 1; }
    done
}

# The server runs with data of the supported build, also when an older package made it. Without a
# note of its build, that is the one all packages supported before it was noted.
data_fits() {
    local build
    build=$(noted build)
    [ -n "$build" ] || build=$(sed -n 's/^build //p' "$old_note" 2>/dev/null) || true
    data_complete "$1" && [ "${build:-27538155}" = "$(package_build "$1")" ]
}

# It also has everything the package can use.
data_is_new() {
    local data wanted
    data=$(noted data)
    wanted=$(package_data "$1")
    [ "${data:-1}" -ge "${wanted:-1}" ]
}
