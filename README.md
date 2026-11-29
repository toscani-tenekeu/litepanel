# litePanel

A fast, lightweight web control panel for Linux servers.

- **One small binary.** About 7 MB, static, with the web interface built in. It uses about 9 MB of RAM when idle.
- **Only what is needed.** The core manages accounts and the server. Web servers, PHP, databases, mail and DNS come as addons. The addon system is still to come.
- **Three levels.** Admin, reseller and user.

## Install

On a fresh server, as root:

```sh
curl -fsSL https://raw.githubusercontent.com/toscani-tenekeu/litepanel/main/install.sh | bash
```

Open `http://<server-ip>:8899/` and sign in with the admin password the installer prints.

Supported: Ubuntu 24.04 LTS or newer (recommended), Debian 12/13, AlmaLinux 9/10, Rocky Linux 9/10. x86_64 only for now.

## What the core does

- Sign-in with Argon2id passwords, 2FA (TOTP), sessions you can revoke, and API tokens.
- Admins create resellers and users. Resellers create users, within the limits of their own package.
- Packages set disk, bandwidth, domains, CPU and memory limits. Each user is a Linux account, and CPU and memory limits apply through cgroups v2.
- Suspend, unsuspend, delete, change package, and "log in as".
- Domains, subdomains and aliases.
- Live server stats, systemd services and logs, an nftables firewall, system updates.
- Panel settings: hostname, port, and HTTPS through Let's Encrypt.
- An activity log of every action.

## Commands

```
litepanel status                      panel and agent status
litepanel accounts                    list accounts
litepanel create-admin <name>         new admin, prints its password
litepanel reset-password <name>       new random password [--disable-2fa]
```

## How it works

Two processes run from the same binary:

- **`litepanel panel`** runs as the unprivileged `litepanel` user. It serves the web interface and the API (Rust, axum, SQLite).
- **`litepanel agent`** runs as root. It accepts only a fixed list of operations on `/run/litepanel/agent.sock`, checks every input, and never runs a shell.

| Path | What |
|---|---|
| `/var/lib/litepanel/panel.db` | database |
| `/etc/litepanel/litepanel.env` | port and bind address |
| `/etc/litepanel/firewall.nft` | firewall rules loaded at boot |

## Build

Needs Rust with the `x86_64-unknown-linux-musl` target, `musl-tools`, and Bun.

```sh
./scripts/build.sh    # dist/litepanel-x86_64-linux
```

## Uninstall

```sh
bash uninstall.sh            # keeps hosting accounts
bash uninstall.sh --purge    # also removes them
```

## Licence

[AGPL-3.0](LICENSE)
