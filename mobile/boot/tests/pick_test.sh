#!/bin/bash
# boot/start's choice of entry: newest by number, not by name.
set -euo pipefail
s="$(cd "$(dirname "$0")/.." && pwd)/start"; t="$(mktemp -d)"; trap 'rm -rf "${t}"' EXIT
sh -n "${s}"
printf 'title WadOS 44 (ostree:1)\nversion 9\nlinux /x\n' > "${t}/ostree-1.conf"
printf 'title WadOS 44 (ostree:0)\nversion 10\nlinux /x\n' > "${t}/ostree-2.conf"
is() { [[ "$2" == "$3" ]] || { echo "$1: wanted '$3', got '$2'" >&2; exit 1; }; }
is newest "$(sh "${s}" pick 1 "${t}"/*.conf)" "${t}/ostree-2.conf"
is older "$(sh "${s}" pick 2 "${t}"/*.conf)" "${t}/ostree-1.conf"
is "no third" "$(sh "${s}" pick 3 "${t}"/*.conf)" ""
is none "$(sh "${s}" pick 1 "${t}"/none/*.conf)" ""
echo "ok: boot entry"
