#!/usr/bin/env bash
# litePanel installer.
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
  almalinux|rocky|centos)
    # centos: CentOS Stream (the old CentOS Linux 7/8 stops at the version check).
    [ "$ver_major" -ge 9 ] 2>/dev/null || die "$NAME $VERSION_ID is not supported. Use version 9 or 10."
    FAMILY=rhel ;;
  *) die "$PRETTY_NAME is not supported. Use Ubuntu 24.04+, Debian 12/13, AlmaLinux 9/10, Rocky Linux 9/10 or CentOS Stream 9/10." ;;
esac

case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  *) die "only x86_64 servers are supported for now." ;;
esac

[ -d /run/systemd/system ] || die "systemd is required."

say "Installing litePanel on $PRETTY_NAME"

# ---- checks before anything is changed (first install only) ----
FRESH=1
[ -f /etc/litepanel/litepanel.env ] && FRESH=0

port_busy() { # port
  if command -v ss >/dev/null 2>&1; then [ -n "$(ss -Hltn "sport = :$1" 2>/dev/null)" ]
  else (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; fi
}

if [ "$FRESH" = 1 ]; then
  for d in /usr/local/cpanel /usr/local/directadmin /usr/local/psa /usr/local/hestia /usr/local/vesta /usr/local/CyberCP /www/server/panel; do
    [ -d "$d" ] || continue
    [ -n "${LP_FORCE:-}" ] || die "another control panel is installed ($d). Two panels break each other: use an empty server (or LP_FORCE=1 at your own risk)."
    warn "another control panel is installed ($d)."
  done

  free_mb=$(df -Pm /usr | awk 'NR==2 {print $4}')
  [ "${free_mb:-0}" -ge 500 ] || die "less than 500 MB of free disk space (${free_mb:-0} MB). Free some space first."
  ram_mb=$(awk '/^MemTotal:/ {print int($2 / 1024)}' /proc/meminfo)
  [ "${ram_mb:-0}" -ge 450 ] || warn "only ${ram_mb} MB of memory: 512 MB or more is recommended."

  found=""
  for s in nginx apache2 httpd lighttpd caddy mariadb mysqld mysql postgresql postfix exim4 dovecot named bind9 docker; do
    systemctl is-active --quiet "$s" 2>/dev/null && found="$found $s"
  done
  if [ -n "$found" ]; then
    warn "this server already runs:$found"
    echo "    An empty server is recommended. Nothing listed above is changed unless you later" >&2
    echo "    install or adopt the matching addon in litePanel." >&2
    # With "curl | bash" the script is on standard input, so the answer comes from the terminal.
    if [ -z "${LP_YES:-}${LP_NO_WIZARD:-}" ] && [ -t 1 ] && { : </dev/tty; } 2>/dev/null; then
      printf '    Continue anyway? [y/N] ' >&2
      answer=""
      read -r answer </dev/tty || true
      case "$answer" in y|Y|yes|o|O|oui) ;; *) die "stopped. Nothing was changed." ;; esac
    fi
  fi

  if port_busy "$PORT"; then
    [ -z "${LP_PORT:-}" ] || die "port $PORT is already used by another program. Choose another LP_PORT."
    for p in $(seq 8900 8920); do
      port_busy "$p" || { warn "port $PORT is already used: the panel will use port $p."; PORT=$p; break; }
    done
    ! port_busy "$PORT" || die "ports 8899 to 8920 are all used. Choose a free one with LP_PORT."
  fi
fi

# Waits for the package manager: a new server often runs its own updates right after boot.
apt_wait() { # apt-get arguments
  local i err
  err="$(mktemp)"
  for i in $(seq 1 60); do
    DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 "$@" >/dev/null 2>"$err" && { rm -f "$err"; return 0; }
    grep -q 'Could not get lock\|Unable to acquire' "$err" || break
    [ "$i" = 1 ] && say "Waiting for another package installation to finish"
    sleep 10
  done
  cat "$err" >&2
  rm -f "$err"
  return 1
}

# Only the basics: curl and tar for addons. Everything else (the firewall's
# nftables, archive tools...) comes with the addon that needs it.
need=""
command -v tar >/dev/null 2>&1 || need="$need tar"
command -v curl >/dev/null 2>&1 || need="$need curl"
if [ -n "$need" ]; then
  say "Installing$need"
  if [ "$FAMILY" = debian ]; then
    apt_wait update -qq || warn "the package lists could not be refreshed."
    apt_wait install -y -qq $need || die "could not install$need."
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
  sum="$(curl -fsSL --retry 3 "$url.sha256" | awk '{print $1}')" || die "could not download the checksum."
  [ "$sum" = "$(sha256sum "$tmp" | awk '{print $1}')" ] || die "the download does not match its checksum. Try again."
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
PORT="${PORT:-8899}"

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

