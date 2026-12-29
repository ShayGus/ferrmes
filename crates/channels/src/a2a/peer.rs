//! Linux no-token mode accepts connections owned by this uid or root.
//! See `loopback_peer_uid` in Hermes v1.0.8 and test-kit/HERMES-LICENSE.
use netlink_packet_core::{NLM_F_REQUEST, NetlinkHeader, NetlinkMessage, NetlinkPayload};
use netlink_packet_sock_diag::{
    SockDiagMessage,
    constants::{AF_INET, AF_INET6, IPPROTO_TCP},
    inet::{ExtensionFlags, InetRequest, SocketId, StateFlags},
};
use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType, netlink, recvfrom, send,
    socket_with,
};
use std::{
    fs::File,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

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

fn normalize(addr: SocketAddr) -> SocketAddr {
    SocketAddr::new(addr.ip().to_canonical(), addr.port())
}

pub(super) fn find(records: &str, client: SocketAddr, local: SocketAddr) -> Option<u32> {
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

/// Ask the kernel for the one socket between these ends. `None` leaves the
/// answer to the tables.
fn query(client: SocketAddr, local: SocketAddr) -> io::Result<Option<u32>> {
    let mut header = NetlinkHeader::default();
    header.flags = NLM_F_REQUEST;
    let mut request = NetlinkMessage::new(
        header,
        NetlinkPayload::from(SockDiagMessage::InetRequest(InetRequest {
            family: if client.is_ipv4() { AF_INET } else { AF_INET6 },
            protocol: IPPROTO_TCP,
            extensions: ExtensionFlags::empty(),
            states: StateFlags::all(),
            socket_id: SocketId {
                source_port: client.port(),
                destination_port: local.port(),
                source_address: client.ip(),
                destination_address: local.ip(),
                interface_id: 0,
                // The socket is known by its ends alone.
                cookie: [0xff; 8],
            },
        })),
    );
    request.finalize();
    let mut message = vec![0; request.buffer_len()];
    request.serialize(&mut message);

    let socket = socket_with(
        AddressFamily::NETLINK,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        Some(netlink::SOCK_DIAG),
    )?;
    send(&socket, &message, SendFlags::empty())?;
    let mut answer = [0; 4096];
    // The kernel queues its answer before `send` returns, so there is nothing to wait for.
    let (length, _, sender) = recvfrom(&socket, &mut answer, RecvFlags::DONTWAIT)?;
    // A program with CAP_NET_ADMIN can also write to this socket. Zero is the kernel.
    let sender = sender
        .map(netlink::SocketAddrNetlink::try_from)
        .transpose()?;
    if sender.is_none_or(|sender| sender.pid() != 0) {
        return Ok(None);
    }
    let answer = NetlinkMessage::<SockDiagMessage>::deserialize(&answer[..length])
        .map_err(io::Error::other)?;
    let NetlinkPayload::InnerMessage(SockDiagMessage::InetResponse(found)) = answer.payload else {
        return Ok(None);
    };
    let row = found.header;
    let ends = (
        SocketAddr::new(row.socket_id.source_address, row.socket_id.source_port),
        SocketAddr::new(
            row.socket_id.destination_address,
            row.socket_id.destination_port,
        ),
    );
    // Without the connection, the kernel offers a socket that listens on the client's
    // port. It also offers an IPv6 socket with these IPv4 ends: its address differs
    // here on purpose, because Hermes looks for an IPv4 socket with the same ends first.
    Ok((ends == (client, local) && row.inode != 0).then_some(row.uid))
}

/// The tables list every connection of the computer. One read costs 16 ms on an
/// idle computer and took 19 seconds on a busy one, so the kernel is asked for
/// this connection first. Only a live owner settles it. A kernel without that
/// query answers as if the connection were absent, so then, and after a failed
/// query, the tables decide as in Hermes. Where the table cannot be opened,
/// Hermes finds no owner.
pub(super) fn owner<R: io::Read>(
    client: SocketAddr,
    local: SocketAddr,
    open: impl Fn(&str) -> io::Result<R>,
) -> Option<u32> {
    const TABLES: [&str; 2] = ["/proc/net/tcp", "/proc/net/tcp6"];
    let (client, local) = (normalize(client), normalize(local));
    if let Ok(Some(uid)) = query(client, local)
        && open(TABLES[usize::from(client.is_ipv6())]).is_ok()
    {
        return Some(uid);
    }
    TABLES.into_iter().find_map(|table| {
        let rows = io::read_to_string(open(table).ok()?).ok()?;
        find(&rows, client, local)
    })
}

pub(super) async fn other_user(client: SocketAddr, local: SocketAddr) -> Option<&'static str> {
    let current = rustix::process::getuid().as_raw();
    let found =
        tokio::task::spawn_blocking(move || owner(client, local, |table| File::open(table))).await;
    // A lookup that did not finish found no owner, and an unknown owner is refused.
    refusal(found.unwrap_or(None), current)
}
