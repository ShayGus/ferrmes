#!/bin/sh
# usage: make_env.sh HERMES_VENV NEW_VENV HERMES_CHECKOUT [GATEWAY_PROGRAM|-] [STORE_PROGRAM ARGS...]
# Makes a copy of the Hermes test environment with the gateway switch in it. The Hermes checkout is not changed.
# Each gateway gets the FERRMES_ variables that are set now, such as FERRMES_LIVE=1.
set -eu
old=$(readlink -f "$1"); new=$(readlink -m "$2"); src=$(readlink -f "$3"); gw=; [ "${4:--}" = - ] || gw=$(readlink -f "$4")
[ $# -gt 4 ] && { shift 4; store=$(python3 -I -c "import json,sys; print(json.dumps(sys.argv[1:]))" "$@"); } || store=null
here=$(dirname "$(readlink -f "$0")")
if [ ! -d "$new" ]; then
    cp -al "$old" "$new"
    { grep -IlF "$old" "$new"/bin/* || true; } | while read -r f; do [ -L "$f" ] || sed -i "s|$old|$new|g" "$f"; done
fi
sp=$(echo "$new"/lib/python3*/site-packages)
rm -f "$new/hkit.json" "$sp"/hkit_* "$sp"/ferrmes_*  # a link can lead to the environment that this one was copied from
cp "$here"/switch/*.py "$sp/"
for name in rules wire; do cp "$here/../crates/base/src/rules/$name.py" "$sp/ferrmes_$name.py"; done
echo "import hkit_switch" > "$sp/hkit_switch.pth"
variables=$(python3 -I -c "import json,os; print(json.dumps({k: v for k, v in os.environ.items() if k.startswith('FERRMES_')}))")
[ -n "$gw" ] && gw="\"$gw\"" || gw=null
printf '{"checkout": "%s", "kit": "%s", "log": "%s/gateway-starts.jsonl", "results": "%s/results.jsonl", "gateway": %s, "store": %s, "bridge": %s, "variables": %s}\n' \
    "$src" "$here" "$new" "$new" "$gw" "$store" "${HKIT_BRIDGE_COMMAND:-null}" "$variables" > "$new/hkit.json"
cat "$new/hkit.json"