# The firewall's boot unit comes with the Firewall addon.

# Disk quotas, so package disk limits are enforced. Turned on in the background
# (it may install the kernel's quota module) and checked again at every boot.
install -d -m 755 /usr/local/lib/litepanel
cat > /usr/local/lib/litepanel/quota-setup.sh <<'QUOTA'
#!/bin/bash
# litePanel: turns on disk quotas for /home so package disk limits are enforced.
# Runs at install and at every boot (litepanel-quota.service); safe to run again.
set -u
log() { echo "litepanel-quota: $*"; }
pm() {
  # Waits for apt's lock (another install, or the litePanel package itself finishing).
  if command -v apt-get >/dev/null 2>&1; then DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=600 install -y -qq "$@" >/dev/null 2>&1
  else dnf install -y -q "$@" >/dev/null 2>&1; fi
}
mnt=$(findmnt -no TARGET --target /home)
fs=$(findmnt -no FSTYPE --target /home)
opts() { findmnt -no OPTIONS --target /home; }

# Adds a mount option to the /etc/fstab line of $mnt.
fstab_add() { # option
  awk -v m="$mnt" -v o="$1" 'BEGIN{OFS="\t"} $0 !~ /^[ \t]*#/ && $2 == m && $4 !~ ("(^|,)" o "(,|$)") {$4 = $4 "," o} {print}' /etc/fstab > /etc/fstab.lp-new \
    && cat /etc/fstab.lp-new > /etc/fstab; rm -f /etc/fstab.lp-new
}

command -v setquota >/dev/null 2>&1 || pm quota || true
command -v setquota >/dev/null 2>&1 || { log "the quota tools could not be installed; disk limits are not enforced"; exit 0; }

case "$fs" in
  ext4|ext3)
    # Ubuntu's cloud kernels keep the quota module in linux-modules-extra.
    if ! modprobe -q quota_v2 2>/dev/null && ! grep -q 'quota_v2' "/lib/modules/$(uname -r)/modules.builtin" 2>/dev/null; then
      command -v apt-get >/dev/null 2>&1 && pm "linux-modules-extra-$(uname -r)"
      modprobe -q quota_v2 2>/dev/null || { log "this kernel has no quota support; disk limits are not enforced"; exit 0; }
    fi
    if ! opts | grep -qw usrquota; then
      fstab_add usrquota
      mount -o remount,usrquota "$mnt" || { log "could not turn on quotas for $mnt"; exit 0; }
    fi
    if ! quotaon -pu "$mnt" 2>/dev/null | grep -q 'is on'; then
      quotacheck -cum "$mnt" >/dev/null 2>&1
      quotaon -u "$mnt" || { log "could not turn on quotas for $mnt"; exit 0; }
    fi
    ;;
  xfs)
    if ! opts | grep -qwE 'usrquota|uquota'; then
      # XFS only turns quotas on at mount time: once for the next boot.
      fstab_add uquota
      if [ "$mnt" = / ]; then
        if command -v grubby >/dev/null 2>&1; then grubby --update-kernel=ALL --args=rootflags=uquota
        elif [ -f /etc/default/grub ] && ! grep -q 'rootflags=uquota' /etc/default/grub; then
          sed -i 's/^GRUB_CMDLINE_LINUX="/GRUB_CMDLINE_LINUX="rootflags=uquota /' /etc/default/grub
          if command -v update-grub >/dev/null 2>&1; then update-grub >/dev/null 2>&1; else grub2-mkconfig -o /boot/grub2/grub.cfg >/dev/null 2>&1; fi
        fi
      fi
      touch /run/reboot-required
      log "disk quotas turn on after the next reboot"
      exit 0
    fi
    ;;
  *)
    log "disk quotas are not supported on $fs; disk limits are not enforced"
    exit 0
    ;;
esac

# Limits saved while quotas were off.
litepanel quotas 2>/dev/null | while read -r u d i; do
  { [ "${d:-0}" -gt 0 ] || [ "${i:-0}" -gt 0 ]; } || continue
  id "$u" >/dev/null 2>&1 && setquota -u "$u" $((d * 1024)) $((d * 1024)) "$i" "$i" "$mnt"
done
log "disk quotas are on for $mnt"
QUOTA
chmod 755 /usr/local/lib/litepanel/quota-setup.sh

