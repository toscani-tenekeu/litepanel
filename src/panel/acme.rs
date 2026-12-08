//! HTTPS for the panel itself with Let's Encrypt (HTTP-01). The panel binds
//! port 80 for a few seconds to answer the challenge, through the
//! CAP_NET_BIND_SERVICE capability its systemd unit grants.

use super::db::{self, Db};
use axum::extract::{Path, State};
use axum::routing::get;
use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use instant_acme::{Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus, RetryPolicy};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) fn tls_dir() -> String {
    let db = std::env::var("LP_DB").unwrap_or_else(|_| db::DB_PATH.to_string());
    let base = std::path::Path::new(&db).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| ".".into());
    format!("{base}/tls")
}

pub async fn tls_config(db: &Db) -> Option<RustlsConfig> {
    if db::setting(&db.get(), "tls_enabled").as_deref() != Some("1") {
        return None;
    }
    let dir = tls_dir();
    match RustlsConfig::from_pem_file(format!("{dir}/cert.pem"), format!("{dir}/key.pem")).await {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("TLS turned on but the certificate could not be loaded ({e}); serving plain HTTP");
            None
        }
    }
}

type Tokens = Arc<Mutex<HashMap<String, String>>>;

async fn challenge(State(t): State<Tokens>, Path(token): Path<String>) -> Result<String, axum::http::StatusCode> {
    t.lock().unwrap().get(&token).cloned().ok_or(axum::http::StatusCode::NOT_FOUND)
}

/// Signs in to Let's Encrypt with saved credentials, or makes a new account.
/// Returns the account and, when new, its credentials to save.
pub async fn account(saved: Option<AccountCredentials>, email: &str, staging: bool) -> Result<(Account, Option<AccountCredentials>), String> {
    let e = |x: instant_acme::Error| format!("ACME: {x}");
    if let Some(c) = saved {
        return Ok((Account::builder().map_err(e)?.from_credentials(c).await.map_err(e)?, None));
    }
    let contact = format!("mailto:{email}");
    let contacts: Vec<&str> = if email.is_empty() { vec![] } else { vec![contact.as_str()] };
    let url = if staging { LetsEncrypt::Staging.url() } else { LetsEncrypt::Production.url() };
    let (acc, creds) = Account::builder()
        .map_err(e)?
        .create(&NewAccount { contact: &contacts, terms_of_service_agreed: true, only_return_existing: false }, url.to_owned(), None)
        .await
        .map_err(e)?;
    Ok((acc, Some(creds)))
}

/// Runs one HTTP-01 order. `present(token, key_authorization)` must make
/// http://<name>/.well-known/acme-challenge/<token> return the key authorization.
/// Returns (private key PEM, certificate chain PEM).
pub async fn order<F>(account: &Account, names: &[String], present: F) -> Result<(String, String), String>
where
    F: Fn(&str, &str) -> Result<(), String>,
{
    let e = |x: instant_acme::Error| format!("ACME: {x}");
    let ids: Vec<Identifier> = names.iter().map(|n| Identifier::Dns(n.clone())).collect();
    let mut order = account.new_order(&NewOrder::new(&ids)).await.map_err(e)?;
    let mut authz = order.authorizations();
    while let Some(a) = authz.next().await {
        let mut a = a.map_err(e)?;
        if a.status == AuthorizationStatus::Valid {
            continue;
        }
        let mut ch = a.challenge(ChallengeType::Http01).ok_or("Let's Encrypt offered no HTTP-01 challenge")?;
        present(&ch.token, ch.key_authorization().as_str())?;
        ch.set_ready().await.map_err(e)?;
    }
    let status = order.poll_ready(&RetryPolicy::default().timeout(Duration::from_secs(90))).await.map_err(e)?;
    if status != OrderStatus::Ready {
        let mut why = String::new();
        let mut authz = order.authorizations();
        while let Some(Ok(a)) = authz.next().await {
            for c in &a.challenges {
                if let Some(err) = &c.error {
                    why.push_str(&format!("\n{}: {}", a.identifier(), err.detail.clone().unwrap_or_default()));
                }
            }
        }
        return Err(format!(
            "Let's Encrypt could not check {} ({status:?}). Make sure each name points to this server and port 80 is open.{why}",
            names.join(", ")
        ));
    }
    let key = order.finalize().await.map_err(e)?;
    let chain = order.poll_certificate(&RetryPolicy::default()).await.map_err(e)?;
    Ok((key, chain))
}

pub fn write_key(path: &str, key: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path).map_err(|x| x.to_string())?;
    std::io::Write::write_all(&mut f, key.as_bytes()).map_err(|x| x.to_string())
}

/// The panel's own certificate: answers the challenge on port 80 itself.
pub async fn issue(db: &Db, domain: &str, email: &str) -> Result<(), String> {
    let saved = db::setting(&db.get(), "acme_account").and_then(|s| serde_json::from_str::<AccountCredentials>(&s).ok());
    let (account, creds) = account(saved, email, false).await?;
    if let Some(c) = creds {
        db::set_setting(&db.get(), "acme_account", &serde_json::to_string(&c).unwrap_or_default());
    }

    // Answer HTTP-01 challenges on port 80 while the order runs.
    let tokens: Tokens = Arc::new(Mutex::new(HashMap::new()));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:80")
        .await
        .map_err(|x| format!("Port 80 is not free ({x}). Let's Encrypt needs it to check the domain."))?;
    let router = Router::new().route("/.well-known/acme-challenge/{token}", get(challenge)).with_state(tokens.clone());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let t = tokens.clone();
    let result = order(&account, &[domain.to_string()], move |tok, ka| {
        t.lock().unwrap().insert(tok.to_string(), ka.to_string());
        Ok(())
    })
    .await;
    server.abort();
    let (key, chain) = result?;

    let dir = tls_dir();
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    write_key(&format!("{dir}/key.pem"), &key)?;
    std::fs::write(format!("{dir}/cert.pem"), chain).map_err(|x| x.to_string())?;
    let conn = db.get();
    db::set_setting(&conn, "tls_domain", domain);
    db::set_setting(&conn, "tls_email", email);
    db::set_setting(&conn, "tls_issued_at", &crate::util::now().to_string());
    // Mail and other addons can use the same certificate for the server's name.
    crate::panel::addons::emit("server.certificate_changed", serde_json::json!({ "domain": domain, "cert": format!("{dir}/cert.pem"), "key": format!("{dir}/key.pem") }));
    Ok(())
}

/// Renews the certificate 30 days before it expires (Let's Encrypt gives 90).
pub async fn renew_loop(db: Db, cfg: RustlsConfig) {
    loop {
        tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
        let (issued, domain, email) = {
            let c = db.get();
            (
                db::setting(&c, "tls_issued_at").and_then(|x| x.parse::<i64>().ok()).unwrap_or(0),
                db::setting(&c, "tls_domain"),
                db::setting(&c, "tls_email").unwrap_or_default(),
            )
        };
        let Some(domain) = domain else { continue };
        if crate::util::now() - issued < 60 * 86400 {
            continue;
        }
        match issue(&db, &domain, &email).await {
            Ok(()) => {
                let dir = tls_dir();
                if let Err(e) = cfg.reload_from_pem_file(format!("{dir}/cert.pem"), format!("{dir}/key.pem")).await {
                    eprintln!("TLS reload failed: {e}");
                }
                eprintln!("TLS certificate renewed for {domain}");
            }
            Err(e) => eprintln!("TLS renewal failed: {e}"),
        }
    }
}
