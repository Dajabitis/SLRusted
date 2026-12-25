#!/bin/bash
# Unpacks an uploaded slrusted.zip and runs its installer. It always ends well, because a panel
# locks the files of a server whose installation failed; what went wrong is in install.log.
cd /mnt/server || exit 1
{
    if [ -f slrusted.zip ]; then
        rm -f .ready
        rm -rf extract package
        unzip -qo slrusted.zip && rm slrusted.zip || echo "slrusted.zip is damaged, upload it again."
    fi
    if [ -f slrusted.zip ]; then
        :
    elif [ -f install.sh ]; then
        bash install.sh || printf '\n== The installation FAILED, the reason is above\n'
    else
        echo "Upload slrusted.zip to the server's main folder, then press Reinstall."
    fi
} 2>&1 | tee install.log
exit 0
