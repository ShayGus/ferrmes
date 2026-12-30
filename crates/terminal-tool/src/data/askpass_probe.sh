SUDO_ASKPASS=/bin/false sudo -A -V >/dev/null 2>&1 || exit 1
for t in /bin/cat /bin/rm /bin/sleep; do [ -x "$t" ] || exit 1; done
d=$(umask 077 && mktemp -d "${TMPDIR:-/tmp}/hermes-sudo.XXXXXXXXXX" 2>/dev/null) || exit 1
case $d in *[\"\\\$\`]*) rm -rf -- "$d"; exit 1 ;; esac
r=1
if mkfifo "$d/l" 2>/dev/null && printf '#!/bin/sh\nexec /bin/cat -- /dev/null\n' > "$d/a" && chmod 700 "$d/a"; then
  ( exec 3<>"$d/l" ) 2>/dev/null && "$d/a" </dev/null >/dev/null 2>&1 && r=0
fi
rm -rf -- "$d"
exit $r
