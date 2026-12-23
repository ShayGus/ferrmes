//! What the gateway tells systemd. systemd listens only to the main process of a service, and that is this one.

use std::{
    io,
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
};

use crate::gateway::{python::strip, rules::Rule};

/// The address of systemd, or an empty text.
const ADDRESS: &str = "gateway.systemd_notify:_notify_socket()";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.systemd_notify:_notify_socket",
        &["$env:NOTIFY_SOCKET"],
        |call| {
            let address: Option<String> = call.need("$env:NOTIFY_SOCKET");
            let address = address.unwrap_or_default();
            Some(strip(&address).into())
        },
    ),
    Rule::plain("gateway.systemd_notify:notify", &[ADDRESS], |call| {
        let address: String = call.need(ADDRESS)?;
        let message: String = call.get("message").unwrap_or_default();
        let has_both = !address.is_empty() && !message.is_empty();
        Some((has_both && send(&address, &message).is_ok()).into())
    }),
];

fn send(address: &str, message: &str) -> io::Result<()> {
    let address = match address.strip_prefix('@') {
        Some(name) => SocketAddr::from_abstract_name(name)?,
        None => SocketAddr::from_pathname(address)?,
    };
    let socket = UnixDatagram::unbound()?;
    // systemd can be slow, and the gateway must not wait for it.
    socket.set_nonblocking(true)?;
    socket.send_to_addr(message.as_bytes(), &address)?;
    Ok(())
}
