__hermes_sudo_pw=; __hermes_sudo_o=(-S -p '')
__hermes_sudo_dir=$(\builtin umask 077 && \command mktemp -d "${TMPDIR:-/tmp}/hermes-sudo.XXXXXXXXXX" 2>/dev/null) || __hermes_sudo_dir=
case $__hermes_sudo_dir in *[\"\\\$\`]*) \command rm -rf -- "$__hermes_sudo_dir" 2>/dev/null; __hermes_sudo_dir= ;; esac
if \builtin test -n "$__hermes_sudo_dir" &&
@SUDO_CHECKS@  \builtin test -x /bin/cat && \builtin test -x /bin/rm && \builtin test -x /bin/sleep &&
  \command mkfifo "$__hermes_sudo_dir/p" "$__hermes_sudo_dir/l" 2>/dev/null &&
  \builtin printf '#!/bin/sh\nexit 0\n' > "$__hermes_sudo_dir/a" 2>/dev/null &&
  \command chmod 700 "$__hermes_sudo_dir/a" 2>/dev/null &&
  "$__hermes_sudo_dir/a" </dev/null >/dev/null 2>&1 &&
  \builtin printf '#!/bin/sh\nd="%s"\nuntil (set -C; : > "$d/k") 2>/dev/null; do [ -d "$d" ] || exit 1; /bin/sleep 0.1 2>/dev/null || /bin/sleep 1; done\n/bin/cat -- "$d/p" 2>/dev/null; r=$?\n/bin/rm -f "$d/k"\nexit $r\n' "$__hermes_sudo_dir" >| "$__hermes_sudo_dir/a" 2>/dev/null && \command chmod 700 "$__hermes_sudo_dir/a" 2>/dev/null &&
  \exec 19<>"$__hermes_sudo_dir/l"; then
  IFS= \builtin read -r __hermes_sudo_pw || \builtin :
  __hermes_sudo_i=1
  while \builtin test "$__hermes_sudo_i" -lt @COUNT@; do
    IFS= \builtin read -r __hermes_sudo_x || \builtin break; __hermes_sudo_i=$((__hermes_sudo_i + 1))
  done
  \builtin unset __hermes_sudo_x __hermes_sudo_i
  __hermes_sudo_o=(-A)
( ( \exec 8<"$__hermes_sudo_dir/l" 19>&- </dev/null >/dev/null 2>&1
    \builtin trap '' HUP PIPE; \builtin trap '\builtin :' TERM
    __hermes_sudo_n=@COUNT@
    { __hermes_sudo_i=0
  while \builtin test "$__hermes_sudo_i" -lt "$__hermes_sudo_n"; do
    __hermes_sudo_i=$((__hermes_sudo_i + 1))
    { if \builtin test "$__hermes_sudo_i" -lt "$__hermes_sudo_n"; then
        ( \command mkfifo "$__hermes_sudo_dir/q" ) && ( \command mv -f "$__hermes_sudo_dir/q" "$__hermes_sudo_dir/p" )
      else ( \command rm -f "$__hermes_sudo_dir/p" ); fi >/dev/null 2>&1
      \builtin printf '%s\n' "$__hermes_sudo_pw"; } > "$__hermes_sudo_dir/p" || \builtin break
  done; } 8<&- &
    __hermes_sudo_w=$!
    \builtin unset __hermes_sudo_pw
    __hermes_sudo_t=@TIMEOUT@; __hermes_sudo_g=0
    while \builtin :; do
      SECONDS=0; \builtin read -r -t 2 __hermes_sudo_x <&8; __hermes_sudo_r=$?
      if \builtin test "$__hermes_sudo_r" -le 128 && \builtin test "$SECONDS" -lt 1; then \builtin break; fi
      if \builtin kill -0 $$ 2>/dev/null; then \builtin continue; fi
      if \builtin test @BG@ -eq 0; then \builtin break; fi
      __hermes_sudo_g=$((__hermes_sudo_g + 2))
      if \builtin test "$__hermes_sudo_g" -ge "$__hermes_sudo_t"; then \builtin break; fi
    done
\builtin kill "$__hermes_sudo_w" 2>/dev/null
\exec 7<>"$__hermes_sudo_dir/p" 2>/dev/null
\command rm -rf "$__hermes_sudo_dir"
\exec 7>&-
  ) & )
else
  \builtin test -z "$__hermes_sudo_dir" || \command rm -rf -- "$__hermes_sudo_dir" 2>/dev/null
  __hermes_sudo_dir=
fi
\builtin unset __hermes_sudo_pw
