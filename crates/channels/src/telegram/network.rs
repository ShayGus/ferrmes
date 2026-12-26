//! Keep long polling on a separate client. A fallback address changes
//! only the TCP destination. TLS still authenticates api.telegram.org.
//! Never move a write to another path after it may have reached the bot.

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use reqwest::{
    Method, Url,
    header::{ACCEPT, ACCEPT_ENCODING, HeaderMap, HeaderValue, USER_AGENT},
};
use rustix::process::{Resource, getrlimit};
use tokio::{
    sync::RwLock,
    time::{Instant, timeout},
};

use crate::{
    Proxies,
    httpx::{Body, ClientOptions, ErrorKind, HttpClient, HttpError, Response, SizeLimit, Timeouts},
};

use super::settings::{Network, fallback_ip};

use tracing::{info, warn};
pub(super) const LOG: &str = "plugins.platforms.telegram.telegram_network";
pub(super) const HOST: &str = "api.telegram.org";
const UNSET: usize = usize::MAX;
pub(super) const SEEDS: [Ipv4Addr; 2] = [
    Ipv4Addr::new(149, 154, 166, 110),
    Ipv4Addr::new(149, 154, 167, 220),
];
const BUDGET: Duration = Duration::from_secs(15);
const AGENT: &str = "python-telegram-bot v22.8 (https://python-telegram-bot.org)";

pub(super) struct Paths {
    pools: Vec<Pool>,
    sticky: AtomicUsize,
    last_failure: std::sync::Mutex<Option<(String, String)>>,
}

struct Pool {
    options: ClientOptions,
    client: RwLock<(usize, HttpClient)>,
}

impl Pool {
    fn new(options: ClientOptions) -> Result<Self, HttpError> {
        let client = HttpClient::new(options.clone())?;
        Ok(Self {
            options,
            client: RwLock::new((0, client)),
        })
    }

    fn path(&self) -> String {
        self.options
            .resolve
            .as_ref()
            .map_or_else(|| HOST.to_owned(), |(_, ip)| ip.to_string())
    }

    async fn retire(&self, generation: usize) {
        let mut current = self.client.write().await;
        if generation == current.0
            && let Ok(next) = HttpClient::new(self.options.clone())
        {
            *current = (generation.wrapping_add(1), next);
        }
    }
}

pub(super) fn unsent(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::ConnectTimeout | ErrorKind::ConnectError | ErrorKind::PoolTimeout
    )
}

fn describe_failure(error: &HttpError) -> String {
    if error.text.is_empty() {
        format!("{}()", error.kind.as_str())
    } else if error.text.contains("://") || error.text.contains("/bot") {
        error.kind.as_str().to_owned()
    } else {
        format!(
            "{}({})",
            error.kind.as_str(),
            crate::python::str_repr(&error.text)
        )
    }
}

fn post_send(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::ReadTimeout
            | ErrorKind::ReadError
            | ErrorKind::WriteTimeout
            | ErrorKind::WriteError
            | ErrorKind::RemoteProtocolError
    )
}

fn bounded_pool(requested: usize, paths: usize) -> usize {
    getrlimit(Resource::Nofile)
        .current
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0)
        .map_or(requested, |n| {
            requested.min((n / 4 / (2 * paths.max(1))).max(4))
        })
}

fn choose_proxy(settings: &Network, proxies: Option<&Proxies>, ips: &[Ipv4Addr]) -> Option<String> {
    let explicit = settings.proxy.as_ref();
    let Some(env) = proxies else {
        return explicit.cloned();
    };
    let value = explicit
        .or(env.https.as_ref())
        .or(env.http.as_ref())
        .or(env.all.as_ref())?;
    let direct = |url: &str| Url::parse(url).is_ok_and(|url| env.is_direct(&url));
    let bypass = if let Some(base) = &settings.base {
        direct(&base.api)
    } else {
        direct("https://api.telegram.org") || ips.iter().any(|ip| direct(&format!("https://{ip}")))
    };
    if bypass {
        return None;
    }
    Some(if value.contains("://") {
        value.clone()
    } else {
        format!("http://{value}")
    })
}

