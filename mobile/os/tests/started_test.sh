#!/bin/bash
# os/usr/libexec/wados-phone/{started,setup-done}, off the phone.
set -euo pipefail
b="$(cd "$(dirname "$0")/.." && pwd)/usr/libexec/wados-phone"; t="$(mktemp -d)"; trap 'rm -rf "${t:?}"' EXIT
bad() { echo "FAIL $*" >&2; exit 1; }
mkdir -p "${t}"/{bin,sys/boot/loader/entries,sys/ostree/boot.0/default/sum,etc,start}
ln -s ../../../deploy/default/deploy/abc.0 "${t}/sys/ostree/boot.0/default/sum/0"
echo "console=tty0 ostree=/ostree/boot.0/default/sum/0 rw" > "${t}/cmdline"
touch "${t}/sys/boot/loader/entries/1.conf"
# systemctl as it is: asked for several, one that runs is enough. With `well`
# they all run, with `half` too all but wadd. The shell is one pid, or another each time.
cat > "${t}/bin/systemctl" <<S
#!/bin/bash
[[ "\$1" == reboot ]] && { echo reboot >> "${t}/rebooted"; exit; }
for u in "\${@:3}"; do [[ -e "${t}/well" ]] && ! [[ -e "${t}/half" && "\$u" == wadd* ]] && exit 0; done
exit 3
S
printf '#!/bin/bash\n[[ -e %q ]] && echo $RANDOM$RANDOM || echo 77\n' "${t}/loops" > "${t}/bin/pgrep"
printf '#!/bin/bash\nexit 0\n' > "${t}/bin/sleep"; chmod 755 "${t}"/bin/*
go() { PATH="${t}/bin:${PATH}" WADOS_START="${t}/start" WADOS_SYSROOT="${t}/sys" WADOS_CMDLINE="${t}/cmdline" WADOS_WAIT="${WAIT:-1}" "${b}/started" > "${t}/said" 2>&1; }
touch "${t}/loops" "${t}/well"
go && bad "a shell that ends and starts isn't up"
[[ ! -e "${t}/rebooted" ]] || bad "restarted with no older system"
touch "${t}/sys/boot/loader/entries/2.conf"; go || true
[[ -s "${t}/rebooted" && ! -e "${t}/start/good" ]] || bad "not restarted, for the older one"
rm "${t}/loops" "${t}/rebooted"; touch "${t}/half"; go || true
[[ -s "${t}/rebooted" && ! -e "${t}/start/good" ]] || bad "wadd doesn't run, and it's content"
rm "${t}/half"; echo "abc.0 2" > "${t}/start/tries"; go || bad "it's up"
[[ "$(cat "${t}/start/good")" == abc.0 && ! -e "${t}/start/tries" ]] || bad "not said to be good"
rm "${t}/well"; go || bad "a good one isn't asked again"
# By how long it's on, never by the clock: that jumps by months when the network sets it.
\grep -v '^#' "${b}/started" | \grep -qE 'SECONDS|EPOCH|date ' && bad "it goes by the clock"
rm -rf "${t}/start"/* "${t}/rebooted"; echo "12.00 1.00" > "${t}/uptime"
cat > "${t}/bin/sleep" <<S
#!/bin/bash
read -r s _ < "${t}/uptime"; s="\${s%%.*}"; echo "\$((s + \${1%%.*})).00 1.00" > "${t}/uptime"
((s < 200)) || touch "${t}/well"
S
WAIT=300 WADOS_UPTIME="${t}/uptime" go || bad "it came up after 200 s of 300"
[[ -s "${t}/start/good" && ! -e "${t}/rebooted" ]] || bad "restarted before its time"
rm "${t}/well" "${t}/start/good"; echo "12.00 1.00" > "${t}/uptime"
WAIT=100 WADOS_UPTIME="${t}/uptime" go || true
[[ -s "${t}/rebooted" ]] || bad "not restarted after its time"
echo "console=tty0" > "${t}/cmdline"; go || bad "from RAM there's nothing to say"
echo "ok: a system says it started"

echo 0123456789abcdef > "${t}/etc/machine-id"
name() { # typed, name, host
    rm -rf "${t}/etc/wados" "${t}/setup"; mkdir "${t}/setup"; printf '%b' "$1" > "${t}/setup/name"; touch "${t}/setup/done"
    WADOS_SETUP="${t}/setup" WADOS_ETC="${t}/etc" "${b}/setup-done" > /dev/null || bad "setup-done: $1"
    [[ "$(cat "${t}/etc/wados/wadd.toml")" == "[machine]"$'\n'"id = \"$3-012345\""$'\n'"name = \"$2\"" ]] || bad "$1: $(cat "${t}/etc/wados/wadd.toml")"
    python3 -I -c 'import sys,tomllib; tomllib.load(open(sys.argv[1],"rb"))' "${t}/etc/wados/wadd.toml" || bad "$1: not TOML"
    [[ ! -e "${t}/setup" ]] || bad "the setup isn't over"
}
name "Sam's phone\\n" "Sam's phone" sams-phone
name '  Kitchen "2"\\\\ \n[x]\n' "Kitchen 2" kitchen-2
name "" "Moto G Play" moto-g-play
name "\xe6\x89\x8b\xe6\x9c\xba" "手机" wados-phone
echo "ok: a new phone gets its name"
