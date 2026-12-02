# litePanel UX review

Date: 2026-12-02. Version reviewed: core 0.22.1 on host77 with all 42 addons installed from the official catalog.

How it was done: read `web/src/views`, `web/src/components`, `web/src/nav.ts`, `src/panel`, the addon manifests, README and DESIGN.md, then walked the live panel with Playwright as the hosting account `alice`, as `admin`, and as the reseller `resel` (through "Log in as"). Nothing on host77 was changed.

The panel is already solid. The file manager, firewall trial mode, graded updates, restore options and the domain page are better than what most comparable panels ship. What is missing is mostly glue: a few broken or dead-end links, the tools on a domain page that lose the domain context, numbers that managers cannot see, and some everyday hosting features (logs, PHP settings, mail client setup, per-package counts) that cPanel, DirectAdmin and Plesk users look for on day one.

Each item lists: **where** (role, page) · **change** · **why** · **owner** (core or addon) · **effort** (S/M/L). Items marked **Issue** have a GitHub issue.

## Owner's rules checked

- nginx stays the primary web server: every web item below targets nginx (logs, PHP settings, HTTPS). Nothing proposes Apache-only features such as an `.htaccess` editor.
- Flat UI, no shadows, glow or scale, no emoji, status as dots: all proposed UI uses existing cards, `badge` dots and notes.
- USD only: no item adds prices. Billing items are out of scope.
- No extra emails: the notification items (A3, B1, C4) are in-panel only. The Alerts addon keeps its opt-in channels.
- Core minimal: core items are routing, layout, shared table features and data the core already holds. Hosting features go to addons.
- Possible conflict: C5 (recycle bin) keeps deleted files for a while, which is a kind of backup copy. The "no backups anywhere" rule is about the owner's own deploys, but check it before building C5.

---

## A. Quick wins (S)

### A1. Tasks page is unreachable for hosting accounts and resellers. **Issue [litepanel#114](https://github.com/toscani-tenekeu/litepanel/issues/114)**
- **Where:** user and reseller, sidebar "Tasks", home tile "Tasks", search action "Running tasks", "All tasks" link in the running-tasks panel.
- **Problem:** `web/src/main.ts` gives `/tasks` the route meta `roles: ['admin']`, while `nav.ts` shows the link to every role, and since 0.19.0 the API serves tasks to everyone. Clicking it sends users and resellers back to the dashboard. Confirmed live for `alice` and `resel`.
- **Change:** drop the `roles` meta on `/tasks`, or set it to all roles.
- **Why:** users start backups, app installs and certificates and cannot see why one failed.
- **Owner:** core · **Effort:** S

### A2. Tools on a domain page lose the domain. **Issue [litepanel#115](https://github.com/toscani-tenekeu/litepanel/issues/115)**
- **Where:** user, `/domains/:name`, the tool tiles and the "Edit records", "New email account", "Install an app" and "Deploy from Git" buttons.
- **Problem:** they open the account-wide addon page (`/p/dns/dns`, `/p/mail/mailboxes`…). DNS records show every zone mixed together, and the create form starts on the first domain in the list, not the one you came from. Addon tables have no search, sort or filter, which hurts most on DNS (dozens of records, 400-character DKIM values).
- **Change:** link with `?domain=<name>`. In `AddonPage.vue`, when `domain` is set, show only rows whose `domain` field (or any column that ends in `.<name>` or `@<name>`) matches, show a "Showing <name> · Show all" chip, and prefill every `type = "domain"` field. Add a search box and click-to-sort on columns for every addon table.
- **Why:** the domain page is the main way in, as in DirectAdmin. Without the context, people add mail and records to the wrong domain.
- **Owner:** core · **Effort:** S–M

### A3. Admin and reseller hit a dead end on a domain page. **Issue [litepanel#116](https://github.com/toscani-tenekeu/litepanel/issues/116)**
- **Where:** admin and reseller, `/domains/:name` ("This domain belongs to alice. Use 'Log in as' on the account…"), and `AccountDetail` where domain rows are not links.
- **Change:** on the note, add buttons "Open account alice" and "Log in as alice and open this domain" (log in as, then `router.push('/domains/<name>')`). Make domain rows in `AccountDetail` link to the domain page, and add "Add domain" there with the account preselected.
- **Why:** support work starts from a domain name ("my site is down"). Today it takes four clicks and a search.
- **Owner:** core · **Effort:** S