async fn resolve(client: &HttpClient, url: &str, cloudflare: bool) -> Vec<Ipv4Addr> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    if cloudflare {
        headers.insert(ACCEPT, HeaderValue::from_static("application/dns-json"));
    }
    let result = async {
        let response = client
            .raw_download(url, headers, 65536)
            .await
            .map_err(|error| {
                error
                    .text
                    .replace("Response exceeds", "DoH response exceeds")
            })?;
        if !(200..300).contains(&response.status) {
            return Err(response.status_error(url));
        }
        response.json()
    }
    .await;
    let data = match result {
        Ok(value) => value,
        Err(error) => {
            tracing::debug!(target:LOG,"DoH query to {} failed: {error}",url.split('?').next().unwrap_or(url));
            return Vec::new();
        }
    };
    data["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|answer| answer["type"] == 1)
        .filter_map(|a| {
            let raw = crate::python::strip(a["data"].as_str()?);
            raw.parse::<std::net::IpAddr>().ok()?;
            fallback_ip(raw)
        })
        .collect()
}

async fn discover(
    settings: &Network,
    proxies: Option<&Proxies>,
    budget: Duration,
) -> Vec<Ipv4Addr> {
    let options = ClientOptions {
        tcp_keepalive: true,
        timeouts: Timeouts::all(Duration::from_secs(4)),
        proxies: proxies.cloned(),
        classic_key_exchange: settings.classic_key_exchange,
        ..ClientOptions::default()
    };
    let Ok(client) = HttpClient::new(options) else {
        return SEEDS.to_vec();
    };
    let queries = async {
        tokio::join!(
            timeout(Duration::from_secs(4), tokio::net::lookup_host((HOST, 443))),
            resolve(
                &client,
                "https://dns.google/resolve?name=api.telegram.org&type=A",
                false
            ),
            resolve(
                &client,
                "https://cloudflare-dns.com/dns-query?name=api.telegram.org&type=A",
                true
            ),
        )
    };
    let result = Box::pin(timeout(budget, queries)).await;
    client.close().await;
    let Ok((system, mut answers, second)) = result else {
        warn!(target:super::runtime::LOG,"[Telegram] Telegram fallback-IP discovery failed after {:.0}s; using seed IPv4 Telegram API IPs so a blackholed IPv6 hostname path cannot hang initialize() (#87015): TimeoutError",budget.as_secs_f64());
        return SEEDS.to_vec();
    };
    if !matches!(&system, Ok(Ok(_))) {
        tracing::debug!(target:LOG,"System-DNS resolution for {HOST} did not complete in time");
    }
    answers.extend(second);
    let discovered = !answers.is_empty();
    answers.extend(SEEDS);
    let mut seen = std::collections::HashSet::new();
    answers.retain(|ip| seen.insert(*ip));
    if discovered {
        tracing::debug!(target:LOG,"Discovered Telegram fallback IPs via DoH; effective fallback pool: {}",display_ips(&answers));
    } else {
        let system = match system {
            Ok(Ok(addrs)) => addrs
                .filter(std::net::SocketAddr::is_ipv4)
                .map(|a| a.ip().to_string())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        };
        info!(target:LOG,"DoH discovery yielded no usable IPs (system DNS: {}); using seed fallback IPs {}",if system.is_empty(){"unknown"}else{&system},display_ips(&SEEDS));
    }
    info!(target:super::runtime::LOG,"[Telegram] Auto-discovered Telegram fallback IPs: {}",display_ips(&answers));
    answers
}

