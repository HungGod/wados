#!/usr/bin/env bash
# What a program looks like on the phone, without the phone: a hidden screen
# of its size (720x1600 at scale 2, so 360x800 to the program), then a picture.
#   shot.sh <out.png> <seconds> <program> [arguments…]
# The program gets a home of its own (SHOT_HOME, or an empty one).
set -euo pipefail
[[ $# -ge 3 ]] || { sed -n '2,5p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
out="$(realpath -m "$1")"; wait="$2"; shift 2
run="$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/shot.XXXXXX")"; chmod 700 "${run}"
trap 'rm -rf "${run:?}"' EXIT
home="${SHOT_HOME:-${run}/home}"; mkdir -p "${run}/conf" "${home}"
# Every window as Phosh has it: all the screen, no border.
cat > "${run}/conf/rc.xml" <<'X'
<labwc_config><core><decoration>client</decoration><gap>0</gap></core>
<windowRules><windowRule identifier="*" serverDecoration="no"><action name="Maximize"/></windowRule></windowRules></labwc_config>
X
cat > "${run}/go" <<X
wlr-randr --output HEADLESS-1 --custom-mode ${SHOT_SIZE:-720x1600} --scale ${SHOT_SCALE:-2}
sleep 0.5
HOME='${home}' XDG_CONFIG_HOME='${home}/.config' XDG_DATA_HOME='${home}/.local/share' XDG_CACHE_HOME='${home}/.cache' \
    $(printf '%q ' "$@") > '${run}/log' 2>&1 &
sleep ${wait}
grim '${out}'
kill \$! 2> /dev/null
labwc --exit
X
env -u WAYLAND_DISPLAY -u DISPLAY XDG_RUNTIME_DIR="${run}" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    WADOS_PHONE="${WADOS_PHONE-1}" GDK_BACKEND=wayland GSK_RENDERER=cairo \
    timeout $((wait + 20)) dbus-run-session labwc -C "${run}/conf" -s "bash ${run}/go" > "${run}/labwc" 2>&1 || true
[[ -s "${out}" ]] || { tail -20 "${run}/labwc" "${run}/log" >&2; exit 1; }
[[ -z "${SHOT_LOG:-}" ]] || cat "${run}/log"