### A4. Sidebar and home put Backups and SSH under "More", and Backups shows twice. **Issue [litepanel#117](https://github.com/toscani-tenekeu/litepanel/issues/117)**
- **Where:** user home and sidebar. The `backups` addon has category `Backups` and `ssh` has `Server`, and neither is in the `known` list in `nav.ts`, so "Backups", "Backup schedule", "SSH" and "SSH keys" land in "More". The old `backup` addon (category Files) adds a second "Backups" tile under "Files and backups", and its page takes more than 2 s to load.
- **Change:** in `nav.ts`, map `Backups` to "Files and backups" and `Server` (account pages) to a new "Access" group, or to "Files and backups" next to SFTP and FTP. In the registry, mark `backup` as replaced by `backups`: hide it from the catalog and show "Replaced by Backups" on servers that still have it.
- **Why:** backups and SSH are among the first things people look for. "More" hides them.
- **Owner:** core (nav) + addons (`backup` deprecation) · **Effort:** S

### A5. The bandwidth limit is sold but never measured or enforced. **Issue [litepanel#119](https://github.com/toscani-tenekeu/litepanel/issues/119)**
- **Where:** admin and reseller, Packages ("Bandwidth per month (MB)"), reseller home ("Bandwidth given out"), AccountDetail.
- **Problem:** `bandwidth_mb` is stored and checked against reseller ceilings, but nothing in the core or the addons counts traffic or acts on it. Admins believe they cap traffic.
- **Change:** short term, hide the field (or add "Not enforced yet" under it) until it is measured. Long term see C3.
- **Why:** a limit that does nothing is worse than no limit.
- **Owner:** core · **Effort:** S

### A6. The confirm dialog is always a red danger button.
- **Where:** every role. `confirmAction` always renders `btn danger solid`, including for "Log in as", "Get a certificate", "Pull now", "Change password" and "Turn on auto update".
- **Change:** add a `tone` argument (`danger` by default for delete, stop, suspend, remove; `primary` otherwise).
- **Why:** when every button is red, people stop reading the red ones.
- **Owner:** core · **Effort:** S

### A7. Package cards list every addon as a feature, including admin-only ones.
- **Where:** admin and reseller, Packages. Each card shows about 35 chips, including "Firewall", "Services", "System updates", "Code editor", the three archive formats and "Backups" twice.
- **Change:** leave addons with no account-scope pages out of `/api/packages/features`. On cards, show the limits and "28 features · 3 off" with the list on hover or expand. Group the picker by category. Add "Duplicate" on a package.
- **Why:** the card is unreadable, and admin tools look like something you can sell.
- **Owner:** core · **Effort:** S

### A8. "Account created" does not help hand over the account.
- **Where:** admin and reseller, Accounts → New account → "Account created".
- **Change:** add a "Copy" button that copies the panel URL, username and password as one block. Add "Add its first domain" (opens the Add domain form with the account chosen) and "Log in as". Optionally add a "Main domain" field in the create form, as cPanel and DirectAdmin do.
- **Why:** these are the next three things every host does after creating an account.
- **Owner:** core · **Effort:** S

### A9. The domain page's DNS card is unreadable.
- **Where:** user, `/domains/:name`, DNS card (screenshot: names wrap one or two characters per line because of the DKIM value).
- **Change:** show names relative to the domain (`@`, `www`, `default._domainkey`), cut values to one line with an ellipsis and a copy button, and fix the name column width.
- **Owner:** core · **Effort:** S

### A10. The domain count disagrees between the rail and the tile.
- **Where:** user home. The rail says "Domains 1 / 50", while the tile says "10 domains" (it counts subdomains).
- **Change:** the tile says "1 domain · 9 subdomains", or the rail adds a total.
- **Owner:** core · **Effort:** S

### A11. Some text cannot be translated.
- **Where:** French UI. `confirmAction` texts built with template literals (`Open ${a.username}'s panel?`, `Ask Let's Encrypt for a certificate for ${name}…`, `Update ${name} from its Git repository?`, `Stop "${t.title}"?`) never match a key, and "Becomes …" in Add domain has no `$t`.
- **Change:** use `t('… {0} …', [x])` keys everywhere.
- **Owner:** core · **Effort:** S

### A12. Apps list shows http:// for sites that have a certificate.
- **Where:** user, Apps. phpBB, Grav and WordPress show `http://` addresses while all ten domains have active certificates. The WordPress site URL stays http when the app is installed before the certificate.
- **Change:** the apps addon listens to `server.certificate_changed` (or a certificate-issued event for a domain) and switches the app's base URL to https (`wp option update home/siteurl`, Joomla `$live_site`, and so on). The list shows https when a certificate is active.
- **Why:** mixed-content warnings and "not secure" after "secure" is shown.
- **Owner:** addon `apps` (+ `ssl` event if missing) · **Effort:** S–M