fn display_ips(ips: &[Ipv4Addr]) -> String {
    ips.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn cap(mut ips: Vec<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut seen = std::collections::HashSet::new();
    let mut dropped = Vec::new();
    let mut regular = 0;
    ips.retain(|ip| {
        if !seen.insert(*ip) {
            return false;
        }
        if SEEDS.contains(ip) {
            return true;
        }
        regular += 1;
        if regular > 4 {
            dropped.push(*ip);
            return false;
        }
        true
    });
    if !dropped.is_empty() {
        info!(target:LOG,"[Telegram] Using the first 4 fallback IPs plus the seed IPs; ignoring {}",display_ips(&dropped));
    }
    ips
}

impl Paths {
    pub async fn pair(
        settings: &Network,
        proxies: Option<&Proxies>,
    ) -> Result<(Self, Self), HttpError> {
        let mut ips = match settings.discovery_timeout {
            None => Vec::new(),
            Some(budget) if settings.fallback_ips.is_empty() => {
                warn!(target:super::runtime::LOG,"[Telegram] Discovering Telegram API fallback IPs via DNS-over-HTTPS…");
                discover(settings, proxies, budget).await
            }
            Some(_) => settings.fallback_ips.clone(),
        };
        let proxy = choose_proxy(settings, proxies, &ips);
        if let Some(value) = &proxy {
            let safe = Url::parse(value)
                .ok()
                .filter(|url| url.has_host() && url.scheme() != "file")
                .map_or_else(
                    || "<unparseable URL redacted>".into(),
                    |url| {
                        format!(
                            "{}://{}{}",
                            url.scheme(),
                            url.host_str().unwrap_or_default(),
                            url.port().map_or_default(|p| format!(":{p}"))
                        )
                    },
                );
            info!(target:super::runtime::LOG,"[Telegram] Proxy detected; passing explicitly to HTTPXRequest: {}",crate::text::first_characters(&safe,80));
            ips.clear();
        } else if ips.is_empty() {
            info!(target:super::runtime::LOG,"[Telegram] Telegram fallback-IP transport disabled via env");
        } else {
            info!(target:super::runtime::LOG,"[Telegram] Telegram fallback IPs active: {}",display_ips(&ips));
        }
        let ips = cap(ips);
        let max_connections = bounded_pool(settings.pool_size, ips.len() + 1);
        let build = |max_idle| -> Result<Self, HttpError> {
            let pools = ips
                .iter()
                .copied()
                .map(Some)
                .chain(std::iter::once(None))
                .map(|ip| {
                    Pool::new(ClientOptions {
                        tcp_keepalive: true,
                        timeouts: settings.timeouts,
                        max_connections,
                        max_idle,
                        keep_alive: settings.keep_alive,
                        proxies: None,
                        proxy: proxy.clone(),
                        resolve: ip.map(|ip| (HOST.to_owned(), ip.into())),
                        classic_key_exchange: settings.classic_key_exchange,
                        url_policy: None,
                    })
                })
                .collect::<Result<_, _>>()?;
            Ok(Self {
                pools,
                sticky: AtomicUsize::new(UNSET),
                last_failure: std::sync::Mutex::default(),
            })
        };
        Ok((
            build(settings.max_idle)?,
            build(usize::from(!cfg!(windows)))?,
        ))
    }

    fn order(&self, url: &str) -> Vec<usize> {
        if self.pools.len() == 1 || !Url::parse(url).is_ok_and(|u| u.host_str() == Some(HOST)) {
            return vec![self.pools.len() - 1];
        }
        let sticky = self.sticky.load(Ordering::Acquire);
        let mut indices: Vec<_> = (0..self.pools.len()).collect();
        if sticky < indices.len() {
            indices[..=sticky].rotate_right(1);
        }
        indices
    }

    fn record_failure(&self, path: &str, failure: &str, unpinned: bool, literal: bool) {
        *self
            .last_failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((path.to_owned(), failure.to_owned()));
        if unpinned {
            info!(target:LOG,"[Telegram] Sticky Telegram path {path} failed; re-walking IPv4 literals before the hostname");
        }
        if literal {
            info!(target:LOG,"[Telegram] IPv4 Telegram API IP {path} failed: {failure}");
        } else {
            info!(target:LOG,"[Telegram] Dual-stack api.telegram.org path failed ({failure})");
        }
    }

    fn recovered(&self, slot: usize) {
        let pool = &self.pools[slot];
        if let Some((failed, reason)) = self
            .last_failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            info!(target:LOG,"[Telegram] Telegram API transport recovered via {} after {failed} failed: {reason}",pool.path());
        }
        if self.sticky.swap(slot, Ordering::AcqRel) != slot && pool.options.resolve.is_some() {
            info!(target:LOG,"[Telegram] Using sticky IPv4 Telegram API path {} (dual-stack hostname tried last — #87015)",pool.path());
        }
    }

    pub async fn request(
        &self,
        url: &str,
        method: Method,
        body: &(dyn Fn() -> Body + Sync),
        timeouts: Timeouts,
        limit: Option<SizeLimit>,
    ) -> Result<Response, HttpError> {
        let order = self.order(url);
        let start = Instant::now();
        let count = order.len();
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(AGENT));
        let mut failures = Vec::new();
        let mut last = None;
        for (index, slot) in order.into_iter().enumerate() {
            let mut limits = timeouts;
            if count > 1 {
                let available = BUDGET.saturating_sub(start.elapsed());
                if available.is_zero() && last.is_some() {
                    break;
                }
                let shares = u32::try_from(count - index).unwrap_or(1);
                let slice = if index == 0 {
                    available.saturating_sub(available / shares)
                } else {
                    available / shares
                };
                limits.connect = limits.connect.min(slice);
            }
            let pool = &self.pools[slot];
            let (generation, client) = pool.client.read().await.clone();
            let response = client
                .request_limited(
                    method.clone(),
                    url,
                    headers.clone(),
                    body(),
                    Some(limits),
                    limit,
                )
                .await;
            let current = pool.client.read().await;
            let error = match response {
                Ok(response) => {
                    if generation == current.0 && count > 1 {
                        self.recovered(slot);
                    }
                    return Ok(response);
                }
                Err(error) => error,
            };
            let retry = count > 1 && unsent(error.kind);
            let retire = retry || post_send(error.kind);
            let unpinned = generation == current.0
                && retire
                && self
                    .sticky
                    .compare_exchange(slot, UNSET, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok();
            drop(current);
            let path = pool.path();
            let failure = describe_failure(&error);
            if retry {
                self.record_failure(&path, &failure, unpinned, pool.options.resolve.is_some());
                failures.push(format!("{path} ({failure})"));
            }
            if retire {
                pool.retire(generation).await;
                if !retry && count > 1 {
                    info!(target:LOG,"[Telegram] Retired the {path} pool after a failure past the request write");
                }
            }
            if !retry {
                if !failures.is_empty() {
                    warn!(target:LOG,"[Telegram] Telegram API failed on {path} ({failure}) after earlier paths failed: {}",failures.join("; "));
                }
                return Err(error);
            }
            last = Some(error);
        }
        let reason = if failures.len() == count {
            "unreachable via all paths"
        } else {
            "connect budget exhausted before all paths were tried"
        };
        warn!(target:LOG,"[Telegram] Telegram API {reason}: {}",failures.join("; "));
        Err(last.unwrap_or_else(|| {
            HttpError::new(
                ErrorKind::RuntimeError,
                "All Telegram fallback IPs exhausted but no error was recorded",
            )
        }))
    }

    pub async fn renew(&self) {
        self.sticky.store(UNSET, Ordering::Release);
        futures_util::future::join_all(self.pools.iter().map(|pool| async {
            let generation = pool.client.read().await.0;
            pool.retire(generation).await;
        }))
        .await;
    }

    pub async fn close(&self) {
        futures_util::future::join_all(self.pools.iter().map(|pool| async {
            let client = pool.client.read().await.1.clone();
            client.close().await;
        }))
        .await;
    }
}

