#!/usr/bin/env bash
# The shell for real on a headless labwc the Surface Book 2's size (3000 x
# 2000 at 200%: 1500 x 1000 points), on a wadd of its own holding the
# spike's populated sample (tools/seed-library.py), with screenshots:
#
#   apps/wados-shell/dev/try.sh [shots dir]     (default .build/shell)
#   TRY_KEEP=1 …                                 leave it running; prints how to reach it
#   TRY_OUTPUTS=2 …                              a second display (1920 x 1080 beside it)
#   TRY_NAME=home …                              a session of its own (several can run at once)
#   TRY_FULLSCREEN=1 …                           also open a wadspace full screen (needs the base image)
#   TRY_SAMPLE=1 …                               wadd serve --sample: phase 6's tailnet, peers and GitHub
#                                                as sample data (apps/wadd/src/fake_phase6.rs)
#   TRY_PRETEND=1 …                              wadd with everything in memory (apps/wadd/examples/pretend.rs):
#                                                wadspaces build and open at once, each a coloured window
#   TRY_THEN=script.sh …                         source it after the shots, before it stops (in_labwc,
#                                                shot, wait_for, $tmp, $home and $shots are there)
#
# The shell runs with a home of its own (the spike's sample Desktop), never the
# real one, and a session bus of its own with no desktop portals: a file dialog
# or an app it opens stays in this headless session, off your real desktop.
#
# Shots: launcher.png, desktop.png (and display-2.png, fullscreen.png).
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$root"
shots=${1:-$root/.build/shell}
mkdir -p "$shots"
cargo build -q -p wadd -p wados-shell -p wadsctl -p wados-settings -p wados-files
# CARGO_TARGET_DIR: binaries built elsewhere (a build of its own, beside others').
[[ -n "${TRY_PRETEND:-}" ]] && cargo build -q -p wadd --example pretend
export PATH="${CARGO_TARGET_DIR:-$root/target}/debug:$PATH"
export HL_NAME=${TRY_NAME:-try}
. tools/headless.sh
tmp=$(mktemp -d /tmp/wados-shell-try.XXXXXX)
outputs=${TRY_OUTPUTS:-1}
name=${TRY_NAME:-try}
export HL_NAME=$name
opened=""

cleanup() {
  set +e
  [[ -n "${TRY_KEEP:-}" ]] && return
  in_labwc wadsctl quit >/dev/null 2>&1
  # labwc first: the apps the session opened (Settings, Files) follow wadd's
  # events, and wadd waits for those to close before it stops.
  stop_labwc
  [[ -n "${wadd_pid:-}" ]] && kill "$wadd_pid" 2>/dev/null && wait "$wadd_pid" 2>/dev/null
  # Only what this run opened (other sessions may be running theirs).
  for id in $opened; do
    [[ -n "${TRY_PRETEND:-}" ]] && continue
    systemctl --user stop "wad-$id.service" >/dev/null 2>&1
    rm -f "${XDG_RUNTIME_DIR}/containers/systemd/wad-$id.container"
  done
  [[ -n "$opened" ]] && systemctl --user daemon-reload 2>/dev/null
  rm -rf "$tmp"
}
trap cleanup EXIT

python3 tools/seed-library.py "$tmp/state" >/dev/null
# A home of its own, so the shell never sees (or moves, or trashes) the real
# one's files: the spike's sample Desktop (sim/scenarios homeTree).
home=$tmp/home
mkdir -p "$home/Desktop/Thesis" "$home/.config" "$home/.local/share/Trash/files" "$home/.local/share/Trash/info" "$home/.cache"
for c in "01 Introduction.md" "02 Method.md" "03 Results.md" "references.bib"; do
  printf '# %s\n\nDraft.\n' "${c%.*}" >"$home/Desktop/Thesis/$c"
done
printf '%%PDF-1.4\n%%%%EOF\n' >"$home/Desktop/Pitch deck.pdf"
printf 'Things to do\n\n- Try the Apps window (and Alt+Space)\n- Stream VanuaAcademy to the client\n- Copy the sprites from Desk\n' >"$home/Desktop/notes.txt"
if command -v rsvg-convert >/dev/null; then
  rsvg-convert -w 512 assets/wallpapers/art/bloom.svg -o "$home/Desktop/moodboard.png"
else
  cp assets/apps/krita/icon.png "$home/Desktop/moodboard.png"
