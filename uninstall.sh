#!/usr/bin/env bash
# Removes litePanel (runs `litepanel uninstall`). Hosting accounts (Linux users and
# their files) are kept unless you pass --purge.
set -euo pipefail
BIN=/usr/local/bin/litepanel
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run this as root (sudo)."
[ -x "$BIN" ] || die "litePanel is not installed here ($BIN is missing)."
case "$("$BIN" help)" in
  *$'\n  uninstall '*) ;;
  *) v="$("$BIN" version | awk '{print $2}')"
     die "litePanel $v has no built-in uninstaller. Use its own: curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/v$v/uninstall.sh | bash" ;;
esac
exec "$BIN" uninstall "$@"
