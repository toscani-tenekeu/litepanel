# Security policy

litePanel controls servers as root, so security reports get priority.

## Reporting a vulnerability

**Do not open a public issue.** Report it privately through GitHub instead:
[Report a vulnerability](https://github.com/toscani-tenekeu/litepanel/security/advisories/new).

Please include:
- what an attacker can do, and at which level they start (no account, user, reseller or admin)
- the steps to reproduce it
- the litePanel version (`litepanel version`) and the system

You'll get a reply within 72 hours. Fixes for confirmed problems are released as soon as possible, and you're credited unless you ask otherwise.

## Supported versions

Only the latest release gets security fixes.

## Scope

In scope:
- the panel
- the root agent and its socket
- the addon registry checks (signature, checksum, archive contents)
- the installer
- the web interface

Out of scope:
- problems that need admin access in the panel, since admins have root by design
- third-party software that addons install
