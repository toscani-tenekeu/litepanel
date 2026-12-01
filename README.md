<div align="center">

<img src="docs/logo.svg" width="72" height="72" alt="litePanel logo">

# litePanel

**A fast, lightweight web control panel for Linux servers.**

One 7 MB binary. About 9 MB of RAM. Admin, reseller and user levels. Everything else is an addon.

[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-2563eb)](LICENSE)
[![Rust](https://img.shields.io/badge/backend-Rust-b7410e)](https://www.rust-lang.org)
[![Vue 3](https://img.shields.io/badge/frontend-Vue%203-41b883)](https://vuejs.org)
[![SQLite](https://img.shields.io/badge/database-SQLite-0f80cc)](https://sqlite.org)
[![Platform](https://img.shields.io/badge/platform-Linux%20x86__64-555)](#supported-systems)

[Install](#install) · [Features](#features) · [Addons](#addons) · [Screenshots](#screenshots) · [How it works](#how-it-works) · [Roadmap](#roadmap) · [Contributing](CONTRIBUTING.md)

<img src="docs/screenshots/dashboard.png" alt="litePanel dashboard" width="900">

</div>

## Why litePanel

Most control panels install a full stack before you host anything, and use hundreds of megabytes of RAM doing nothing. litePanel installs only what is strictly needed to manage the server and its accounts. Web servers, PHP, databases, mail and DNS come as addons, so the server runs only what you use.

| | litePanel |
|---|---|
| Download | one static binary, **~7 MB**, web interface included |
| Memory when idle | **~9 MB** (panel + agent) |
| First page load | **~41 KB** gzipped |
| Install time | **seconds** |
| Runtime dependencies | systemd, plus nftables, curl and tar |

Measured on Ubuntu 24.04. Every change is held to these numbers.

## Install

**1. Install.** On a fresh server, as root:

```sh
curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | bash
```

It takes a few seconds and prints the panel address and the `admin` password. Save the password.

**2. Sign in** at `http://<server-ip>:8899/`.

**3. Name the server and turn on HTTPS.** Point a name at the server's IP (an A record, like `panel.example.com`), then in **Settings** set it as the hostname and turn on HTTPS. The panel moves to `https://panel.example.com:8899/`. Mail and DNS use this name too, so use a full name, not a short one.

**4. Add what you need** from **Addons → Catalog**:

| To host | Install |
|---|---|
| Websites | nginx, PHP, MariaDB, SSL certificates (an addon brings what it needs with it) |
| Your own DNS | DNS server |
| Email | Mail, Webmail |

**5. Create a package and an account** under **Packages** and **Accounts**, then add the account's domain under **Domains**. Its website and DNS zone are made for you, and its certificate as soon as the domain points to the server (or later with **Get missing certificates** in the SSL addon).

If your provider has a firewall, open these ports: `8899` (panel), `80` and `443` (websites), `53` TCP and UDP (DNS), `25`, `465`, `587`, `993` and `995` (mail).

Disk limits use filesystem quotas, which the installer turns on for `/home`. On XFS they start after one reboot.

| Install option | Default | |
|---|---|---|
| `LP_PORT` | `8899` | panel port |
| `LP_VERSION` | latest | a given release, e.g. `v0.10.0` |
| `LP_BINARY` | | a local binary instead of the download |

For example: `curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | LP_PORT=2087 bash`. Run the same command again to update.

### Supported systems

| System | Versions |
|---|---|
| **Ubuntu** (recommended) | 24.04 LTS and newer |
| Debian | 12, 13 |
| AlmaLinux | 9, 10 |
| Rocky Linux | 9, 10 |

x86_64 only for now.

## Features

**Accounts**
- Three levels: **admin**, **reseller** and **user**. A reseller creates users within the limits of its own package.
- **Packages:** disk, bandwidth, domains, subdomains, aliases, inodes, CPU and memory.
- Each user is a Linux account. CPU and memory limits are enforced with cgroups v2.
- Suspend, unsuspend, delete, change package, and **log in as** any account you manage.
- Domains, subdomains and aliases. An account cannot claim a name under someone else's domain.
- **File manager:** browse, upload (drag and drop), download, edit, rename, delete, copy, cut and paste, compress (.zip, .tar.gz), extract, change permissions, and search a folder and everything under it. One click opens each website's folder (`public_html`). Every file operation runs as the account's own Linux user, so the kernel enforces access.

**Server**
- **Live dashboard:** CPU, memory, disk, network and load, streamed to the browser.
- **systemd services:** start, stop, restart, enable, and read their logs.
- **nftables firewall:** shows every service listening on the server and whether it is reachable, suggests the ports to open, and warns before risky changes (you always decide). New rules are tried for a minute and undo themselves unless you keep them, so a mistake can't lock you out. SSH and the panel port always stay open; you can't block your own address.
- **Safe updates:** risky updates (kernel, SSH, core system, databases, web server, PHP, containers) are held back until you confirm them.
- **Panel settings:** hostname, panel port, and free HTTPS through Let's Encrypt with automatic renewal.
- **Activity log:** a record of every action, including who used "log in as".

**Addons**
- Install from a **signed catalog** in the panel. See [Addons](#addons).

**Security**
- Argon2id passwords, TOTP two-factor sign-in, sessions you can revoke, and read-only or read-write API tokens.
- Sign-in rate limiting, SameSite cookies plus a required header against CSRF, and strict security headers.
- The web panel never runs as root. See [How it works](#how-it-works).

**Languages**
- English and French. The panel follows the browser's language, and each person can switch on the sign-in page or under Security. A language is downloaded only by those who use it.
- Addons ship their own translations; all official addons are in French too.

**Billing**
- [WHMCS module](integrations/whmcs): create, suspend, terminate, change package and password, and one-click "Log in to litePanel" with single-use links.

## Addons

Anything beyond the core is an addon: web servers, PHP, databases, mail, security tools. Admins install them from **Addons → Catalog**. The official registry is [litepanel-addons](https://github.com/toscani-tenekeu/litepanel-addons).

- **Signed:** the registry index is signed with Ed25519, and each archive is checked against its SHA-256 before it's unpacked.
- **Free when idle:** addons are scripts that react to events, with no background process. An addon you don't use costs nothing.
- **Events:** addons react to accounts and domains being created, suspended, changed and deleted, and to the server getting a new name or certificate. A web server addon sets up a site when a domain is added, for example.
- **Settings and actions:** the panel draws each addon's settings form and action buttons from its manifest.
- **Pages for accounts:** an addon can give hosting accounts their own page (like *Databases* or *DNS records*): a list, a create form and row buttons, all declared in its manifest.

Available now:

| Addon | What it does |
|---|---|
| **nginx** | A website for every domain and subdomain, with aliases. Suspended accounts show a "suspended" page. |
| **PHP** | PHP-FPM with one pool per account, running as that account's user, locked to its home. No PHP processes run until a page is requested. |
| **SSL certificates** | Free Let's Encrypt certificates, issued when a domain is added and renewed automatically, with optional HTTPS redirect. |
| **MariaDB** | Accounts create their own databases, each with its own user and password. Database users are locked while the account is suspended. |
| **phpMyAdmin** | MariaDB in the browser at `https://<hostname>/phpmyadmin/`, for accounts' database users (never root). |
| **PostgreSQL** | The same for PostgreSQL: databases and users per account, locked while the account is suspended. |
| **Node.js and Python apps** | Accounts run their own Node.js or Python app on a domain, as their own user, with nginx and HTTPS in front. |
| **DNS server** | PowerDNS: a zone for every domain, made automatically. Accounts edit their own records. |
| **Mail** | Postfix, Dovecot and DKIM: mailboxes with quotas in each account's home, forwarders, IMAP/POP3/SMTP over TLS, and one-click mail DNS records. |
| **Webmail** | SnappyMail in the browser for every mailbox, at the address you choose, with its own certificate. |
| **Alerts** | Disk, memory, load, services and certificates checked every 5 minutes; alerts by email, Telegram or webhook. |
| **Malware scan** | Weekly ClamAV scan of every account; accounts see and delete what was found. |
| **One-click apps** | WordPress, Joomla, Nextcloud, phpBB or Grav on any domain in one step, with its own database. |
| **Backups** | Daily backups of each account's files and databases, with optional SFTP copy to another server. Accounts back up and restore on their own. |
| **SFTP access** | Accounts upload with any SFTP client, using a password or SSH key. No shell and no tunnels. |
| **Cron jobs** | Accounts run commands on a schedule, as their own user, with a minimum interval. |
| **Fail2ban** | Bans IPs that keep failing to sign in over SSH or to litePanel. |
| **VPS** | Accounts run their own Linux servers (Ubuntu, Debian or AlmaLinux) as Incus containers, with root over SSH and their own CPU and memory limits. |
| **Docker** | Docker Engine and Compose, with a page to run Compose stacks. For the admin only. |

To write your own, see the [addon guide](https://github.com/toscani-tenekeu/litepanel-addons#writing-an-addon). Test it on a server with `litepanel addon install-dir ./my-addon`.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/files.png" alt="Files"><p align="center">File manager</p></td>
    <td width="50%"><img src="docs/screenshots/databases.png" alt="Databases"><p align="center">Databases, from the MariaDB addon</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/dashboard-dark.png" alt="Dark mode"><p align="center">Dark mode follows your system</p></td>
    <td><img src="docs/screenshots/packages.png" alt="Packages"><p align="center">Packages and limits</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/addon.png" alt="Addon"><p align="center">Addons: settings and actions</p></td>
    <td><img src="docs/screenshots/accounts.png" alt="Accounts"><p align="center">Accounts at every level</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/firewall.png" alt="Firewall"><p align="center">Firewall: what runs, what is open</p></td>
    <td><img src="docs/screenshots/domains.png" alt="Domains"><p align="center">Domains, subdomains and aliases</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/dns.png" alt="DNS records"><p align="center">DNS records, from the DNS addon</p></td>
    <td><img src="docs/screenshots/apps.png" alt="Apps"><p align="center">One-click apps</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/mail.png" alt="Email accounts"><p align="center">Email accounts</p></td>
    <td><img src="docs/screenshots/maildns.png" alt="Mail DNS"><p align="center">Mail DNS, added in one click</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/webmail.png" alt="Webmail"><p align="center">Webmail (SnappyMail)</p></td>
    <td></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/backups.png" alt="Backups"><p align="center">Backups and restore</p></td>
    <td><img src="docs/screenshots/cron.png" alt="Cron jobs"><p align="center">Cron jobs</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/updates.png" alt="Updates"><p align="center">Updates: risky ones wait for you</p></td>
    <td><img src="docs/screenshots/sftp.png" alt="SFTP"><p align="center">SFTP access</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/nodeapps.png" alt="Node.js and Python apps"><p align="center">Node.js and Python apps</p></td>
    <td><img src="docs/screenshots/postgresql.png" alt="PostgreSQL"><p align="center">PostgreSQL databases</p></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/mobile.png" alt="Mobile" style="max-height: 420px"><p align="center">Works on phones too</p></td>
    <td></td>
  </tr>
</table>


## How it works

```
 browser ──HTTPS──▶ litepanel panel  (user: litepanel)
                     │  Rust · axum · SQLite · Vue interface built in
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
litepanel create-admin <name>         new admin, prints its password
litepanel reset-password <name>       new random password [--disable-2fa]
litepanel addon list                  installed addons
litepanel addon install-dir <path>    install an addon from a folder (development)
litepanel domains                     list domains (used by addons to sync)
litepanel quotas                      disk limits of hosting accounts
litepanel cert issue|renew ...        Let's Encrypt certificates (used by the SSL addon)
```

### Behind a reverse proxy

Set `LP_BIND=127.0.0.1` in `/etc/litepanel/litepanel.env`, restart with `systemctl restart litepanel`, and proxy to `127.0.0.1:8899`. Keep buffering off so live stats stream. The panel trusts `X-Forwarded-For` only from localhost.

## Roadmap

- [x] **Phase 0:** core, accounts, packages, domains, server tools, installer
- [x] **Phase 1:** addon system (manifest, signed registry, events, settings, actions), first addon: Fail2ban
- [x] **Phase 2:** web hosting: nginx, PHP-FPM, site SSL, MariaDB, DNS (PowerDNS), file manager
- [x] **Phase 3:** mail, backups, SFTP, cron jobs, one-click WordPress
- [x] **Phase 4:** webmail, alerts, malware scan, VPS (Incus), Docker, WHMCS billing module
- [x] **Languages:** English and French
- [x] **Addon translations**
- [x] **Third-party addon sources**
- [ ] **Next:** more billing systems (Blesta, HostBill)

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

## Contributing

Issues and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. To report a security problem, follow [SECURITY.md](SECURITY.md) instead of opening a public issue.

## License

litePanel is free software under the [GNU AGPL-3.0](LICENSE).
