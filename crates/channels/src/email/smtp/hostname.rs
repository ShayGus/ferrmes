//! Select the SMTP client name once per connection, as in `smtplib`.

use std::net::Ipv4Addr;

// getent hosts returns the address, the canonical name and then aliases.
// socket.getfqdn retains the input hostname only if reverse lookup failed.
fn client_name(host: &str, reverse: &str, ipv4: Option<Ipv4Addr>) -> String {
    let mut names = reverse.split_ascii_whitespace().skip(1).peekable();
    let fqdn = if names.peek().is_some() {
        names.find(|name| name.contains('.'))
    } else {
        host.contains('.').then_some(host)
    };
    fqdn.map_or_else(
        || format!("[{}]", ipv4.unwrap_or(Ipv4Addr::LOCALHOST)),
        str::to_owned,
    )
}

#[cfg(not(test))]
pub(super) async fn local() -> String {
    use std::{net::IpAddr, process::Stdio};

    use tokio::{process::Command, time::timeout};

    use crate::{email::transport::TIMEOUT, web_client::names::look_up};

    let host = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    // Lookup failures are expected on machines without a local DNS entry.
    // smtplib falls back to the local host's IPv4 address, then loopback.
    let Ok(Ok(addresses)) = timeout(TIMEOUT, look_up(&host)).await else {
        return client_name(&host, "", None);
    };
    let ipv4 = addresses.iter().find_map(|address| match address.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    });
    let Some(first) = addresses.first() else {
        return client_name(&host, "", ipv4);
    };
    let mut query = Command::new("getent");
    query
        .arg("hosts")
        .arg(first.ip().to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let Ok(Ok(output)) = timeout(TIMEOUT, query.output()).await else {
        return client_name(&host, "", ipv4);
    };
    let reverse = if output.status.success() {
        std::str::from_utf8(&output.stdout).unwrap_or_default()
    } else {
        ""
    };
    client_name(&host, reverse, ipv4)
}

#[cfg(test)]
#[derive(serde::Deserialize)]
pub(in crate::email) struct SyntheticHost {
    host: String,
    reverse: Option<Vec<String>>,
    ipv4: Option<Ipv4Addr>,
}

#[cfg(test)]
tokio::task_local! {
    pub(in crate::email) static TEST_CLIENT: Option<SyntheticHost>;
}

#[cfg(test)]
pub(super) fn local() -> std::future::Ready<String> {
    let name = TEST_CLIENT.try_with(|host| {
        let host = host.as_ref()?;
        let reverse = host.reverse.as_ref().map_or_else(String::new, |names| {
            format!(
                "{} {}",
                host.ipv4.unwrap_or(Ipv4Addr::LOCALHOST),
                names.join(" ")
            )
        });
        Some(client_name(&host.host, &reverse, host.ipv4))
    });
    std::future::ready(
        name.ok()
            .flatten()
            .unwrap_or_else(|| "peer.test".to_owned()),
    )
}
