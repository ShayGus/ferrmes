#!/bin/sh
# usage: quick.sh ENVIRONMENT HERMES_CHECKOUT [gateway|storage|sessions]...
# The short check: 22 gateway files, 28 storage files and 4 recorded sessions. full.sh runs all of them.
set -u
here=$(dirname "$(readlink -f "$0")"); venv=$(readlink -f "$1"); src=$(readlink -f "$2"); shift 2
size=${HKIT_SIZE:-quick}; out=$(mktemp -d); bad=0; jobs=${HKIT_JOBS:-4}
limit=$([ "$size" = quick ] && echo 240 || echo 900)
export HKIT_SMALL=${HKIT_SMALL:-1}
for part in ${*:-gateway storage sessions}; do
    echo "== $part"; t=$(date +%s)
    if [ "$part" = sessions ]; then
        for name in $([ "$size" = quick ] && echo chat_one_question files_write_read_patch terminal mcp_tool || echo ""); do
            python3 -I "$here/sessions/sessions.py" check "$venv/bin/hermes" -k "$name" -j 1 || bad=1
        done
        [ "$size" = quick ] || python3 -I "$here/sessions/sessions.py" check "$venv/bin/hermes" -j "$jobs" || bad=1
    else
        python3 -I "$here/run_files.py" "$src" "$venv/bin/python" "$out/$part.json" -j "$jobs" -t "$limit" --list "$here/lists/${size}_$part.txt" > "$out/$part.log"
        python3 -I "$here/compare.py" "$here/results/$part.json" "$out/$part.json" --list || bad=1
    fi
    echo "$part: $(($(date +%s) - t)) seconds"
done
echo "all results: $out"
exit $bad
