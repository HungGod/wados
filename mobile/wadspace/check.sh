#!/usr/bin/env bash
# Runs a phone's wadspace as wadd does, on a hidden screen of a phone's size
# (720x1600 at scale 2), and checks and pictures it.
#   check.sh <folder for the pictures> [image]
# The image is this computer's (WADSPACE_ARCH=amd64 build.sh wadspace): an
# arm64 one runs too, slowly, under emulation (CHECK_WAIT, in seconds: 60).
set -uo pipefail
[[ $# -ge 1 ]] || { sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
root="$(cd "$(dirname "$0")/../.." && pwd)"
pics="$(realpath -m "$1")"; image="${2:-localhost/wados-phone-base:amd64}"; wait="${CHECK_WAIT:-60}"
mkdir -p "${pics}"
ex="$(cd "${root}" && cargo build -q -p wad-wayland --examples && cargo metadata --format-version 1 --no-deps | jq -r .target_directory)/debug/examples"
run="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/wscheck.XXXXXX")"; chmod 700 "${run}"
ctr="wados-phone-check-$$"; pids=()
cleanup() {
    podman rm -f -t 3 "${ctr}" > /dev/null 2>&1
    for p in "${pids[@]}"; do kill "${p}" 2> /dev/null; done
    rm -rf "${run:?}"
}
trap cleanup EXIT
fails=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; fails=$((fails + 1)); fi; }
until_ok() { local end=$((SECONDS + $1)); shift; until "$@"; do ((SECONDS < end)) || return 1; sleep 0.5; done; }

mkdir -p "${run}/conf" "${run}/ws" "${run}/extra"
cat > "${run}/conf/rc.xml" <<'X'
<labwc_config><core><decoration>client</decoration><gap>0</gap></core>
<windowRules><windowRule identifier="*" serverDecoration="no"><action name="Maximize"/></windowRule></windowRules></labwc_config>
X
env -u WAYLAND_DISPLAY -u DISPLAY XDG_RUNTIME_DIR="${run}" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    labwc -C "${run}/conf" > "${run}/labwc" 2>&1 &
pids+=($!)
on() { env XDG_RUNTIME_DIR="${run}" WAYLAND_DISPLAY=wayland-0 "$@"; }
until_ok 10 test -S "${run}/wayland-0" || { cat "${run}/labwc"; exit 1; }
on wlr-randr --output HEADLESS-1 --custom-mode 720x1600 --scale 2
"${ex}/listen" "${run}/wayland-0" "${run}/ws/wayland-1" io.wadspaces.check > /dev/null 2>&1 &
pids+=($!)
until_ok 10 test -S "${run}/ws/wayland-1" || exit 1

cat > "${run}/extra/layout.json" <<'X'
{"version": 1, "icons": [{"app": "wadbrowser", "desktop": "io.wados.Browser.desktop", "label": "Web"},
 {"app": "terminal", "desktop": "foot.desktop", "label": "Terminal"}],
 "start": [{"app": "wadbrowser", "desktop": "io.wados.Browser.desktop", "how": "fullscreen", "window": "wadbrowser"}]}
X
chmod -R a+rX "${run}/extra"
maps=(--userns keep-id:uid=1000,gid=1000 --user 0)
podman run -d --name "${ctr}" --timeout 600 --pull never --security-opt label=disable "${maps[@]}" --ipc private --shm-size 1g \
    -e PUID=1000 -e PGID=1000 -e TITLE="Everyday" -e GSK_RENDERER=cairo \
    ${CHECK_WALLPAPER:+-v "${CHECK_WALLPAPER}:/wallpaper.${CHECK_WALLPAPER##*.}:ro" -e "WALLPAPER=/wallpaper.${CHECK_WALLPAPER##*.}"} \
    -v "${run}/ws:/run/wadspaces-display:ro" -v "${run}/extra:/run/wadspaces-extra:ro" "${image}" > /dev/null || exit 1

inside() { podman exec -u abc -e XDG_RUNTIME_DIR=/config/.XDG -e WAYLAND_DISPLAY=wayland-0 \
    -e DBUS_SESSION_BUS_ADDRESS=unix:path=/config/.XDG/bus "${ctr}" "$@"; }
# wadd's own test, as it has it.
up="$(sed -n '/^const DESKTOP_UP/,/"#;$/p' "${root}/apps/wadd/src/backend.rs" | sed '1s/^[^#]*#"//; $s/"#;$//')"
is_up() { inside sh -c "${up}" 2> /dev/null; }
windows() { on "${ex}/toplevels" 2> /dev/null; }
has() { windows | grep -q "app_id=\"$1\""; }
in_front() { windows | grep -q "app_id=\"$1\".*states=\[.*2"; }
start=${SECONDS}
ok "wadd's test says its desktop is up" until_ok "${wait}" is_up
ok "its home screen has a window" until_ok "${wait}" in_front io.wados.WadspaceHome
echo "      after $((SECONDS - start)) s"
ok "WadBrowser, which it starts with, opens in front of it" until_ok "${wait}" in_front io.wados.Browser
has io.wados.Browser || inside timeout 8 wadbrowser 2>&1 | tail -n 20
sleep "${CHECK_SETTLE:-4}"; on grim "${pics}/browser.png"
windows | sed 's/^/      /'
# Each process's own share (its cgroup isn't always one podman can read).
echo "      memory: $(inside sh -c 'cat /proc/[0-9]*/smaps_rollup 2> /dev/null' | awk '/^Pss:/ { k += $2 } END { printf "%d MB", k / 1024 }')"
inside pkill -x wadbrowser
ok "closing WadBrowser goes back to the home screen" until_ok 20 in_front io.wados.WadspaceHome
sleep 1; on grim "${pics}/home.png"
inside pkill -x wadspaces-home
gone() { [[ "$(podman inspect --format '{{.State.Running}}' "${ctr}")" == false ]]; }
ok "closing its home screen ends the wadspace" until_ok 40 gone
podman logs "${ctr}" > "${pics}/log.txt" 2>&1
echo "$((fails)) failed; pictures and its log in ${pics}"
exit $((fails > 0))
