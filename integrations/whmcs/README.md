# litePanel for WHMCS

A WHMCS server (provisioning) module. WHMCS creates, suspends, unsuspends and
terminates litePanel accounts, changes their package and password, and gives
clients and staff a **Log in to litePanel** button that signs them straight in.

Needs litePanel **0.6.0** or newer.

## Install

1. Copy `modules/servers/litepanel` into your WHMCS folder, so you have
   `<whmcs>/modules/servers/litepanel/litepanel.php`.
2. In litePanel, sign in as the admin (or as the reseller that should own the
   accounts), open **Profile → API tokens** and create a token with the
   **write** scope. Copy it; it is shown once.
3. In WHMCS, go to **System Settings → Servers → Add New Server**:
   - **Module**: litePanel
   - **Hostname**: your panel's name, for example `panel.example.com`
   - **Access Hash**: the token (`lpt_…`). The Password field works too.
   - **Secure**: ticked when the panel uses HTTPS (recommended)
   - **Port**: the panel port, `8899` by default
   - Click **Test Connection**.
4. For each product, open **Module Settings**, pick **litePanel** and the
   server group, then choose the litePanel **Package**. A reseller package
   makes a reseller account.

## What each action does

| WHMCS | litePanel |
|---|---|
| Create | Makes the account with the product's package, and adds the order's domain (not for reseller packages) |
| Suspend / Unsuspend | Suspends or unsuspends the account; addons react (sites, mail, VPS stop) |
| Terminate | Deletes the account and its files. Safe to run again |
| Change package | Moves the account to the product's package |
| Change password | Sets the account's panel password |
| Log in to litePanel | Opens a one-time sign-in link (valid 60 seconds, single use) |

## Usernames

litePanel usernames are 3 to 16 lowercase letters and digits and start with a
letter. When the WHMCS username doesn't fit (for example `Acme-Shop.com`), the
module makes one (`acmeshopcom`), adds digits if it is taken, and saves it back
to the WHMCS service so both sides match.

## Security notes

- The token can manage every account its owner manages. Use a reseller's token
  to keep WHMCS limited to that reseller's accounts.
- Sign-in links skip the account's two-factor code, as with other panels'
  billing integrations; anyone who can use the WHMCS client area for that
  service can sign in. Each link works once, within 60 seconds, and is recorded
  in the audit log (`sso_link`, `sso_login`).
- Passwords and the token are hidden from the WHMCS module log.
