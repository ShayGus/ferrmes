//! Linux no-token mode accepts connections owned by this uid or root.
//! See `loopback_peer_uid` in Hermes v1.0.8 and test-kit/HERMES-LICENSE.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

fn endpoint(value: &str) -> Option<SocketAddr> {
    let (raw, port) = value.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    // /proc prints each 32-bit word in native order, including for IPv6.
    if !raw.is_ascii() || !matches!(raw.len(), 8 | 32) {
        return None;
    }
    let mut bytes = [0; 16];
    for (chunk, word) in raw
        .as_bytes()
        .as_chunks::<8>()
        .0
        .iter()
        .zip(bytes.as_chunks_mut::<4>().0.iter_mut())
    {
        let value = u32::from_str_radix(str::from_utf8(chunk).ok()?, 16).ok()?;
        word.copy_from_slice(&value.to_ne_bytes());
    }
    let ip = if raw.len() == 8 {
        IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]))
    } else {
        IpAddr::V6(Ipv6Addr::from(bytes)).to_canonical()
    };
    Some(SocketAddr::new(ip, port))
}

pub(super) fn find(records: &str, client: SocketAddr, local: SocketAddr) -> Option<u32> {
    let normalize = |addr: SocketAddr| SocketAddr::new(addr.ip().to_canonical(), addr.port());
    let (client, local) = (normalize(client), normalize(local));
    records.lines().skip(1).find_map(|row| {
        let mut fields = row.split_ascii_whitespace().skip(1);
        if endpoint(fields.next()?)? != client || endpoint(fields.next()?)? != local {
            return None;
        }
        let uid = fields.nth(4)?.parse().ok()?;
        // A closing socket whose process is gone also shows UID zero.
        (fields.nth(1)?.parse::<u64>().ok()? != 0).then_some(uid)
    })
}

pub(super) fn refusal(found: Option<u32>, current: u32) -> Option<&'static str> {
    if found == Some(current) || found == Some(0) {
        return None;
    }
    Some(
        "caller runs as another OS user (no A2A token configured); configure A2A_BEARER_TOKEN or A2A_PEER_TOKENS to accept it",
    )
}

pub(super) async fn other_user(client: SocketAddr, local: SocketAddr) -> Option<&'static str> {
    let current = rustix::process::getuid().as_raw();
    for file in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(table) = tokio::fs::read_to_string(file).await
            && let Some(uid) = find(&table, client, local)
        {
            return refusal(Some(uid), current);
        }
    }
    refusal(None, current)
}
