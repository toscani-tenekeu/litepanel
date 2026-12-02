//! "Does this domain point here?": A, AAAA and NS looked up through public
//! resolvers with a small UDP query (no local PowerDNS, no new dependency).

use super::*;
use axum::extract::{Path, State};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;

const RESOLVERS: [&str; 2] = ["1.1.1.1:53", "8.8.8.8:53"];

fn build(name: &str, qtype: u16, id: u16) -> Vec<u8> {
    let mut q = vec![(id >> 8) as u8, id as u8, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
    for l in name.trim_end_matches('.').split('.') {
        q.push(l.len() as u8);
        q.extend(l.as_bytes());
    }
    q.extend([0, (qtype >> 8) as u8, qtype as u8, 0, 1]);
    q
}

/// Reads a (possibly compressed) name at `i`; returns it and the offset after it.
fn read_name(b: &[u8], mut i: usize) -> Option<(String, usize)> {
    let mut out = Vec::new();
    let mut end = None;
    for _ in 0..64 {
        let n = *b.get(i)? as usize;
        if n == 0 {
            return Some((out.join("."), end.unwrap_or(i + 1)));
        }
        if n & 0xC0 == 0xC0 {
            let p = ((n & 0x3F) << 8) | *b.get(i + 1)? as usize;
            end.get_or_insert(i + 2);
            i = p;
            continue;
        }
        out.push(String::from_utf8_lossy(b.get(i + 1..i + 1 + n)?).to_lowercase());
        i += 1 + n;
    }
    None
}

/// The answer records of one type: (rcode, values).
fn parse(b: &[u8], qtype: u16) -> Option<(u8, Vec<String>)> {
    if b.len() < 12 {
        return None;
    }
    let rcode = b[3] & 0x0F;
    let (qd, an) = (u16::from_be_bytes([b[4], b[5]]) as usize, u16::from_be_bytes([b[6], b[7]]) as usize);
    let mut i = 12;
    for _ in 0..qd {
        i = read_name(b, i)?.1 + 4;
    }
    let mut out = Vec::new();
    for _ in 0..an {
        let (_, j) = read_name(b, i)?;
        let t = u16::from_be_bytes([*b.get(j)?, *b.get(j + 1)?]);
        let len = u16::from_be_bytes([*b.get(j + 8)?, *b.get(j + 9)?]) as usize;
        let d = j + 10;
        if t == qtype {
            match t {
                1 if len == 4 => out.push(Ipv4Addr::new(b[d], b[d + 1], b[d + 2], b[d + 3]).to_string()),
                28 if len == 16 => out.push(Ipv6Addr::from(<[u8; 16]>::try_from(&b[d..d + 16]).ok()?).to_string()),
                2 => out.push(read_name(b, d)?.0),
                _ => {}
            }
        }
        i = d + len;
    }
    Some((rcode, out))
}

async fn ask(name: &str, qtype: u16) -> Option<Vec<String>> {
    for r in RESOLVERS {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else { continue };
        let id = (crate::util::now() as u16) ^ qtype;
        let addr: SocketAddr = r.parse().ok()?;
        if sock.send_to(&build(name, qtype, id), addr).await.is_err() {
            continue;
        }
        let mut buf = [0u8; 1500];
        if let Ok(Ok((n, _))) = tokio::time::timeout(Duration::from_secs(3), sock.recv_from(&mut buf)).await {
            if n > 2 && buf[0..2] == [(id >> 8) as u8, id as u8] {
                if let Some((rc, v)) = parse(&buf[..n], qtype) {
                    if rc == 0 || rc == 3 {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

/// The name servers of the zone a name lives in: walk up until some answer.
async fn zone_ns(name: &str) -> Vec<String> {
    let labels: Vec<&str> = name.split('.').collect();
    for i in 0..labels.len().saturating_sub(1) {
        if let Some(v) = ask(&labels[i..].join("."), 2).await {
            if !v.is_empty() {
                return v;
            }
        }
    }
    Vec::new()
}

pub async fn check(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    let (name, ns_ours) = {
        let conn = app.db.get();
        let (name, uid): (String, i64) = conn
            .query_row("SELECT name, user_id FROM domains WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(not_found)?;
        let owner = load_user(&conn, uid)?.ok_or_else(not_found)?;
        if uid != auth.user.id && !auth.can_manage(&owner) {
            return Err(forbidden());
        }
        let (a, b) = brand::nameservers_for(&conn, &owner);
        (name, [a, b].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>())
    };
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_string();
    let ours = if ns_ours.is_empty() { vec![host.to_lowercase()] } else { ns_ours.iter().map(|s| s.to_lowercase()).collect() };
    let ip = system::server_ip().await;
    let www = format!("www.{name}");
    let (a, aaaa, wa, ns) = tokio::join!(ask(&name, 1), ask(&name, 28), ask(&www, 1), zone_ns(&name));
    let here = |v: &Option<Vec<String>>| -> Value {
        match (v, &ip) {
            (None, _) => Value::Null,
            (Some(l), Some(ip)) if !l.is_empty() => json!(l.iter().any(|x| x == ip)),
            _ => json!(false),
        }
    };
    let ns_here = !ns.is_empty() && ns.iter().all(|n| ours.contains(n));
    Ok(Json(json!({
        "name": name, "server_ip": ip,
        "a": a.clone().unwrap_or_default(), "aaaa": aaaa.clone().unwrap_or_default(), "www": wa.clone().unwrap_or_default(),
        "a_here": here(&a), "www_here": here(&wa),
        "lookup_failed": a.is_none() && aaaa.is_none(),
        "ns": ns, "ns_ours": ours, "ns_here": ns_here,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_a_answer() {
        // header: 1 question, 1 answer; answer name is a pointer to offset 12.
        let mut p = vec![0, 1, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'a', b'b', b'c', 0, 0, 1, 0, 1];
        p.extend([0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 1, 2, 3, 4]);
        assert_eq!(parse(&p, 1), Some((0, vec!["1.2.3.4".to_string()])));
    }
}
