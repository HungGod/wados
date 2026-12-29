#!/usr/bin/env bash
# Checks a built kernel .config has every option a fragment asks for.
#   mobile/scripts/check-config.sh .config [fragment, container.config unless told]
set -euo pipefail
config="${1:?which .config?}"; fragment="${2:-$(dirname "$0")/../kernel/container.config}"
bad=0
while read -r line; do
    grep -qxF -- "${line}" "${config}" && continue
    echo "wants ${line}; has: $(grep -E "^(# )?${line%%=*}[= ]" "${config}" || echo nothing)" >&2; bad=1
done < <(grep '^CONFIG_' "${fragment}")
[[ "${bad}" == 0 ]] && echo "ok: $(grep -c '^CONFIG_' "${fragment}") options"
exit "${bad}"
