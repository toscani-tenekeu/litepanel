#!/usr/bin/env bash
# Removes litePanel. Hosting accounts (Linux users and their files) are kept
# unless you pass --purge.
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run this as root (sudo)." >&2; exit 1; }

purge=0
[ "${1:-}" = "--purge" ] && purge=1

# One by one: systemctl gives up on all of them when one is missing (the firewall
# unit only exists with the Firewall addon).
for u in litepanel.service litepanel-agent.service litepanel-firewall.service litepanel-quota.service; do
  systemctl disable --now "$u" 2>/dev/null || true
done
nft list table inet litepanel >/dev/null 2>&1 && nft delete table inet litepanel || true
nft delete table inet litepanel 2>/dev/null || true

if [ "$purge" = 1 ] && getent group litepanel-users >/dev/null; then
  for u in $(getent group litepanel-users | cut -d: -f4 | tr ',' ' '); do
    pkill -KILL -u "$u" 2>/dev/null || true
    userdel -r "$u" 2>/dev/null || true
    echo "removed account $u"
  done
  groupdel litepanel-users 2>/dev/null || true
fi

rm -f /etc/systemd/system/litepanel.service /etc/systemd/system/litepanel-agent.service /etc/systemd/system/litepanel-firewall.service /etc/systemd/system/litepanel-quota.service
rm -rf /usr/local/lib/litepanel
rm -f /etc/systemd/system/user-*.slice.d/50-litepanel.conf
systemctl daemon-reload
rm -f /usr/local/bin/litepanel
rm -rf /etc/litepanel /var/lib/litepanel /run/litepanel
userdel litepanel 2>/dev/null || true
groupdel litepanel 2>/dev/null || true
echo "litePanel removed.$([ "$purge" = 1 ] || echo ' Hosting accounts were kept; run with --purge to remove them too.')"
