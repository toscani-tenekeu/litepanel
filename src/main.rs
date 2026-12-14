mod addons;
mod agent;
mod cli;
mod fs;
mod install;
mod panel;
mod ports;
mod proto;
mod selfupdate;
mod term;
mod util;

const HELP: &str = "litePanel - fast, lightweight Linux control panel

Usage: litepanel <command>

Setup (as root):
  install                       Set litePanel up on this server, or update it (install.sh runs this)
  uninstall [--purge]           Remove litePanel; --purge also removes hosting accounts and their files

Services (started by systemd):
  panel                         Run the web panel (as the litepanel user)
  agent                         Run the root agent
  quota-setup                   Turn on disk quotas for /home (at every boot)

Tools:
  tls-self-signed               Serve HTTPS with a certificate made on this server (used by the installer)
  create-admin <username>       Create an admin account and print its password
  setup-link                    Print a new one-time link to the setup wizard (before the first admin exists)
  reset-password <username>     Set a new random password [--disable-2fa]
  accounts                      List accounts
  domains                       List domains: name kind parent owner status
  quotas                        Disk limits of hosting accounts: username disk_mb inodes
  status                        Show panel and agent status
  version                       Print the version

Addons:
  addon list                    List installed addons
  addon install <id> [--settings <file.json>]
                                Install an addon from the catalog
  addon install-dir <path>      Install an addon from a local folder (development)
  addon keygen <keyfile>        Make an Ed25519 key for signing a registry
  addon build-registry <dir> <keyfile>
                                Pack <dir>/addons/*, write <dir>/index.json and sign it

Tasks (used by addons, as root):
  task register --user <u> --title <t> --unit <unit>   show a background job in the account's tasks

Backups (used by the backup addons, as root):
  backup export-account <user>          the account, its package, features and domains (JSON)
  backup import-account <file> [--parent <reseller>]
                                        recreate it here (keeps its password)
  backup hooks <event> <json>           run backup.export / backup.import on every addon
  backup accounts [--reseller <name>]   accounts in restore order (JSON)
  backup export-settings | import-settings <file>

Certificates (used by the SSL addon):
  cert issue --webroot <dir> --dir <dir> [--email <e>] [--staging] <names...>
  cert renew --webroot <dir> --dir <dir> [--days 30]
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let _ = rustls::crypto::ring::default_provider().install_default();
    let rt = || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(8)
            .enable_all()
            .build()
            .expect("tokio runtime")
    };
    let res = match cmd {
        "panel" => rt().block_on(panel::run()),
        "_fs" => fs::helper(),
        "install" => install::install(),
        "uninstall" => install::uninstall(&args[1..]),
        "quota-setup" => install::quota_setup(),
        "agent" => rt().block_on(agent::serve()),
        "create-admin" => match args.get(1) {
            Some(u) => cli::create_admin(u),
            None => Err("usage: litepanel create-admin <username>".into()),
        },
        "setup-link" => cli::setup_link(),
        "tls-self-signed" => cli::tls_self_signed(),
        "reset-password" => match args.get(1) {
            Some(u) => cli::reset_password(u, args.iter().any(|a| a == "--disable-2fa")),
            None => Err("usage: litepanel reset-password <username> [--disable-2fa]".into()),
        },
        "accounts" => cli::accounts(&args[1..]),
        "domains" => cli::domains(),
        "quotas" => cli::quotas(),
        "addon" => rt().block_on(cli::addon(&args[1..])),
        "backup" => rt().block_on(cli::backup(&args[1..])),
        "task" => cli::task(&args[1..]),
        "cert" => rt().block_on(cli::cert(&args[1..])),
        "status" => rt().block_on(cli::status()),
        "version" | "--version" | "-V" => {
            println!("litePanel {}", panel::VERSION);
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("unknown command: {other}\n\n{HELP}")),
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
