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

    /// The writer waits until all concurrent readers are finished. A
    /// second failure from a retiring pool cannot retire the replacement.
    async fn retire(&self, generation: usize) {
        let previous = {
            let mut current = self.client.write().await;
            if generation != current.0 {
                return;
            }
            let Ok(next) = HttpClient::new(self.options.clone()) else {
                return;
            };
            current.0 = current.0.wrapping_add(1);
            std::mem::replace(&mut current.1, next)
        };
        previous.close().await;
    }
}

pub(super) fn unsent(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::ConnectTimeout | ErrorKind::ConnectError | ErrorKind::PoolTimeout
    )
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
    let request = client.request_limited(
        Method::GET,
        url,
        headers,
        Body::Empty,
        None,
        Some(SizeLimit {
            media: "DNS",
            bytes: 65536,
        }),
    );
    let Ok(response) = request.await else {
        return Vec::new();
    };
    if !(200..300).contains(&response.status) {
        return Vec::new();
    }
    let Ok(data) = response.json() else {
        return Vec::new();
    };
    data["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|answer| answer["type"] == 1)
        .filter_map(|a| fallback_ip(a["data"].as_str()?))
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
    let mut answers = Vec::new();
    if let Ok((first, second)) = Box::pin(timeout(budget, queries)).await {
        answers.extend(first);
        answers.extend(second);
    }
    client.close().await;
    answers.extend(SEEDS);
    answers
}

fn cap(ips: Vec<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut result = Vec::new();
    let mut regular = 0;
    for ip in ips {
        if result.contains(&ip) {
            continue;
        }
        if !SEEDS.contains(&ip) {
            if regular == 4 {
                continue;
            }
            regular += 1;
        }
        result.push(ip);
    }
    result
}

impl Paths {
    pub async fn pair(
        settings: &Network,
        proxies: Option<&Proxies>,
    ) -> Result<(Self, Self), HttpError> {
        let mut ips = match settings.discovery_timeout {
            None => Vec::new(),
            Some(budget) if settings.fallback_ips.is_empty() => {
                discover(settings, proxies, budget).await
            }
            Some(_) => settings.fallback_ips.clone(),
        };
        let proxy = choose_proxy(settings, proxies, &ips);
        if proxy.is_some() {
            ips.clear();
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
        for (index, slot) in order.into_iter().enumerate() {
            let mut limits = timeouts;
            if count > 1 {
                let available = BUDGET.saturating_sub(start.elapsed());
                if available.is_zero() {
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
            let current = pool.client.read().await;
            let generation = current.0;
            let response = current
                .1
                .request_limited(
                    method.clone(),
                    url,
                    headers.clone(),
                    body(),
                    Some(limits),
                    limit,
                )
                .await;
            drop(current);
            match response {
                Ok(response) => {
                    if count > 1 {
                        self.sticky.store(slot, Ordering::Release);
                    }
                    return Ok(response);
                }
                Err(error) => {
                    if post_send(error.kind) || unsent(error.kind) {
                        self.sticky
                            .compare_exchange(slot, UNSET, Ordering::AcqRel, Ordering::Relaxed)
                            .ok();
                    }
                    if post_send(error.kind) {
                        pool.retire(generation).await;
                    }
                    if !unsent(error.kind) || index + 1 == count {
                        return Err(error);
                    }
                }
            }
        }
        Err(HttpError::new(ErrorKind::ConnectTimeout, ""))
    }

    /// Retire just the pools involved in a reconnect. Readers finish
    /// before their generation's client is replaced.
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
