#!/usr/bin/env bash
# litePanel installer: downloads the litePanel binary, checks it, and runs
# `litepanel install`, which sets everything up (and updates an existing install).
#   curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | sudo bash
# Options (environment):
#   LP_PORT=8899          panel port (when not given and busy, the next free one is used)
#   LP_YES=1              do not ask for confirmation on a server that already runs services
#   LP_HTTP=1             serve plain HTTP (only behind your own HTTPS proxy)
#   LP_FORCE=1            install even when another control panel is found
#   LP_BINARY=/path       install this binary instead of downloading the latest release
#   LP_VERSION=v0.1.0     install a given release instead of the latest
#   LP_NO_WIZARD=1        skip the setup wizard: create the admin now and print its password
#   LP_ADMIN_USER=name    same, with this admin username (default "admin")
set -euo pipefail

REPO="toscani-tenekeu/litepanel"

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run this as root (sudo)."
case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  *) die "only x86_64 servers are supported for now." ;;
esac

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
if [ -n "${LP_BINARY:-}" ]; then
  cp "$LP_BINARY" "$tmp"
else
  if [ -n "${LP_VERSION:-}" ]; then
    url="https://github.com/$REPO/releases/download/$LP_VERSION/litepanel-$ARCH-linux"
  else
    url="https://github.com/$REPO/releases/latest/download/litepanel-$ARCH-linux"
  fi
  if command -v curl >/dev/null 2>&1; then get() { curl -fsSL --retry 3 "$@"; }
  elif command -v wget >/dev/null 2>&1; then get() { if [ "$1" = -o ]; then wget -qO "$2" "$3"; else wget -qO- "$1"; fi; }
  else die "curl or wget is needed to download litePanel."; fi
  say "Downloading $url"
  get -o "$tmp" "$url" || die "download failed."
  sum="$(get "$url.sha256" | awk '{print $1}')" || die "could not download the checksum."
  [ "$sum" = "$(sha256sum "$tmp" | awk '{print $1}')" ] || die "the download does not match its checksum. Try again."
fi
chmod 755 "$tmp"
"$tmp" version >/dev/null || die "the downloaded binary does not run on this server."
# Older releases have no built-in installer: they need their own install.sh.
case "$("$tmp" help)" in *$'\n  install '*) ;; *) die "this litePanel release is older than this installer. Use its own: https://raw.githubusercontent.com/$REPO/${LP_VERSION:-main}/install.sh" ;; esac
"$tmp" install
