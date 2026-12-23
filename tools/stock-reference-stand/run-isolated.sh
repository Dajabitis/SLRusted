#!/bin/bash
# Linux only. Carries the reviewed, profile-specific supervisor into a private mount/PID/net namespace.
# No source depot path, EULA acceptance, Steam login or world-data fallback is built into this launcher.
set -euo pipefail
umask 077
if [[ ${1:-} != _inside ]]; then
    [[ $# -ge 3 && $# -le 4 ]] || { echo "usage: $0 PROFILE INPUT_MANIFEST_SHA256 preflight|launch|launch-approved-eula [CONSENT_SHA256]" >&2; exit 2; }
    (( EUID == 0 )) || { echo "namespace setup requires the isolated Linux guest administrator; the game always drops privileges" >&2; exit 2; }
    exec /usr/bin/python3 -I -B "$(dirname "$(realpath -e -- "$0")")/audit_profile.py" "$@"
fi
(( $# == 4 && EUID == 0 )) || exit 2
profile=$2;mode=$3;consent=$4
[[ "$(< /proc/self/comm)" == bash && "$$" == 1 ]] || { echo "requires fresh PID namespace" >&2; exit 2; }
mount --make-rprivate /
ip link set lo up
[[ "$(ip -o link show | cut -d: -f2 | xargs)" == lo ]]
[[ -z "$(ip -o -4 route show default)" && -z "$(ip -o -6 route show default)" ]]
[[ -z "$(ip -o -4 route show table main)" && -z "$(ip -o -6 route show table main | grep -v -E ' dev lo( |$)' || true)" ]]
ip -br addr;ip -o -4 route show table all;ip -o -6 route show table all;readlink /proc/self/ns/net;readlink /proc/self/ns/pid
j=$(mktemp -d /tmp/stock-reference-root-XXXXXX)
cleanup(){ umount -R "$j" 2>/dev/null || true; rmdir -- "$j" 2>/dev/null || true; }
trap cleanup EXIT
mount -t tmpfs -o size=256m,mode=755 tmpfs "$j"
# Only in the new tmpfs: unprivileged process must traverse parent dirs and read the private minimal /etc.
umask 022
for d in usr bin lib lib64 etc proc dev tmp game instance home deps;do mkdir -p "$j/$d";done
bindro(){ mount --bind "$1" "$2";mount -o remount,bind,ro "$2"; }
for d in bin lib lib64;do bindro "/$d" "$j/$d";done
for d in bin lib share/zoneinfo;do mkdir -p "$j/usr/$d";bindro "/usr/$d" "$j/usr/$d";done
# No guest passwd, shadow, PAM, trust stores, service credentials or resolv.conf.
printf 'root:x:0:0:root:/nonexistent:/bin/false\nnobody:x:65534:65534:nobody:/home:/bin/false\n' >"$j/etc/passwd"
printf 'root:x:0:\nnogroup:x:65534:\n' >"$j/etc/group"
printf 'passwd: files\ngroup: files\nhosts: files\n' >"$j/etc/nsswitch.conf"
printf '127.0.0.1 localhost\n::1 localhost ip6-localhost\n' >"$j/etc/hosts"
if [[ -f /etc/ld.so.cache ]];then touch "$j/etc/ld.so.cache";bindro /etc/ld.so.cache "$j/etc/ld.so.cache";fi
mount -t proc -o nosuid,nodev,noexec proc "$j/proc"
mount -t tmpfs -o size=16m,mode=755,nosuid tmpfs "$j/dev"
for n in null zero random urandom tty;do touch "$j/dev/$n";mount --bind "/dev/$n" "$j/dev/$n";done
mkdir -p "$j/dev/shm";mount -t tmpfs -o size=64m,mode=1777,nosuid,nodev tmpfs "$j/dev/shm";chmod 1777 "$j/tmp"
mount --bind "$profile/payload" "$j/game"
for file in LocalAdmin SCPSL.x86_64 UnityPlayer.so SCPSL_Data/Managed;do bindro "$profile/payload/$file" "$j/game/$file";done
mkdir -p "$j/instance/output" "$j/instance/inputs"
touch "$j/instance/supervise.py";bindro "$profile/supervise.py" "$j/instance/supervise.py"
bindro "$profile/inputs" "$j/instance/inputs";bindro "$profile/deps" "$j/deps"
if [[ "$mode" == launch-approved-eula ]];then
    touch "$j/instance/owner-consent.json";bindro "$profile/owner-consent.json" "$j/instance/owner-consent.json"
fi
mount --bind "$profile/output" "$j/instance/output";mount --bind "$profile/home" "$j/home"
plugins=".config/SCP Secret Laboratory/LabAPI/plugins";bindro "$profile/home/$plugins" "$j/home/$plugins"
args=("$mode");if [[ "$mode" == launch-approved-eula ]];then args+=("$consent");fi
cd /
umask 077
chroot "$j" /usr/bin/setpriv --reuid=65534 --regid=65534 --clear-groups --no-new-privs --inh-caps=-all --ambient-caps=-all --bounding-set=-all /usr/bin/env -i HOME=/home XDG_CONFIG_HOME=/home/.config PATH=/usr/bin:/bin LANG=C.UTF-8 LD_LIBRARY_PATH=/deps DOTNET_BUNDLE_EXTRACT_BASE_DIR=/home/.net /usr/bin/python3 -I -B /instance/supervise.py "${args[@]}"
