#!/usr/bin/env bash
# The phone's shell for real, without the phone: on a hidden screen of its
# size (720x1600 at scale 2: 360x800 points), with a wadd that keeps
# everything in memory (apps/wadd/examples/pretend.rs) and the sample
# wadspaces, each showing its own home screen and opening real windows.
#   try.sh <shots folder> <script>
# The script is sourced: `finger <steps>` (crates/wad-wayland/examples/pointer.rs)
# and `pic <name>` are there. TRY_NAME: several at once. TRY_LOG=1 prints the log.
# TRY_LOCK=1: it's locked. TRY_SETUP=1: it's new.
set -euo pipefail
[[ $# -eq 2 ]] || { sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
root="$(cd "$(dirname "$0")/../.." && pwd)"
mkdir -p "$1"; shots="$(realpath "$1")"; script="$(realpath "$2")"
cd "${root}"
# TRY_FAST=1: as quick as on the phone, to read WADOS_FRAMES=1's numbers (TRY_LOG=1).
if [[ -n "${TRY_FAST:-}" ]]; then
  export CARGO_PROFILE_DEV_OPT_LEVEL=3 CARGO_PROFILE_DEV_DEBUG=0
  export CARGO_TARGET_DIR="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}/fast"
fi
# What it runs is what's in the source (a moment when nothing has changed).
cargo build -q -p wados-phone -p wadspaces-home -p wados-files -p wados-phone-settings -p wados-builder
cargo build -q -p wadd --example pretend
cargo build -q -p wad-wayland --example pointer
target="${CARGO_TARGET_DIR:-${root}/target}"
export PATH="${target}/debug:${PATH}" HL_NAME="phone-${TRY_NAME:-$$}"
. tools/headless.sh
tmp="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/try-phone.XXXXXX")"
pids=()
cleanup() {
  set +e
  for p in "${pids[@]}"; do kill "$p" 2> /dev/null; wait "$p" 2> /dev/null; done
  stop_labwc
  [[ -z "${TRY_LOG:-}" ]] || cat "${tmp}/log"
  rm -rf "${tmp:?}"
}
trap cleanup EXIT
mkdir -p "${tmp}/apps" "${tmp}/home/Documents"
echo 'Lemons, coffee, bread' > "${tmp}/home/Documents/Shopping.txt"
app() { printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=%s\nExec=%s\n' "$2" "$3" "$4" > "${tmp}/apps/$1.desktop"; }
app 01-foot Terminal utilities-terminal "foot -o colors.background=1a1326 -f monospace:size=11"
app 02-files Files "${root}/assets/apps/obsidian/icon.png" "wados-files"
HL_CONFIG="${root}/mobile/os/usr/share/wados-phone/labwc" start_labwc 1
in_labwc wlr-randr --output HEADLESS-1 --custom-mode 720x1600 --scale 2 > /dev/null
python3 tools/seed-library.py "${tmp}/state" > /dev/null
printf '[machine]\nid = "m-surface"\nname = "Phone"\n[daemon]\nscreen_dir = "%s/screen"\n' "${tmp}" > "${tmp}/wadd.toml"
export WADD_SOCKET="${tmp}/wadd.sock" HOME="${tmp}/home" XDG_RUNTIME_DIR="${hl_rt}" GSK_RENDERER="${GSK_RENDERER:-cairo}"
export XDG_CONFIG_HOME="${HOME}/.config" XDG_DATA_HOME="${HOME}/.local/share" XDG_CACHE_HOME="${HOME}/.cache"
export GDK_DEBUG=no-portals GTK_USE_PORTAL=0 GTK_A11Y=none GDK_BACKEND=wayland WADOS_PHONE=1
# A phone's battery, light and lamp; a PIN of 2468, asked for with TRY_LOCK=1.
sys="${tmp}/sys"
mkdir -p "${sys}/power_supply/battery" "${sys}/backlight/panel" "${sys}/leds/white:flash"
put() { printf '%s\n' "$2" > "${sys}/$1"; }
put power_supply/battery/type Battery; put power_supply/battery/status Discharging; put power_supply/battery/capacity 64
put backlight/panel/brightness 1400; put backlight/panel/max_brightness 4095
put leds/white:flash/brightness 0; put leds/white:flash/max_brightness 100
export WADOS_SYS="${sys}" WADOS_LOGIND_DRY_RUN=1 WADOS_TEST_PIN=2468
[[ -n "${TRY_LOCK:-}" ]] || export WADOS_NO_LOCK=1
# TRY_SETUP=1: a new phone's first start.
if [[ -n "${TRY_SETUP:-}" ]]; then mkdir "${tmp}/setup"; echo key > "${tmp}/setup/key"; export WADOS_TEST_SETUP="${tmp}/setup"; fi
PRETEND_PHONE="${tmp}/apps" "${target}/debug/examples/pretend" "${tmp}/wadd.toml" "${WADD_SOCKET}" "${tmp}/state" >> "${tmp}/log" 2>&1 &
pids+=($!)
for _ in $(seq 60); do [[ -S "${WADD_SOCKET}" ]] && break; sleep 0.05; done
in_labwc dbus-run-session -- env RUST_BACKTRACE=1 wados-phone --finger >> "${tmp}/log" 2>&1 &
pids+=($!)
finger() { in_labwc "${target}/debug/examples/pointer" 360 800 "$@"; }
# A key, as `wtype` names it (XF86PowerOff).
key() { in_labwc wtype "$@"; }
# A notification, on this phone's own bus: `note <title> <text>`.
note() {
  local p bus
  for p in $(pgrep -x wados-phone); do
    tr '\0' '\n' < "/proc/$p/environ" | grep -qxF "XDG_RUNTIME_DIR=${hl_rt}" || continue
    bus="$(tr '\0' '\n' < "/proc/$p/environ" | sed -n 's/^DBUS_SESSION_BUS_ADDRESS=//p')"
    DBUS_SESSION_BUS_ADDRESS="${bus}" gdbus call --session --dest org.freedesktop.Notifications \
      --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify \
      Files 0 folder "$1" "$2" '[]' '{}' -- -1 > /dev/null
  done
}
pic() { shot HEADLESS-1 "${shots}/$1.png"; }
for _ in $(seq 100); do grep -q "apps' display is" "${tmp}/log" && break; sleep 0.1; done
sleep 2.5
# shellcheck disable=SC1090
. "${script}"
if ! kill -0 "${pids[1]}" 2> /dev/null; then echo "wados-phone ended:" >&2; tail -30 "${tmp}/log" >&2; exit 1; fi