### A13. Add "Update all" for addons and show addon updates where admins look.
- **Where:** admin, Addons (updates are one by one in the Catalog tab), home (no count), Updates (system and panel only).
- **Change:** add an "Update all (N)" button. Show a count on the Addons tile and in the home rail next to the panel update.
- **Owner:** core · **Effort:** S

### A14. The Services page lists 85 systemd units by default.
- **Where:** admin, Services. Cloud-init stages, apparmor and console-setup sit next to nginx, each with Restart, Stop and Disable. The "Running" tab shows units that ran and finished.
- **Change:** default to the services installed addons declare (nginx, php-fpm, mariadb, postfix, dovecot, pdns, redis…), with a "System" tab for the rest. Ask a second time, or refuse, before stopping `ssh`/`sshd`.
- **Owner:** addon `services` (manifest-declared units already exist for some addons) · **Effort:** S–M

### A15. Change password asks to confirm before it checks that the two passwords match.
- **Where:** all roles, Security → Password.
- **Change:** check that the passwords match first, then confirm.
- **Owner:** core · **Effort:** S

---

## B. Medium (M)

### B1. Add a "Needs attention" panel on the admin home. **Issue [litepanel#120](https://github.com/toscani-tenekeu/litepanel/issues/120)**
- **Where:** admin, Dashboard. Today it shows live stats only. On host77 at the time of the walk there were 2 failed services, a failed `domain.removed` hook task, 14 pending system updates and addon updates, and none of it was visible on the home page.
- **Change:** a rail section listing, as dot + text + link: failed services, failed tasks in the last 24 h, system updates (security first), panel or addon updates, certificates that failed or expire within 14 days, disk over the Alerts threshold, and accounts over 90 % of their disk. Hide the section when nothing needs attention ("All good"). For resellers, a version scoped to their accounts.
- **Why:** HestiaCP, Plesk and cPanel all open on this. It turns the home page into a daily check.
- **Owner:** core (it reads data the core already has, and addons can add rows through a small status hook later) · **Effort:** M

### B2. Add a domain connection check: "Is this domain pointing here?" **Issue [litepanel#121](https://github.com/toscani-tenekeu/litepanel/issues/121)**
- **Where:** user, `/domains/:name` and the Domains list. A new domain shows "Not secure yet" with no reason.
- **Change:** on the domain page, show a "Connection" card. It checks the domain's A/AAAA records (www too) and NS records from a public resolver, compares them with the server IP and the account's name servers, and shows dots: "Points here", "Name servers are ours / are elsewhere", "HTTPS: waiting for DNS / issued / failed (reason)". Show exactly what to set at the registrar (two NS records, or one A record) with copy buttons, and add "Check again". After "Add domain", show this card at once.
- **Why:** "added a domain, it doesn't work" is the most common hosting support ticket. Plesk and CyberPanel show something like this.
- **Owner:** core (DNS lookup in the panel, with no new dependency: a small UDP query, or `getent` through the agent) + `ssl` (reason for the last failure) · **Effort:** M

### B3. Show real usage per account to admins and resellers. **Issue [litepanel#122](https://github.com/toscani-tenekeu/litepanel/issues/122)**
- **Where:** admin and reseller, Accounts (no usage column), AccountDetail (package limits only), reseller home ("Disk given out", not used).
- **Change:** add Disk used / limit (meter), Files, Domains, and a dot when an account is over 90 %, as sortable columns. Fill them in one bulk agent call (the quota data `litepanel quotas` already reads). AccountDetail shows used against limit for each line. Reseller home shows "Disk used" next to "Disk given out".
- **Why:** resellers sell space. Without usage they cannot see who to upsell or who is about to break.
- **Owner:** core · **Effort:** M

### B4. Per-package limits for mailboxes, databases, FTP accounts and cron jobs. **Issue [litepanel-addons#61](https://github.com/toscani-tenekeu/litepanel-addons/issues/61)**
- **Where:** admin and reseller, Packages. Today "Mailboxes per account", "Databases per account", "FTP accounts per account", "Jobs per account" and "Containers per account" are global addon settings. Only `vps` declares `[[limits]]`.
- **Change:** declare `[[limits]]` in `mail` (mailboxes, forwarders), `mariadb`, `postgresql` and `mongodb` (databases), `ftp` (FTP accounts) and `cron` (jobs). Scripts read the account's package limit (core already passes `limits`), with the global setting as the fallback default. The user home shows these as meters.
- **Why:** every comparable panel sells packages on these numbers. Hosts cannot make a "Starter: 5 mailboxes, 2 databases" plan today.
- **Owner:** addons `mail`, `mariadb`, `postgresql`, `mongodb`, `ftp`, `cron` · **Effort:** M