fi
cat >"$tmp/wadd.toml" <<TOML
[machine]
id = "m-surface"
name = "Surface"
[daemon]
screen_dir = "$tmp/screen"
TOML
start_labwc "$outputs"
in_labwc wlr-randr --output HEADLESS-1 --custom-mode 3000x2000 --scale 2 >/dev/null 2>&1 || true
if [[ "$outputs" -ge 2 ]]; then
  in_labwc wlr-randr --output HEADLESS-2 --custom-mode 1920x1080 --pos 1500,0 >/dev/null 2>&1 || true
fi
in_labwc wlr-randr --output HEADLESS-1 --pos 0,0 >/dev/null 2>&1 || true

export WADD_SOCKET=$tmp/wadd.sock
# wadd's ~ is the test's home too (photos, COPY sources), never the real one.
serve=(wadd serve --user --config "$tmp/wadd.toml" --socket "$WADD_SOCKET" --state-dir "$tmp/state" ${TRY_SAMPLE:+--sample})
if [[ -n "${TRY_PRETEND:-}" ]]; then
  serve=("${CARGO_TARGET_DIR:-$root/target}/debug/examples/pretend" "$tmp/wadd.toml" "$WADD_SOCKET" "$tmp/state")
fi
HOME="$home" "${serve[@]}" >"$tmp/wadd.log" 2>&1 &
wadd_pid=$!
for _ in $(seq 50); do [[ -S "$WADD_SOCKET" ]] && break; sleep 0.1; done

in_labwc env WADD_SOCKET="$WADD_SOCKET" WADOS_NO_LOCK=1 GSK_RENDERER=cairo WADOS_PRIMARY=HEADLESS-1 \
  HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share" XDG_CACHE_HOME="$home/.cache" \
  GDK_DEBUG=no-portals GTK_USE_PORTAL=0 GTK_A11Y=none dbus-run-session -- wados-shell >"$tmp/shell.log" 2>&1 &
for _ in $(seq 100); do in_labwc wadsctl ping >/dev/null 2>&1 && break; sleep 0.1; done
for _ in $(seq 50); do in_labwc wadsctl wadd 2>/dev/null | grep -q "connected=true" && break; sleep 0.1; done
echo "shell: $(in_labwc wadsctl wadd)"
# Software rendering at 3000 x 2000 is slow (a frame can take half a second):
# wait for things to settle before each shot.
wait_for() { for _ in $(seq 80); do in_labwc wadsctl "$1" 2>/dev/null | grep -q "$2" && return; sleep 0.25; done; }
# It starts on the desktop; the launcher comes over it, and goes again.
sleep 2
shot HEADLESS-1 "$shots/desktop.png"
[[ "$outputs" -ge 2 ]] && shot HEADLESS-2 "$shots/display-2.png"
in_labwc wadsctl page home >/dev/null
wait_for home "moving=false"
sleep 2
shot HEADLESS-1 "$shots/launcher.png"
in_labwc wadsctl page desktop >/dev/null
sleep 1

if [[ -n "${TRY_FULLSCREEN:-}" ]] && podman image exists localhost/wados-base:44; then
  # A wadspace with only the command line runs the base as it is.
  id=$(curl -s --unix-socket "$WADD_SOCKET" -H 'content-type: application/json' \
    -d "{\"op\":{\"op\":\"space.create\",\"name\":\"Try $name\"}}" http://wadd/v1/ops | python3 -c 'import json,sys; print(json.load(sys.stdin)["created"])')
  opened="$id"
  curl -s --unix-socket "$WADD_SOCKET" -H 'content-type: application/json' \
    -d "{\"op\":{\"op\":\"apps.add\",\"ws\":\"$id\",\"app\":\"terminal\"}}" http://wadd/v1/ops >/dev/null
  curl -s --unix-socket "$WADD_SOCKET" -X POST http://wadd/v1/wadspaces/$id/build >/dev/null
  curl -s --unix-socket "$WADD_SOCKET" -H 'content-type: application/json' -d '{"display":"screen"}' \
    http://wadd/v1/wadspaces/$id/open >/dev/null
  for _ in $(seq 60); do
    in_labwc wadsctl wm list | grep -q "wadspace $id .*fullscreen" && break
    sleep 0.5
  done
  echo "windows: $(in_labwc wadsctl wm list)"
  sleep 1
  shot HEADLESS-1 "$shots/fullscreen.png"
fi
if [[ -n "${TRY_THEN:-}" ]]; then
  # shellcheck disable=SC1090
  . "$TRY_THEN"
fi
echo "shots in $shots"
if [[ -n "${TRY_KEEP:-}" ]]; then
  echo "kept: XDG_RUNTIME_DIR=$hl_rt WAYLAND_DISPLAY=$hl_display WADD_SOCKET=$WADD_SOCKET; logs in $tmp"
fi
