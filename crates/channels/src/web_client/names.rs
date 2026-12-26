use std::{
    collections::HashMap,
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
};

use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
};

/// Finds the addresses of a name, and remembers them.
///
/// Hermes writes the addresses into the log when nobody answers there, and the error of `reqwest` does not have them.
#[derive(Clone, Default)]
pub(super) struct Names {
    found: Arc<Mutex<HashMap<String, Vec<IpAddr>>>>,
}

impl Names {
    /// The addresses of this host that `aiohttp` names in its error.
    pub(super) fn last_tried(&self, url: &Url) -> Vec<SocketAddr> {
        let host = url.host_str().unwrap_or_default();
        let port = url.port_or_known_default().unwrap_or_default();
        let number = host.trim_matches(['[', ']']).parse::<IpAddr>();
        let addresses = number.map_or_else(
            |_| {
                let found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
                last_round(found.get(host).map_or(&[], Vec::as_slice))
            },
            |number| vec![number],
        );
        addresses
            .into_iter()
            .map(|address| (address, port).into())
            .collect()
    }
}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let found = Arc::clone(&self.found);
        Box::pin(async move {
            let addresses = look_up(name.as_str()).await?;
            let ips = addresses.iter().map(SocketAddr::ip).collect();
            let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
            found.insert(name.as_str().to_owned(), ips);
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[cfg(not(test))]
pub(crate) async fn look_up(name: &str) -> io::Result<Vec<SocketAddr>> {
    Ok(tokio::net::lookup_host((name, 0)).await?.collect())
}

/// No test asks a name server. Some of them have an answer for each name, and then a test talks to a stranger.
#[cfg(test)]
pub(crate) fn look_up(name: &str) -> std::future::Ready<io::Result<Vec<SocketAddr>>> {
    let address = |last| SocketAddr::from(([127, 0, 0, last], 0));
    std::future::ready(match name {
        "one.test" | "localhost" => Ok(vec![address(1)]),
        literal if literal.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) => literal
            .parse::<IpAddr>()
            .map(|ip| vec![SocketAddr::new(ip, 0)])
            .map_err(io::Error::other),
        "two.test" => Ok(vec![address(1), address(2)]),
        // The text of the standard library for a name that does not exist.
        _ => Err(io::Error::other(
            "failed to lookup address information: Name or service not known",
        )),
    })
}

/// `aiohttp` tries the first IPv4 address and the first IPv6 address, then the second ones, and so on. Its error has the
/// addresses of the last round.
fn last_round(addresses: &[IpAddr]) -> Vec<IpAddr> {
    let round = |place: usize| {
        let is_same_kind = |other: &&IpAddr| other.is_ipv4() == addresses[place].is_ipv4();
        addresses[..place].iter().filter(is_same_kind).count()
    };
    let last = (0..addresses.len()).map(round).max();
    (0..addresses.len())
        .filter(|place| Some(round(*place)) == last)
        .map(|place| addresses[place])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_round_has_one_address_of_each_kind() {
        let addresses = |texts: &[&str]| -> Vec<IpAddr> {
            texts.iter().map(|text| text.parse().unwrap()).collect()
        };
        for (found, last) in [
            (&[][..], &[][..]),
            (&["1.1.1.1"], &["1.1.1.1"]),
            (&["1.1.1.1", "2.2.2.2"], &["2.2.2.2"]),
            (&["::1", "::2", "1.1.1.1"], &["::2"]),
            (&["::1", "1.1.1.1"], &["::1", "1.1.1.1"]),
            (&["::1", "1.1.1.1", "2.2.2.2", "::2"], &["2.2.2.2", "::2"]),
        ] {
            assert_eq!(last_round(&addresses(found)), addresses(last));
        }
    }
}