### B5. Mail client setup and autoconfig. **Issue [litepanel-addons#62](https://github.com/toscani-tenekeu/litepanel-addons/issues/62)**
- **Where:** user, Email accounts. The only help is one line in the page description.
- **Change:** add a "Connect a device" row action that shows the IMAP, POP3 and SMTP host, ports, security and username for that mailbox, with copy buttons, plus a downloadable Apple `.mobileconfig`. Serve Thunderbird autoconfig (`autoconfig.<domain>/mail/config-v1.1.xml`) and Outlook autodiscover from nginx. The DNS addon adds `autoconfig`/`autodiscover` records and an SRV record per mail domain.
- **Why:** with autoconfig, Thunderbird, Outlook and iOS configure themselves from the address and password. Without it, users have to set up their mail client by hand.
- **Owner:** addon `mail` (+ `dns` records, `nginx` location) · **Effort:** M

### B6. Website logs for accounts. **Issue [litepanel-addons#63](https://github.com/toscani-tenekeu/litepanel-addons/issues/63)**
- **Where:** user, domain page and Websites group. nginx writes `/var/log/nginx/litepanel/<domain>.{access,error}.log`, but accounts cannot read them. PHP errors are not shown either.
- **Change:** add a "Logs" page in the nginx addon: pick a domain and Access or Error, see the last 200 lines (newest first, with a filter box), download the file. Add the PHP-FPM error log of the account's pool. Add a "Logs" tile on the domain page.
- **Why:** "500 error" can't be debugged without the error log. cPanel ("Errors", "Raw Access") and DirectAdmin ("Site Summary / Logs") both offer this.
- **Owner:** addon `nginx` (+ `php` for the pool log) · **Effort:** M

### B7. PHP settings per website. **Issue [litepanel-addons#64](https://github.com/toscani-tenekeu/litepanel-addons/issues/64)**
- **Where:** user, PHP version page. Only the version can be changed. Memory and upload size are global admin settings.
- **Change:** add a "PHP settings" row action per website with a short list of safe keys (`memory_limit`, `upload_max_filesize`, `post_max_size`, `max_execution_time`, `max_input_vars`, `display_errors`, `date.timezone`), capped by admin maximums, written as `php_admin_value` in that site's pool (or a per-site pool include).
- **Why:** WordPress and Nextcloud installs routinely need a bigger upload or memory limit. It is cPanel's "MultiPHP INI Editor" and DirectAdmin's "PHP settings".
- **Owner:** addon `php` · **Effort:** M

### B8. 2FA recovery codes, and resetting an account's 2FA from the panel.
- **Where:** all roles, Security → Two-factor. Admin and reseller, AccountDetail.
- **Change:** show 10 single-use recovery codes when 2FA is turned on (accepted in the login code field). Add a "Turn off 2FA" button on AccountDetail for managers (today only `litepanel reset-password --disable-2fa` on the CLI).
- **Why:** a lost phone today means a support ticket and root shell access.
- **Owner:** core · **Effort:** M

### B9. Git push-to-deploy and build step.
- **Where:** user, Git. Updates are "by hand" or "every 10 minutes".
- **Change:** add a per-repository webhook URL (secret token) for GitHub, GitLab or Gitea push events, and an optional "after pull" command (e.g. `composer install --no-dev`, `npm ci && npm run build`) run as the user, with its output in Tasks.
- **Owner:** addon `git` · **Effort:** M

### B10. Suspend and other actions from the accounts list.
- **Where:** admin and reseller, Accounts. Suspend lives only on AccountDetail, and there is no bulk selection, suspension reason or "suspended" page for visitors.
- **Change:** add a row menu (Suspend/Unsuspend, Change package, Log in as, Delete), checkboxes for bulk suspend or change package, and an optional reason shown to the account at sign-in. nginx serves a neutral "This site is suspended" page for the account's domains.
- **Owner:** core (+ `nginx` for the page) · **Effort:** M

### B11. Getting-started checklist per role.
- **Where:** home of each role, right after setup or a first sign-in.
- **Change:** a dismissible card with progress dots. Admin: hostname and panel HTTPS, web stack addons, first package, first account. Reseller: branding, name servers, first package, first account. User: add domain, point it here (B2), HTTPS, first mailbox, install an app or upload files. Each step links to its page and ticks itself from real state.
- **Why:** new users see 40 tiles and no next step. An empty Domains page says only "No domains yet."
- **Owner:** core · **Effort:** M

