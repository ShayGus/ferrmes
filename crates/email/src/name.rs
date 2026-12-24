//! The name of this computer, as a mail server wants to hear it.

use std::net::IpAddr;

use dns_lookup::{get_hostname, lookup_addr, lookup_host};
use tokio::task::spawn_blocking;

/// The whole name of this computer, such as `box.example.org`. Without one it is its address: `[127.0.1.1]`.
pub(crate) async fn own_name() -> String {
    let name = spawn_blocking(|| {
        let short = get_hostname().unwrap_or_default();
        whole(&short).unwrap_or_else(|| format!("[{}]", own_address(&short)))
    });
    name.await.unwrap_or_else(|_| "[127.0.0.1]".to_owned())
}

/// `socket.getfqdn()`, if it has a dot.
fn whole(short: &str) -> Option<String> {
    let address = lookup_host(short).ok().and_then(|mut all| all.next());
    let name = address.and_then(|address| lookup_addr(&address).ok());
    // Without a name the system gives the address again.
    let name = name.filter(|name| name.parse::<IpAddr>().is_err());
    let mut all = name.into_iter().chain([short.to_owned()]);
    all.find(|name| name.contains('.'))
}

/// `socket.gethostbyname(name)`
fn own_address(short: &str) -> String {
    let all = lookup_host(short).ok();
    let address = all.and_then(|mut all| all.find(IpAddr::is_ipv4));
    address.map_or("127.0.0.1".to_owned(), |address| address.to_string())
}
