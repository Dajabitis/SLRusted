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

# data_version <folder of a package>: the data depends only on these files, which also name the
# supported build of the game.
data_version() {
    (cd "$1" && cat extract/*.py extract/requirements.txt extract/schema-extract | sha256sum)
}
