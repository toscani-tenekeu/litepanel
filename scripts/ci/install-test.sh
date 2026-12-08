#!/usr/bin/env bash
# Fresh-install test, run as root on a clean system (CI runs it in containers).
#   install-test.sh <litepanel binary> <install.sh> <uninstall.sh>
# Checks the budgets from the README (install time, idle memory, API latency),
# then a full account lifecycle, then the uninstaller. Exits non-zero on failure.
set -euo pipefail
BIN_SRC=$1 INSTALL=$2 UNINSTALL=$3

# Budgets. Install time on a CI runner is slower than on a VPS, so it has headroom.
MAX_INSTALL_S=${MAX_INSTALL_S:-60}
MAX_RSS_KB=$((25 * 1024))
MAX_P95_MS=10

fail() {
  echo "FAIL: $*" >&2
  echo "--- last panel and agent log lines:" >&2
  journalctl -u litepanel -u litepanel-agent -n 40 --no-pager -o short >&2 2>/dev/null || true
  exit 1
}
ok() { echo "ok   $*"; }
B=https://127.0.0.1:8899
# A new install serves HTTPS with its own certificate.
curl() { command curl -k "$@"; }
JAR=$(mktemp)
# Calls the API; on an HTTP error prints the status and body, then fails.
api() {
  local out code
  out=$(curl -sS -w '\n%{http_code}' -b "$JAR" -c "$JAR" -H 'Content-Type: application/json' -H 'X-LP: 1' "$@") || return 1
  code=${out##*$'\n'}
  out=${out%$'\n'*}
  if [ "$code" -ge 400 ]; then echo "HTTP $code from $*: $out" >&2; return 1; fi
  printf '%s' "$out"
}

. /etc/os-release
echo "== $PRETTY_NAME"

# 1. Install, timed.
start=$(date +%s.%N)
# The test signs in as admin, so skip the setup wizard and create the admin directly.
LP_NO_WIZARD=1 LP_BINARY=$BIN_SRC bash "$INSTALL" > /tmp/install.log 2>&1 || { cat /tmp/install.log; fail "install.sh failed"; }
secs=$(awk -v a="$start" -v b="$(date +%s.%N)" 'BEGIN {printf "%.1f", b - a}')
printf 'ok   install took %.1f s (budget %s s)\n' "$secs" "$MAX_INSTALL_S"
awk -v a="$secs" -v b="$MAX_INSTALL_S" 'BEGIN {exit !(a > b)}' && fail "install took ${secs}s"

for s in litepanel litepanel-agent; do
  systemctl is-active --quiet "$s" || { journalctl -u "$s" -n 30 --no-pager; fail "$s is not running"; }
done
ok "services running"
for i in $(seq 1 30); do curl -fsS "$B/api/health" >/dev/null 2>&1 && break; sleep 0.5; done
curl -fsS "$B/api/health" | grep -q '"ok":true' || fail "health check"

# 2. Idle memory of the panel and the agent together.
sleep 5
rss=$(ps -o rss= -C litepanel | awk '{s+=$1} END {print s}')
ok "idle memory $((rss / 1024)) MB (budget 25 MB)"
[ "$rss" -le "$MAX_RSS_KB" ] || fail "idle memory ${rss} KB"

# 3. Sign in and measure API latency (keep-alive, 200 requests).
pw=$(litepanel reset-password admin | awk '{print $NF}')
api -X POST "$B/api/auth/login" -d "{\"username\":\"admin\",\"password\":\"$pw\"}" >/dev/null || fail "admin sign-in"
urls=$(for i in $(seq 1 200); do printf -- '-o /dev/null %s/api/me ' "$B"; done)
# shellcheck disable=SC2086
p95=$(curl -s -b "$JAR" -w '%{time_total}\n' $urls | sort -n | awk '{a[NR]=$1} END {printf "%.2f", a[int(NR*0.95)]*1000}')
ok "API p95 ${p95} ms (budget ${MAX_P95_MS} ms)"
awk -v a="$p95" -v b="$MAX_P95_MS" 'BEGIN {exit !(a > b)}' && fail "API p95 ${p95} ms"

# 4. Account lifecycle.
pkg=$(api -X POST "$B/api/packages" -d '{"name":"CI","disk_mb":500,"bandwidth_mb":0,"domains":2}') || fail "create package"
pkg=$(printf '%s' "$pkg" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
[ -n "$pkg" ] || fail "create package"
acc=$(api -X POST "$B/api/accounts" -d "{\"username\":\"citest\",\"password\":\"Ci-test-pass-1\",\"role\":\"user\",\"package_id\":$pkg}") || fail "create account"
acc=$(printf '%s' "$acc" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
[ -n "$acc" ] || fail "create account"
id citest >/dev/null 2>&1 || fail "Linux user citest was not created"
api -X POST "$B/api/domains" -d "{\"name\":\"ci.example\",\"kind\":\"domain\",\"user_id\":$acc}" >/dev/null || fail "add domain"
api -X POST "$B/api/accounts/$acc/suspend" -d '{}' >/dev/null || fail "suspend"
code=$(curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -X POST "$B/api/auth/login" -d '{"username":"citest","password":"Ci-test-pass-1"}')
[ "$code" = 403 ] || fail "a suspended account could sign in ($code)"
api -X POST "$B/api/accounts/$acc/unsuspend" -d '{}' >/dev/null || fail "unsuspend"
api -X DELETE "$B/api/accounts/$acc" >/dev/null || fail "delete account"
for i in $(seq 1 20); do id citest >/dev/null 2>&1 || break; sleep 0.5; done
id citest >/dev/null 2>&1 && fail "Linux user citest was not removed"
ok "account lifecycle (create, domain, suspend, unsuspend, delete)"

# 5. Uninstall.
bash "$UNINSTALL" > /tmp/uninstall.log 2>&1 || { cat /tmp/uninstall.log; fail "uninstall.sh failed"; }
systemctl is-active --quiet litepanel && fail "litepanel still running after uninstall"
[ ! -e /usr/local/bin/litepanel ] || fail "binary still there after uninstall"
ok "uninstalled"
echo "== passed on $PRETTY_NAME"
