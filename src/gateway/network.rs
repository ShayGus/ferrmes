//! Finds out if this computer can reach a model server.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use hyper_util::client::proxy::matcher::Matcher;
use reqwest::Url;
use tokio::{net::TcpStream, time::timeout};

/// The numbers are those of `agent/turn_recovery_autorecover.py` in Hermes.
const LONGEST_LOOK: Duration = Duration::from_secs(2);
const BETWEEN_CHATS: Duration = Duration::from_millis(500);
const LONGEST_LINE: Duration = Duration::from_secs(10);

pub(super) struct Network {
    /// The settings of the environment that `reqwest` uses too.
    proxies: Matcher,
    /// For each address that came back: when, and how many chats went on since then.
    lines: Mutex<HashMap<String, (Instant, u32)>>,
}

impl Network {
    pub(super) fn new() -> Self {
        Self {
            proxies: Matcher::from_env(),
            lines: Mutex::default(),
        }
    }

    /// The host and the port of the first connection on the way to the server: the server itself, or a proxy.
    pub(super) fn first_address(&self, server: &Url, uses_proxy: bool) -> Option<String> {
        let proxy = server.as_str().parse().ok().filter(|_| uses_proxy);
        let proxy = proxy.and_then(|server| self.proxies.intercept(&server));
        let proxy = proxy.and_then(|proxy| Url::parse(&proxy.uri().to_string()).ok());
        let first = proxy.as_ref().unwrap_or(server);
        Some(format!(
            "{}:{}",
            first.host_str()?,
            first.port_or_known_default().unwrap_or(1080)
        ))
    }

    /// How long this chat waits when the network came back. All chats waited for it, and they must not ask the
    /// server at the same moment.
    pub(super) fn place_in_line(&self, address: &str) -> Duration {
        let place = {
            let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
            lines.retain(|_, (began, _)| began.elapsed() <= LONGEST_LINE);
            let (_, chats) = lines
                .entry(address.to_owned())
                .or_insert_with(|| (Instant::now(), 0));
            *chats += 1;
            *chats - 1
        };
        if place == 0 {
            return Duration::ZERO;
        }
        let slots = LONGEST_LINE.div_duration_f64(BETWEEN_CHATS);
        let slot = f64::from(place) % slots + fastrand::f64();
        BETWEEN_CHATS.mul_f64(slot).min(LONGEST_LINE)
    }
}

/// Whether something takes connections there.
pub(super) async fn is_reachable(address: &str) -> bool {
    let connected = timeout(LONGEST_LOOK, TcpStream::connect(address)).await;
    matches!(connected, Ok(Ok(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_address_is_the_server_or_the_proxy() {
        let network = Network {
            proxies: Matcher::builder()
                .https("http://proxy.example:3128")
                .no("inside.example")
                .build(),
            lines: Mutex::default(),
        };
        for (server, uses_proxy, first) in [
            ("https://api.example/v1", true, "proxy.example:3128"),
            ("https://api.example/v1", false, "api.example:443"),
            ("https://inside.example/v1", true, "inside.example:443"),
            ("http://api.example/v1", true, "api.example:80"),
            ("http://[::1]:8080/v1", false, "[::1]:8080"),
        ] {
            let server = Url::parse(server).unwrap();
            let found = network.first_address(&server, uses_proxy);
            assert_eq!(found.as_deref(), Some(first), "{server}");
        }
    }

    #[test]
    fn chats_go_on_one_after_the_other() {
        let network = Network::new();
        assert_eq!(network.place_in_line("a:1"), Duration::ZERO);
        for place in 1..4 {
            let slot = network.place_in_line("a:1").as_secs_f64() / 0.5;
            assert!(
                (f64::from(place)..=f64::from(place) + 1.0).contains(&slot),
                "{slot}"
            );
        }
        assert_eq!(network.place_in_line("b:1"), Duration::ZERO);
    }
}
