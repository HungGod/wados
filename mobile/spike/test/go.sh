# go.sh a b c: build, then run those checks at the same time
cd "$(dirname "$0")" && python3 -I ../make.py | tail -1; for f in "$@"; do timeout 60 node $f.mjs 2>&1 | sed "s/^/$f: /" & done; wait