#[test]
fn hermes_fallback_diagnostics_distinguish_rejections_and_preserve_seeds() {
    use crate::testing::Log;
    Log::start();
    let ips = [
        "bad",
        "::1",
        "127.0.0.1",
        "1.1.1.1",
        "1.1.1.1",
        "2.2.2.2",
        "3.3.3.3",
        "4.4.4.4",
        "5.5.5.5",
    ]
    .into_iter()
    .filter_map(fallback_ip)
    .chain(SEEDS)
    .collect();
    assert_eq!(
        display_ips(&cap(ips)),
        "1.1.1.1, 2.2.2.2, 3.3.3.3, 4.4.4.4, 149.154.166.110, 149.154.167.220"
    );
    let logs = Log::lines();
    assert!(logs[0].ends_with("Ignoring invalid Telegram fallback IP: 'bad'"));
    assert!(logs[1].ends_with("Ignoring non-IPv4 Telegram fallback IP: ::1"));
    assert!(logs[2].ends_with("Ignoring private/internal Telegram fallback IP: 127.0.0.1"));
    assert!(logs[3].ends_with("ignoring 5.5.5.5"));
}

#[tokio::test]
async fn hermes_connect_failures_retire_each_pool_and_unpin_the_failed_path() {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let url = format!("http://{HOST}:{}", socket.local_addr().unwrap().port());
    let pools = (0..2)
        .map(|_| {
            Pool::new(ClientOptions {
                resolve: Some((HOST.into(), Ipv4Addr::LOCALHOST.into())),
                ..ClientOptions::default()
            })
            .unwrap()
        })
        .collect();
    let paths = Paths {
        pools,
        sticky: AtomicUsize::new(1),
        last_failure: std::sync::Mutex::default(),
    };
    crate::testing::Log::start();
    let result = paths
        .request(
            &url,
            Method::POST,
            &|| Body::Empty,
            Timeouts::all(Duration::from_secs(1)),
            None,
        )
        .await;
    assert!(matches!(
        result,
        Err(HttpError {
            kind: ErrorKind::ConnectError,
            ..
        })
    ));
    assert_eq!(paths.sticky.load(Ordering::Acquire), UNSET);
    for pool in &paths.pools {
        assert_eq!(pool.client.read().await.0, 1);
    }
    let logs = crate::testing::Log::lines();
    assert!(
        logs.iter()
            .any(|line| line.contains("Sticky Telegram path 127.0.0.1 failed"))
    );
    assert!(
        logs.iter()
            .any(|line| line.contains("unreachable via all paths"))
    );
    paths.close().await;
}