### B12. Install profiles in the setup wizard and the catalog.
- **Where:** admin, Setup → Addons step, and Addons → Catalog. These show a flat list of addons.
- **Change:** offer stacks: "Web hosting" (nginx, PHP, MariaDB, SSL, DNS, phpMyAdmin, backups), "Web + mail" (plus mail, webmail, spam), "Apps" (runtimes, git, Redis), "Minimal". Each can be ticked or unticked, and `requires` is already followed. This was in the original plan ("install profiles").
- **Owner:** core (wizard) + registry metadata · **Effort:** M

### B13. Remote database access and shared database users.
- **Where:** user, MariaDB and PostgreSQL pages.
- **Change:** an "Allowed hosts" action per database user (localhost only by default, plus listed IPs, and the firewall rule asked from the firewall addon). Let a user be added to several databases.
- **Owner:** addons `mariadb`, `postgresql` · **Effort:** M

### B14. Cron job history.
- **Where:** user, Cron jobs.
- **Change:** keep the last run time, exit code and the last 50 lines of output per job, add a "Run now" action, and show a dot for the last result.
- **Owner:** addon `cron` · **Effort:** M

### B15. Activity log filters.
- **Where:** all roles, Activity. It is mostly "login" lines.
- **Change:** filters by action type and account, a "Hide sign-ins" toggle, and a date range.
- **Owner:** core · **Effort:** S–M

---

## C. Large (L)

### C1. App management after install.
- **Where:** user, Apps. The only row actions are "Sign-in link" and delete.
- **Change:** show the installed version against the latest, "Update" (core and, for WordPress, plugins and themes through `wp-cli`) with an automatic backup of files and database first, an auto-update toggle, and "Clone to staging subdomain" and "Push staging live".
- **Why:** this is what Plesk's WP Toolkit and cPanel's Softaculous are bought for. Outdated WordPress is the first cause of hacked sites.
- **Owner:** addon `apps` (uses `backups` parts) · **Effort:** L

### C2. Import accounts from cPanel, DirectAdmin and HestiaCP backups.
- **Where:** admin and reseller.
- **Change:** upload or fetch a `cpmove-*.tar.gz` / DirectAdmin `user.*.tar.zst` / Hestia backup, map it to a package, and restore domains, files, databases, mail and DNS through the existing backup parts.
- **Why:** the main reason hosts don't switch panels is the migration.
- **Owner:** new addon `import` · **Effort:** L

### C3. Measure bandwidth per account and per domain.
- **Where:** packages, user home, admin "Needs attention".
- **Change:** the stats addon already parses access logs. Sum bytes per domain per month, report them to the core as account usage, show a meter, and at the limit show a warning (no email) and optionally throttle or suspend as the admin chooses.
- **Owner:** addon `stats` + core meter · **Effort:** M–L

### C4. In-panel notifications for every role.
- **Where:** header (a bell or a dot on the avatar), all roles.
- **Change:** a small inbox fed by events: certificate failed or renewed, backup failed, disk at 90 %, app update available, suspended by your reseller. Read state is kept per user. It never sends email (the Alerts addon keeps its opt-in channels for admins).
- **Owner:** core (store and UI) + addons emit through existing events · **Effort:** M–L

### C5. Recycle bin for the file manager.
- **Where:** user, Files. "Delete … This cannot be undone."
- **Change:** move deleted items to `~/.trash` with a "Trash" place in the sidebar, Restore, and automatic emptying after 7 days or at a size cap that counts against the quota.
- **Rule check:** keeps deleted files for a while. Confirm with the owner against the "no backups anywhere" rule.
- **Owner:** core (`_fs`) · **Effort:** M

### C6. Reseller tools.
- **Where:** reseller.
- **Change:** a DNS template for new domains (extra records, e.g. its own MX or a verification TXT), a welcome message shown to new accounts on first sign-in, a CSV export of accounts with usage, and a per-account note field.
- **Owner:** core (template and note) + `dns` · **Effort:** M–L

---

## Not proposed, on purpose

- An `.htaccess` editor or Apache-first features: nginx is primary.
- Welcome or "account created" emails: no extra emails (A8 covers handover with copy).
- Prices or a store: USD-only billing stays in WHMCS.
- Cards with shadows or hover lift for the new panels: use the existing flat cards and dots.
