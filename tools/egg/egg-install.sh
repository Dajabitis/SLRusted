
# Gets slrusted.zip, unpacks it and runs its installer. It always ends well, because a panel
# locks the files of a server whose installation failed; what went wrong is in install.log.
cd /mnt/server || exit 1

{
    zip=
    if [ "${USER_UPLOAD:-0}" = 1 ]; then
        if [ -f slrusted.zip ]; then
            zip=slrusted.zip
            channel=upload
            sum=$(sha256sum "$zip" | cut -d' ' -f1)
        fi
    elif valid_repo; then
        [ ! -f slrusted.zip ] || echo "The uploaded slrusted.zip is not used, because User upload is off."
        echo "Downloading SLRusted from $repo ($channel)"
        # Nightly is replaced after every commit, so its two files can differ for a moment.
        for try in 1 2 3; do
            [ "$try" = 1 ] || sleep 10
            if newest && download .download.zip "$sum" 1200; then
                zip=.download.zip
                break
            fi
        done
        if [ -z "$zip" ]; then
            echo "It is not there. Try Reinstall later, choose the channel nightly if there is no release"
            echo "yet, check REPO_URL, or turn on User upload and upload slrusted.zip."
        fi
    fi

    if [ -n "$zip" ] && ! unzip -tq "$zip" >/dev/null 2>&1; then
        echo "$zip is damaged, upload it again."
    elif [ -n "$zip" ]; then
        rm -rf .ready extract package "$state"
        if unzip -qo "$zip" && rm "$zip" && mkdir "$state" && echo "$sum" >"$state/installed" \
            && echo "$channel" >"$state/channel" && bash install.sh; then
            :
        else
            printf '\n== The installation FAILED, the reason is above\n'
        fi
    elif [ -f install.sh ]; then
        echo "Installing the version that is already here again."
        bash install.sh || printf '\n== The installation FAILED, the reason is above\n'
    elif [ "${USER_UPLOAD:-0}" = 1 ]; then
        echo "Upload slrusted.zip to the server's main folder, then press Reinstall."
    fi
} 2>&1 | tee install.log
exit 0