cat > /etc/systemd/system/litepanel-quota.service <<'EOF'
[Unit]
Description=litePanel disk quotas
After=local-fs.target network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/local/lib/litepanel/quota-setup.sh
TimeoutStartSec=900
# It may install a kernel module package (and rebuild the initramfs): stay out of the way.
Nice=19
CPUSchedulingPolicy=idle
IOSchedulingClass=idle

[Install]
WantedBy=multi-user.target
EOF

# A new panel starts on HTTPS with a certificate made here, so the password never travels
# in clear text. Let's Encrypt replaces it from the setup wizard or Settings.
fingerprint=""
# (Releases before 0.30 cannot make one.)
has_tls=""
case "$("$BIN" help)" in *tls-self-signed*) has_tls=1 ;; esac
# Only before the panel's first start (also after an interrupted first run): an update never changes it.
if [ ! -e /var/lib/litepanel/panel.db ] && [ -z "${LP_HTTP:-}" ] && [ -n "$has_tls" ]; then
  fingerprint="$("$BIN" tls-self-signed)" || { warn "no certificate could be made; the panel uses plain HTTP."; fingerprint=""; }
fi

systemctl daemon-reload
systemctl enable litepanel-agent.service >/dev/null 2>&1
# Restart, not just start: on an update the running agent still uses the old binary.
systemctl restart litepanel-agent.service
systemctl enable litepanel.service >/dev/null 2>&1
systemctl enable litepanel-quota.service >/dev/null 2>&1
systemctl start --no-block litepanel-quota.service
systemctl restart litepanel.service

# Keep the panel reachable through an existing firewall.
if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
  ufw allow "$PORT/tcp" >/dev/null
elif systemctl is-active --quiet firewalld 2>/dev/null; then
  # A second run finds the port open already: keep firewalld's notice quiet.
  { firewall-cmd --permanent --add-port="$PORT/tcp" && firewall-cmd --reload; } >/dev/null 2>&1 || warn "port $PORT could not be opened in firewalld."
fi

# The panel must answer before anything is announced.
host="$(sed -n 's/^LP_BIND=//p' /etc/litepanel/litepanel.env | tail -1)"
case "$host" in ""|0.0.0.0|"[::]") host=127.0.0.1 ;; esac
scheme=http
alive=""
for _ in $(seq 1 40); do
  if curl -fsSg --noproxy '*' -m 3 "http://$host:$PORT/api/health" 2>/dev/null | grep -q '"ok":true'; then scheme=http; alive=1; break; fi
  if curl -fksSg --noproxy '*' -m 3 "https://$host:$PORT/api/health" 2>/dev/null | grep -q '"ok":true'; then scheme=https; alive=1; break; fi
  sleep 0.5
done
if [ -z "$alive" ]; then
  journalctl -u litepanel -n 15 --no-pager >&2 2>/dev/null || true
  die "litePanel was installed but does not answer on port $PORT. The lines above say why."
fi

# First admin account.
admin_out=""
setup_out=""
if ! runuser -u litepanel -- "$BIN" accounts 2>/dev/null | awk 'NR>1 && $2=="admin"' | grep -q .; then
  if [ -n "${LP_NO_WIZARD:-}" ] || [ -n "${LP_ADMIN_USER:-}" ]; then
    admin_out="$(runuser -u litepanel -- "$BIN" create-admin "${LP_ADMIN_USER:-admin}")"
  else
    setup_out="$(runuser -u litepanel -- "$BIN" setup-link)"
  fi
fi

# The address to show at the end; a missing "ip" or "hostname -I" must not stop the install.
ip="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src") print $(i+1)}' | head -1 || true)"
[ -n "$ip" ] || ip="$(hostname -I 2>/dev/null | awk '{print $1}' || true)"

echo
say "litePanel $("$BIN" version | awk '{print $2}') is installed."
if [ -n "$setup_out" ]; then
  echo "$setup_out" | sed 's/^/    /'
  echo "    Lost the link? Run: litepanel setup-link"
else
  echo "    Open: $scheme://${ip:-your-server-ip}:${PORT}/"
fi
if [ -n "$admin_out" ]; then
  echo "$admin_out" | sed 's/^/    /'
  echo "    Save this password now. Reset it later with: litepanel reset-password admin"
fi
if [ -n "$fingerprint" ]; then
  echo
  echo "    Your browser warns once, because this certificate was made by your server."
  echo "    Choose \"Advanced\" then \"Continue\". $fingerprint"
fi
echo "    If the page does not open, allow TCP port $PORT in your provider's firewall."
echo
