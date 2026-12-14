<div align="center">

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-dark.svg"><img src="docs/brand/logo-light.svg" alt="litePanel" height="48"></picture>

**A fast, lightweight, open-source web control panel for Linux servers.**

Manage your server, your websites and your customers. Use it alone for personal projects, or as a hosting provider with admin, reseller and user levels.

[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-2563eb)](LICENSE)
[![Rust](https://img.shields.io/badge/backend-Rust-b7410e)](https://www.rust-lang.org)
[![SolidJS](https://img.shields.io/badge/frontend-SolidJS-2c4f7c)](https://www.solidjs.com)
[![SQLite](https://img.shields.io/badge/database-SQLite-0f80cc)](https://sqlite.org)

<img src="docs/screenshots/dashboard.png" alt="litePanel home page of a hosting account" width="900">

</div>

## Install

On a fresh server, as root:

```sh
curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | bash
```

It takes a few seconds and prints a one-time setup link (valid 24 hours; get a new one with `litepanel setup-link`). The setup wizard creates your admin account, names the server, and offers to adopt what already runs (web server, database, mail, DNS, firewall) or skip it. Set `LP_NO_WIZARD=1` to skip the wizard and get an `admin` account with a random password instead. You can also install the `.deb` or `.rpm` from the [latest release](https://github.com/toscani-tenekeu/litepanel/releases/latest) with `apt install ./litepanel_*.deb` or `dnf install ./litepanel-*.rpm`. Then:

1. **Open the setup link** the installer printed, and follow the wizard. Later, sign in at `https://<server-ip>:8899/` (from 0.30 a new panel starts on HTTPS with its own certificate, so your browser warns once until you get a Let's Encrypt one in the wizard or in Settings).
2. **Name the server.** Point a name like `panel.example.com` to the server, set it as the hostname in **Settings** and turn on HTTPS there.
3. **Add what you need** from **Addons → Catalog**: nginx, PHP and MariaDB for websites, DNS server, Mail and Webmail. Each addon installs what it needs by itself.
4. **Create a package and an account**, then add the account's domain. Its website, DNS zone and certificate are made for you.

Open these ports at your provider if it has a firewall: `8899` (panel), `80`, `443`, `53` TCP/UDP, and `25 465 587 993 995` for mail.

**Update** from **Updates** in the panel (with a rollback to the two previous versions), or run the install command again.
Options: `LP_PORT` (default `8899`, or the next free port), `LP_VERSION` (a release like `v0.13.0`), `LP_NO_WIZARD=1`, `LP_YES=1` (no question on a server that already runs services), `LP_HTTP=1` (plain HTTP, only behind your own proxy), `LP_FORCE=1` (install next to another control panel, at your own risk). An empty server is recommended.

> [!IMPORTANT]
> **Systems:** Ubuntu 24.04+ (recommended), Debian 12/13, AlmaLinux 9/10, Rocky Linux 9/10, CentOS Stream 9/10. x86_64.

## Features

| | |
|---|---|
| **Accounts** | Admin, resellers and users; packages with limits and the features each one includes; limits for disk, domains and VPS count with reseller ceilings; suspend; log in as; reseller branding with light and dark logos and favicons, name servers |
| **Websites** | Domains, subdomains and aliases; a page per domain; free SSL that renews itself; redirects, protected folders, error pages; PHP version per website; one-click apps (WordPress, Joomla, Nextcloud…); Node.js, Python and Ruby apps with their version; remove a domain with or without its site files and email; Git deploy; visitor statistics |
| **Email** | Mailboxes, forwarders, catch-all, autoresponders, spam filter, DKIM/SPF/DMARC, one-click sign-in to webmail |
| **Databases** | MariaDB with one-click sign-in to phpMyAdmin, PostgreSQL, MongoDB, Redis, SQLite |
| **Files** | File manager like a desktop explorer (right-click, keyboard, 3 layouts) with archive, media preview and code editor addons; FTP and SFTP, cron jobs, web terminal (dark by default, copy, safe paste, full screen) |
| **Backups** | Each account picks what to back up (files, databases, email, DNS) and when; restore everything or one folder, database or mailbox; restore a deleted account, a reseller with its accounts or the whole panel; copies to SFTP or S3 |
| **Server** | Live stats, services, safe firewall (changes undo themselves unless kept), graded updates, DNS server, Fail2ban, malware scan, alerts |
| **VPS** | Linux containers (Ubuntu, Debian, AlmaLinux) with root access and a console, Docker stacks |
| **Safety** | 2FA, API tokens, activity log; risky actions ask first; dangerous updates blocked |
| **Billing** | WHMCS module |
| **Interface** | A home page per role with an info panel and a tile for every tool; search anywhere with Ctrl+K; running tasks in the menu with Stop; calm status dots |
| **Languages** | English, French |

<table>
<tr>
<td width="50%"><img src="docs/screenshots/domain-dark.png" alt="A domain and everything on it"></td>
<td width="50%"><img src="docs/screenshots/webmail.png" alt="Webmail"></td>
</tr>
<tr>
<td><img src="docs/screenshots/files-dark.png" alt="File manager"></td>
<td><img src="docs/screenshots/firewall.png" alt="Firewall"></td>
</tr>
<tr>
<td><img src="docs/screenshots/terminal.png" alt="Terminal"></td>
<td><img src="docs/screenshots/nodejs.png" alt="Node.js apps"></td>
</tr>
<tr>
<td><img src="docs/screenshots/mongodb.png" alt="MongoDB databases"></td>
<td><img src="docs/screenshots/login.png" alt="Sign in"></td>
</tr>
</table>

## Addons

Install, update and remove addons from **Addons** in the panel. They come from a signed catalog ([litepanel-addons](https://github.com/toscani-tenekeu/litepanel-addons)), so the server only runs what you use. To write your own, see [the addon guide](https://github.com/toscani-tenekeu/litepanel-addons#writing-an-addon).

### Account PATH for the Terminal

The web Terminal of a hosting account starts with `PATH=/usr/local/bin:/usr/bin:/bin`. If `/etc/litepanel/path/<username>` exists, its single line (colon-separated absolute folders) is put in front. The agent only trusts it when the folder and the file are owned by root and not writable by group or others. Addons that give accounts tools (PHP, Node.js, Python, Ruby...) write the account's PATH there; the Account tools addon does it for all of them.

## How it works

```
 browser ──HTTPS──▶ litepanel panel  (user: litepanel)
                     │  Rust · axum · SQLite · SolidJS interface built in
                     │
                     │  JSON over /run/litepanel/agent.sock
                     ▼
                    litepanel agent  (root)
                       fixed list of operations, every input checked,
                       no shell commands built from input
```

Both processes come from the same binary.

- **Panel:** runs as the unprivileged `litepanel` user under a hardened systemd unit (read-only system, no new privileges).
- **Agent:** the only part that runs as root. It accepts connections only from root and the panel user. It also runs addon scripts, which come only from signed sources (the official registry, or a source the admin added with its own key), or from a local folder when root installs one.

| Path | Contents |
|---|---|
| `/usr/local/bin/litepanel` | the binary |
| `/var/lib/litepanel/panel.db` | database (SQLite, WAL) |
| `/etc/litepanel/litepanel.env` | port and bind address |
| `/etc/litepanel/firewall.nft` | firewall rules loaded at boot |
| `/var/lib/litepanel-addons` | installed addons and their settings (root only) |

### Command line

```
litepanel status                      panel and agent status
litepanel accounts                    list accounts
litepanel setup-link                  new one-time setup link (before the first admin exists)
litepanel accounts --features         "name status off-list" per account (for addon scripts)
litepanel create-admin <name>         new admin, prints its password
litepanel reset-password <name>       new random password [--disable-2fa]
litepanel addon list                  installed addons
litepanel addon install-dir <path>    install an addon from a folder (development)
litepanel domains                     list domains (used by addons to sync)
litepanel quotas                      disk limits of hosting accounts
litepanel cert issue|renew ...        Let's Encrypt certificates (used by the SSL addon)
```

### Behind a reverse proxy

Set `LP_BIND=127.0.0.1` in `/etc/litepanel/litepanel.env`, restart with `systemctl restart litepanel`, and proxy to `127.0.0.1:8899` (over HTTPS if the panel serves it; install with `LP_HTTP=1` or turn HTTPS off in Settings to proxy over HTTP). Keep buffering off so live stats stream. The panel trusts `X-Forwarded-For` only from a proxy on the same machine that runs as a system user (root, www-data, nginx, caddy...), never from a hosting account.

## Roadmap

- [ ] PHP version per website on AlmaLinux and Rocky Linux
- [ ] More billing systems (Blesta, HostBill)

## Build from source

You need Rust with the `x86_64-unknown-linux-musl` target, `musl-tools`, and [Bun](https://bun.sh).

```sh
git clone https://github.com/toscani-tenekeu/litepanel && cd litepanel
./scripts/build.sh            # → dist/litepanel-x86_64-linux
```

The build fails if the binary goes over 15 MB or the first page load goes over 80 KB.

## Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/uninstall.sh | bash                 # keeps accounts and their files
curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/uninstall.sh | bash -s -- --purge    # removes them too
```

On the server itself, `sudo litepanel uninstall` (or `--purge`) does the same.

## Contributing

Issues and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. To report a security problem, follow [SECURITY.md](SECURITY.md) instead of opening a public issue.

## License

litePanel is free software under the [GNU AGPL-3.0](LICENSE).
