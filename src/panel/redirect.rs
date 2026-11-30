//! Once the panel serves HTTPS, someone who types http:// for the panel's address
//! gets a redirect to https:// on the same port, instead of TLS bytes their browser can't read.

use axum_server::accept::Accept;
use std::{future::Future, io, pin::Pin, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

/// Inner acceptor for the HTTPS listener: TLS connections go on to the handshake,
/// plain HTTP ones get a redirect and are closed.
#[derive(Clone, Copy, Default)]
pub struct HttpToHttps;

impl<S: Send + 'static> Accept<TcpStream, S> for HttpToHttps {
    type Stream = TcpStream;
    type Service = S;
    type Future = Pin<Box<dyn Future<Output = io::Result<(TcpStream, S)>> + Send>>;

    fn accept(&self, stream: TcpStream, service: S) -> Self::Future {
        Box::pin(async move {
            let mut first = [0u8; 1];
            let n = tokio::time::timeout(Duration::from_secs(10), stream.peek(&mut first))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            // 0x16 starts every TLS handshake.
            if n == 0 || first[0] == 0x16 {
                return Ok((stream, service));
            }
            redirect(stream).await;
            Err(io::Error::other("plain HTTP on the HTTPS port"))
        })
    }
}

async fn redirect(mut s: TcpStream) {
    let mut buf = vec![0u8; 4096];
    let mut len = 0;
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while len < buf.len() {
            match s.read(&mut buf[len..]).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    len += n;
                    if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
    })
    .await;
    let req = String::from_utf8_lossy(&buf[..len]);
    let reply = match location(&req) {
        Some(url) => format!("HTTP/1.1 301 Moved Permanently\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        None => {
            let body = "This panel uses HTTPS. Open it with https:// instead of http://.\n";
            format!("HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
        }
    };
    let _ = s.write_all(reply.as_bytes()).await;
    let _ = s.shutdown().await;
}

/// The https:// address for a plain HTTP request, from its Host header and path.
pub fn location(req: &str) -> Option<String> {
    let mut lines = req.lines();
    let path = lines.next()?.split(' ').nth(1).filter(|p| p.starts_with('/') && !p.starts_with("//")).unwrap_or("/");
    let host = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case("host").then(|| v.trim())
    })?;
    let ok = |c: char| c.is_ascii_alphanumeric() || ".-:[]".contains(c);
    if host.is_empty() || host.len() > 255 || !host.chars().all(ok) || !path.chars().all(|c| c.is_ascii_graphic()) {
        return None;
    }
    Some(format!("https://{host}{path}"))
}

#[cfg(test)]
mod tests {
    use super::location;

    #[test]
    fn builds_https_address() {
        let r = "GET /accounts?x=1 HTTP/1.1\r\nHost: panel.example.com:8899\r\nUser-Agent: t\r\n\r\n";
        assert_eq!(location(r).as_deref(), Some("https://panel.example.com:8899/accounts?x=1"));
        assert_eq!(location("GET / HTTP/1.1\r\nhost: 10.0.0.1:8899\r\n\r\n").as_deref(), Some("https://10.0.0.1:8899/"));
        assert_eq!(location("GET //evil.com HTTP/1.1\r\nHost: a.com\r\n\r\n").as_deref(), Some("https://a.com/"));
        assert_eq!(location("GET / HTTP/1.1\r\nHost: a.com/evil\r\n\r\n"), None);
        assert_eq!(location("GET / HTTP/1.0\r\n\r\n"), None);
    }
}
