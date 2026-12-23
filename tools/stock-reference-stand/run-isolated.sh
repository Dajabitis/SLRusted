#!/bin/bash
# Linux only. Carries the reviewed, profile-specific supervisor into a private mount/PID/net namespace.
# No source depot path, EULA acceptance, Steam login or world-data fallback is built into this launcher.
set -euo pipefail
umask 077
if [[ ${1:-} != _inside ]]; then
    [[ $# -ge 3 && $# -le 4 ]] || { echo "usage: $0 PROFILE INPUT_MANIFEST_SHA256 preflight|launch|launch-approved-eula [CONSENT_SHA256]" >&2; exit 2; }
    (( EUID == 0 )) || { echo "namespace setup requires the isolated Linux guest administrator; the game always drops privileges" >&2; exit 2; }
    profile=$(realpath -e -- "$1"); pin=$2; mode=$3
    [[ "$profile" = /* && ! -e "$profile/PREPARING" && "$pin" =~ ^[0-9a-f]{64}$ ]] || exit 2
    case "$mode" in
      preflight|launch) [[ $# == 3 ]];;
      launch-approved-eula) [[ $# == 4 && "$4" =~ ^[0-9a-f]{64}$ && -f "$profile/owner-consent.json" ]] || exit 2
          [[ "$(sha256sum -- "$profile/owner-consent.json" | cut -d' ' -f1)" == "$4" ]] || exit 2;;
      *) exit 2;;
    esac
    exec /usr/bin/unshare --net --pid --mount --fork --mount-proc /bin/bash "$(realpath -e -- "$0")" _inside "$profile" "$pin" "$mode" "${4:-}"
fi
(( $# == 5 && EUID == 0 )) || exit 2
profile=$2;pin=$3;mode=$4;consent=$5
[[ "$(< /proc/self/comm)" == bash && "$$" == 1 ]] || { echo "requires fresh PID namespace" >&2; exit 2; }
mount --make-rprivate /
ip link set lo up
[[ "$(ip -o link show | cut -d: -f2 | xargs)" == lo ]]
[[ -z "$(ip -o -4 route show default)" && -z "$(ip -o -6 route show default)" ]]
[[ -z "$(ip -o -4 route show table main)" && -z "$(ip -o -6 route show table main | grep -v -E ' dev lo( |$)' || true)" ]]
[[ "$(sha256sum -- "$profile/input.sha256" | cut -d' ' -f1)" == "$pin" ]]
# input.sha256 is explicitly reviewed; require it to bind both the supervisor and the stock executable digest list.
grep -Eq '^[0-9a-f]{64}  supervise\.py$' "$profile/input.sha256"
grep -Eq '^[0-9a-f]{64}  stock\.sha256$' "$profile/input.sha256"
(cd "$profile";sha256sum --quiet -c input.sha256)
(cd "$profile/payload";sha256sum --quiet -c "$profile/stock.sha256")
[[ ! -L "$profile/output" && ! -L "$profile/home" && ! -L "$profile/payload" && -d "$profile/output" && -d "$profile/deps" ]]
if [[ "$mode" != preflight ]]; then [[ -z "$(ls -A -- "$profile/output")" ]] || { echo "use a fresh empty output" >&2; exit 2; };fi
exec > >(tee -a "$profile/controller.log") 2>&1
ip -br addr;ip -o -4 route show table all;ip -o -6 route show table all;readlink /proc/self/ns/net;readlink /proc/self/ns/pid
j=$(mktemp -d /tmp/stock-reference-root-XXXXXX)
cleanup(){ umount -R "$j" 2>/dev/null || true; rmdir -- "$j" 2>/dev/null || true; }
trap cleanup EXIT
mount -t tmpfs -o size=256m,mode=755 tmpfs "$j"
for d in usr bin lib lib64 etc proc dev tmp game instance home deps;do mkdir -p "$j/$d";done
bindro(){ mount --bind "$1" "$2";mount -o remount,bind,ro "$2"; }
for d in usr bin lib lib64 etc;do bindro "/$d" "$j/$d";done
mount -t proc -o nosuid,nodev,noexec proc "$j/proc"
mount -t tmpfs -o size=16m,mode=755,nosuid tmpfs "$j/dev"
for n in null zero random urandom tty;do touch "$j/dev/$n";mount --bind "/dev/$n" "$j/dev/$n";done
mkdir -p "$j/dev/shm";mount -t tmpfs -o size=64m,mode=1777,nosuid,nodev tmpfs "$j/dev/shm";chmod 1777 "$j/tmp"
mount --bind "$profile/payload" "$j/game"
for file in LocalAdmin SCPSL.x86_64 UnityPlayer.so SCPSL_Data/Managed;do bindro "$profile/payload/$file" "$j/game/$file";done
bindro "$profile" "$j/instance";bindro "$profile/deps" "$j/deps"
mount --bind "$profile/output" "$j/instance/output";mount --bind "$profile/home" "$j/home"
plugins=".config/SCP Secret Laboratory/LabAPI/plugins";bindro "$profile/home/$plugins" "$j/home/$plugins"
args=("$mode");if [[ "$mode" == launch-approved-eula ]];then args+=("$consent");fi
cd /
chroot "$j" /usr/bin/setpriv --reuid=65534 --regid=65534 --clear-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i HOME=/home XDG_CONFIG_HOME=/home/.config PATH=/usr/bin:/bin LANG=C.UTF-8 LD_LIBRARY_PATH=/deps DOTNET_BUNDLE_EXTRACT_BASE_DIR=/home/.net /usr/bin/python3 -I -B /instance/supervise.py "${args[@]}"
