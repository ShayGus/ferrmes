#!/bin/sh
# usage: make_env.sh HERMES_VENV NEW_VENV HERMES_CHECKOUT [GATEWAY_PROGRAM|-] [STORE_PROGRAM ARGS...]
# Makes a copy of the Hermes test environment with the gateway switch in it. The Hermes checkout is not changed.
set -eu
old=$(readlink -f "$1"); new=$(readlink -m "$2"); src=$(readlink -f "$3"); gw=; [ "${4:--}" = - ] || gw=$(readlink -f "$4")
[ $# -gt 4 ] && { shift 4; store=$(python3 -I -c "import json,sys; print(json.dumps(sys.argv[1:]))" "$@"); } || store=null
here=$(dirname "$(readlink -f "$0")")
if [ ! -d "$new" ]; then
    cp -al "$old" "$new"
    { grep -IlF "$old" "$new"/bin/* || true; } | while read -r f; do [ -L "$f" ] || sed -i "s|$old|$new|g" "$f"; done
fi
sp=$(echo "$new"/lib/python3*/site-packages)
cp "$here"/switch/*.py "$sp/"
echo "import hkit_switch" > "$sp/hkit_switch.pth"
[ -n "$gw" ] && gw="\"$gw\"" || gw=null
printf '{"checkout": "%s", "log": "%s/gateway-starts.jsonl", "gateway": %s, "store": %s}\n' "$src" "$new" "$gw" "$store" > "$new/hkit.json"
cat "$new/hkit.json"