#[tokio::test]
async fn hermes_retires_a_generation_before_its_response_drains() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let url = format!("http://{HOST}:{}", listener.local_addr().unwrap().port());
    let paths = Paths {
        pools: vec![
            Pool::new(ClientOptions {
                resolve: Some((HOST.into(), Ipv4Addr::LOCALHOST.into())),
                ..ClientOptions::default()
            })
            .unwrap(),
        ],
        sticky: AtomicUsize::new(UNSET),
        last_failure: std::sync::Mutex::default(),
    };
    let request = paths.request(
        &url,
        Method::GET,
        &|| Body::Empty,
        Timeouts::all(Duration::from_secs(5)),
        None,
    );
    let serve = async {
        let (mut connection, _) = listener.accept().await.unwrap();
        let mut buf = [0; 4096];
        assert!(connection.read(&mut buf).await.unwrap() > 0);
        timeout(Duration::from_secs(1), paths.renew())
            .await
            .unwrap();
        assert_eq!(paths.pools[0].client.read().await.0, 1);
        connection
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .await
            .unwrap();
    };
    let (response, ()) = tokio::join!(request, serve);
    assert!(response.is_ok());
    paths.close().await;
}

#[tokio::test]
async fn hermes_doh_uses_raw_bytes_and_skips_error_bodies() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let data = br#"{"Answer":[{"type":1,"data":"invalid"},{"type":1,"data":"8.8.8.8"}]}"#;
    let mut gzip = async_compression::tokio::write::GzipEncoder::new(Vec::new());
    gzip.write_all(data).await.unwrap();
    gzip.shutdown().await.unwrap();
    let mut large = data.to_vec();
    large.resize(65537, b' ');
    let client = HttpClient::new(ClientOptions::default()).unwrap();
    for (status, encoding, bytes, valid) in [
        ("200 OK", "identity", data.to_vec(), true),
        ("200 OK", "gzip", gzip.into_inner(), false),
        ("200 OK", "identity", large, false),
        ("503 Busy", "identity", vec![], false),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/resolve", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            socket.readable().await.unwrap();
            let mut request = [0; 4096];
            let _read = socket.read(&mut request).await.unwrap();
            let size = bytes.len().max(1);
            socket.write_all(format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {size}\r\nContent-Encoding: {encoding}\r\n\r\n").as_bytes()).await.unwrap();
            if bytes.is_empty() {
                std::future::pending::<()>().await;
            }
            socket.write_all(&bytes).await.unwrap();
        });
        let answers = timeout(Duration::from_secs(2), resolve(&client, &url, false))
            .await
            .unwrap();
        server.abort();
        if valid {
            assert_eq!(answers, [Ipv4Addr::new(8, 8, 8, 8)]);
        } else {
            assert_eq!(answers, Vec::<Ipv4Addr>::new());
        }
    }
    client.close().await;
}
