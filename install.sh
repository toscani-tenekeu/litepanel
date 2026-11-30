#!/usr/bin/env bash
# litePanel installer.
#   curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | sudo bash
# Options (environment):
#   LP_PORT=8899          panel port
#   LP_BINARY=/path       install this binary instead of downloading the latest release
#   LP_VERSION=v0.1.0     install a given release instead of the latest
set -euo pipefail

REPO="toscani-tenekeu/litepanel"
PORT="${LP_PORT:-8899}"
BIN=/usr/local/bin/litepanel

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "run this as root (sudo)."
[ -r /etc/os-release ] || die "cannot read /etc/os-release."
. /etc/os-release

ver_major="${VERSION_ID%%.*}"
case "$ID" in
  ubuntu)
    case "$VERSION_ID" in
      24.04|24.10|25.*|26.*) ;;
      22.04) warn "Ubuntu 22.04 works, but 24.04 LTS or newer is recommended." ;;
      *) die "Ubuntu $VERSION_ID is not supported. Use 24.04 LTS or newer." ;;
    esac
    FAMILY=debian ;;
  debian)
    [ "$ver_major" -ge 12 ] 2>/dev/null || die "Debian $VERSION_ID is not supported. Use Debian 12 or 13."
    FAMILY=debian ;;
  almalinux|rocky)
    [ "$ver_major" -ge 9 ] 2>/dev/null || die "$NAME $VERSION_ID is not supported. Use version 9 or 10."
    FAMILY=rhel ;;
  *) die "$PRETTY_NAME is not supported. Use Ubuntu 24.04+, Debian 12/13, AlmaLinux 9/10 or Rocky Linux 9/10." ;;
esac

case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  *) die "only x86_64 servers are supported for now." ;;
esac

[ -d /run/systemd/system ] || die "systemd is required."

say "Installing litePanel on $PRETTY_NAME"

# Only the basics: nftables for the firewall, curl and tar for addons.
need=""
command -v nft >/dev/null 2>&1 || need="$need nftables"
command -v tar >/dev/null 2>&1 || need="$need tar"
command -v curl >/dev/null 2>&1 || need="$need curl"
if [ -n "$need" ]; then
  say "Installing$need"
  if [ "$FAMILY" = debian ]; then
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq $need >/dev/null
  else
    dnf install -y -q $need >/dev/null
  fi
fi

# Binary.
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
  say "Downloading $url"
  curl -fsSL --retry 3 -o "$tmp" "$url" || die "download failed."
fi
chmod 755 "$tmp"
"$tmp" version >/dev/null || die "the downloaded binary does not run on this server."
install -m 755 "$tmp" "$BIN"

# Users, groups and folders.
getent group litepanel >/dev/null || groupadd --system litepanel
id litepanel >/dev/null 2>&1 || useradd --system --gid litepanel --no-create-home --home-dir /var/lib/litepanel --shell /usr/sbin/nologin litepanel
getent group litepanel-users >/dev/null || groupadd --system litepanel-users
install -d -m 750 -o root -g litepanel /etc/litepanel
install -d -m 700 -o litepanel -g litepanel /var/lib/litepanel
if [ ! -f /etc/litepanel/litepanel.env ]; then
  printf 'LP_PORT=%s\nLP_BIND=0.0.0.0\n' "$PORT" > /etc/litepanel/litepanel.env
fi
chown root:litepanel /etc/litepanel/litepanel.env
chmod 640 /etc/litepanel/litepanel.env
PORT="$(sed -n 's/^LP_PORT=//p' /etc/litepanel/litepanel.env | tail -1)"

# systemd units.
cat > /etc/systemd/system/litepanel-agent.service <<'EOF'
[Unit]
Description=litePanel agent (root operations)
After=network.target

[Service]
ExecStart=/usr/local/bin/litepanel agent
Restart=always
RestartSec=2
RuntimeDirectory=litepanel
RuntimeDirectoryMode=0750
RuntimeDirectoryPreserve=yes

[Install]
WantedBy=multi-user.target
EOF

cat > /etc/systemd/system/litepanel.service <<'EOF'
[Unit]
Description=litePanel web panel
After=network-online.target litepanel-agent.service
Wants=network-online.target litepanel-agent.service

[Service]
User=litepanel
Group=litepanel
EnvironmentFile=/etc/litepanel/litepanel.env
ExecStart=/usr/local/bin/litepanel panel
Restart=always
RestartSec=2
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
LockPersonality=yes
ReadWritePaths=/var/lib/litepanel /run/litepanel

[Install]
WantedBy=multi-user.target
EOF

cat > /etc/systemd/system/litepanel-firewall.service <<'EOF'
[Unit]
Description=litePanel firewall rules
Before=network-pre.target
Wants=network-pre.target
ConditionPathExists=/etc/litepanel/firewall.nft

[Service]
Type=oneshot
ExecStart=/usr/sbin/nft -f /etc/litepanel/firewall.nft
RemainAfterExit=yes

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable --now litepanel-agent.service >/dev/null 2>&1
systemctl enable litepanel.service >/dev/null 2>&1
systemctl restart litepanel.service

# Keep the panel reachable through an existing firewall.
if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
  ufw allow "$PORT/tcp" >/dev/null
elif systemctl is-active --quiet firewalld 2>/dev/null; then
  firewall-cmd --permanent --add-port="$PORT/tcp" >/dev/null && firewall-cmd --reload >/dev/null
fi

# First admin account.
for _ in $(seq 1 25); do
  [ -f /var/lib/litepanel/panel.db ] && break
  sleep 0.2
done
admin_out=""
if ! runuser -u litepanel -- "$BIN" accounts 2>/dev/null | awk 'NR>1 && $2=="admin"' | grep -q .; then
  admin_out="$(runuser -u litepanel -- "$BIN" create-admin admin)"
fi

# The address to show at the end; a missing "ip" or "hostname -I" must not stop the install.
ip="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src") print $(i+1)}' | head -1 || true)"
[ -n "$ip" ] || ip="$(hostname -I 2>/dev/null | awk '{print $1}' || true)"

echo
say "litePanel $("$BIN" version | awk '{print $2}') is installed."
echo "    Open: http://${ip:-your-server-ip}:${PORT}/"
if [ -n "$admin_out" ]; then
  echo "$admin_out" | sed 's/^/    /'
  echo "    Save this password now. Reset it later with: litepanel reset-password admin"
fi
echo
