//! `utils.url_safety` of Hermes: which addresses the gateway may fetch for a message, so that nobody reaches the private
//! network or the keys of a cloud computer with a link.
//!
//! The tables are the ones of `ipaddress` of Python 3.14 and of Hermes. No crate has both.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::{Arc, Mutex},
};

use ferrmes_net::{
    client::is_false_host,
    connect::{Guard, Refusal},
};
use ferrmes_objects::{Args, Error, Names, Native, Result, Val, World};
use ferrmes_stdlib::environ;
use futures_util::future::BoxFuture;
use ipnet::{IpNet, Ipv4Net, Ipv6Net};
use tokio::net::lookup_host;

use crate::{
    common::{lock, pairs, raise, text_of},
    headers::Headers,
    httpx,
    record::field,
};

const LOG: &str = "utils.url_safety";
const BLOCKED: &str = "utils.url_safety:SSRFConnectionBlocked";
const USER_AGENT: &str = "Mozilla/5.0 (compatible; HermesAgent/1.0)";
/// A server can have more addresses. All of them are checked, and so many are tried.
const MOST_ADDRESSES: usize = 8;

pub(crate) const NAMES: Names = &[
    (BLOCKED, Native::Error(&["builtins:ValueError"])),
    (
        "utils.url_safety:is_safe_url",
        Native::Function(|args, world| {
            Box::pin(async move { Ok(is_safe(&text_of(args.need(0, "url")?), world).await.into()) })
        }),
    ),
    (
        "utils.url_safety:async_is_safe_url",
        Native::Function(|args, world| {
            Box::pin(async move {
                let (url, world) = (text_of(args.need(0, "url")?), world.clone());
                Ok(world
                    .clone()
                    .later(async move { Ok(is_safe(&url, &world).await.into()) }))
            })
        }),
    ),
    (
        "utils.url_safety:create_ssrf_safe_async_client",
        Native::Function(|args, world| Box::pin(async move { client(args, world, true) })),
    ),
    (
        "utils.url_safety:create_ssrf_safe_client",
        Native::Function(|args, world| Box::pin(async move { client(args, world, false) })),
    ),
    (
        "utils.url_safety:redirect_target_from_response",
        Native::Function(|args, world| Box::pin(redirect_target(args, world))),
    ),
];

const fn v4(a: u8, b: u8, c: u8, d: u8, length: u8) -> Ipv4Net {
    Ipv4Net::new_assert(Ipv4Addr::new(a, b, c, d), length)
}

const fn v6(first: [u16; 4], length: u8) -> Ipv6Net {
    let [a, b, c, d] = first;
    Ipv6Net::new_assert(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0), length)
}

const LINK_LOCAL: Ipv4Net = v4(169, 254, 0, 0, 16);
/// Networks of companies and of Tailscale (RFC 6598).
const SHARED: Ipv4Net = v4(100, 64, 0, 0, 10);

/// Where `is_private`, `is_loopback`, `is_link_local`, `is_reserved`, `is_multicast` or `is_unspecified` is true, and
/// [`SHARED`].
const PRIVATE_4: [Ipv4Net; 14] = [
    v4(0, 0, 0, 0, 8),
    v4(10, 0, 0, 0, 8),
    v4(127, 0, 0, 0, 8),
    LINK_LOCAL,
    v4(172, 16, 0, 0, 12),
    v4(192, 0, 0, 0, 24),
    v4(192, 0, 2, 0, 24),
    v4(192, 168, 0, 0, 16),
    v4(198, 18, 0, 0, 15),
    v4(198, 51, 100, 0, 24),
    v4(203, 0, 113, 0, 24),
    v4(224, 0, 0, 0, 4),
    v4(240, 0, 0, 0, 4),
    SHARED,
];
const PUBLIC_4: [Ipv4Addr; 2] = [Ipv4Addr::new(192, 0, 0, 9), Ipv4Addr::new(192, 0, 0, 10)];

/// All public addresses of version 6 are in this network.
const PUBLIC_6: Ipv6Net = v6([0x2000, 0, 0, 0], 3);
/// The private networks in [`PUBLIC_6`].
const PRIVATE_6: [Ipv6Net; 4] = [
    v6([0x2001, 0, 0, 0], 23),
    v6([0x2001, 0xdb8, 0, 0], 32),
    v6([0x2002, 0, 0, 0], 16),
    v6([0x3fff, 0, 0, 0], 20),
];
/// The public networks in [`PRIVATE_6`].
const EXCEPT_6: [Ipv6Net; 5] = [
    Ipv6Net::new_assert(Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, 1), 128),
    Ipv6Net::new_assert(Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, 2), 128),
    v6([0x2001, 3, 0, 0], 32),
    v6([0x2001, 4, 0x112, 0], 48),
    v6([0x2001, 0x30, 0, 0], 28),
];

/// The address of version 4 is in the last 32 bits: "IPv4-translated" and NAT64.
const TRANSLATED: Ipv6Net = Ipv6Net::new_assert(Ipv6Addr::new(0, 0, 0, 0, 0xffff, 0, 0, 0), 96);
const NAT64: Ipv6Net = v6([0x64, 0xff9b, 0, 0], 96);
const COMPATIBLE: Ipv6Net = v6([0, 0, 0, 0], 96);
const LOCAL_NAT64: Ipv6Net = v6([0x64, 0xff9b, 1, 0], 48);
const LOCAL_NAT64_LENGTHS: [u32; 3] = [48, 56, 64];
const SIX_TO_FOUR: Ipv6Net = v6([0x2002, 0, 0, 0], 16);
const TEREDO: Ipv6Net = v6([0x2001, 0, 0, 0], 32);

/// The computers of a cloud that give out its keys.
const KEYS_4: [Ipv4Addr; 1] = [Ipv4Addr::new(100, 100, 100, 200)];
const KEYS_6: [Ipv6Addr; 1] = [Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254)];
const KEY_HOSTS: [&str; 2] = ["metadata.google.internal", "metadata.goog"];
/// The files of QQ. Behind some proxies this name has a private address.
const TRUSTED_HOST: &str = "multimedia.nt.qq.com.cn";

/// A setting can never declare one of these as addresses of a local proxy.
const NEVER_A_PROXY: [IpNet; 11] = [
    IpNet::V4(v4(0, 0, 0, 0, 32)),
    IpNet::V4(v4(127, 0, 0, 0, 8)),
    IpNet::V4(v4(10, 0, 0, 0, 8)),
    IpNet::V4(v4(172, 16, 0, 0, 12)),
    IpNet::V4(v4(192, 168, 0, 0, 16)),
    IpNet::V4(LINK_LOCAL),
    IpNet::V4(SHARED),
    IpNet::V6(v6([0, 0, 0, 0], 128)),
    IpNet::V6(Ipv6Net::new_assert(Ipv6Addr::LOCALHOST, 128)),
    IpNet::V6(v6([0xfc00, 0, 0, 0], 7)),
    IpNet::V6(v6([0xfe80, 0, 0, 0], 10)),
];

/// The last 32 bits.
fn low(bits: u128) -> Ipv4Addr {
    let [.., a, b, c, d] = bits.to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

/// The address of version 4 that an address of version 6 stands for.
fn inner(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(ip) if TRANSLATED.contains(&ip) || NAT64.contains(&ip) => {
            low(ip.to_bits()).into()
        }
        ip => ip,
    }
}

/// The address, and each address of version 4 that a packet to it can reach.
fn readings(ip: IpAddr) -> Vec<IpAddr> {
    let ip = inner(ip);
    let mut all = vec![ip];
    if let IpAddr::V6(ip) = ip {
        let bits = ip.to_bits();
        if SIX_TO_FOUR.contains(&ip) {
            all.push(low(bits >> 80).into());
        }
        if TEREDO.contains(&ip) {
            all.extend([low(bits >> 64), low(!bits)].map(IpAddr::from));
        }
        if COMPATIBLE.contains(&ip) || LOCAL_NAT64.contains(&ip) {
            all.push(low(bits).into());
        }
        if LOCAL_NAT64.contains(&ip) {
            // RFC 6052: the bits 64 to 71 are empty.
            let bits = (bits >> 64) << 56 | (bits & ((1 << 56) - 1));
            all.extend(LOCAL_NAT64_LENGTHS.map(|length| IpAddr::from(low(bits >> (88 - length)))));
        }
    }
    all
}

/// This address gives out keys of a cloud. No setting opens it.
fn has_keys(ip: IpAddr) -> bool {
    readings(ip).into_iter().any(|ip| match ip {
        IpAddr::V4(ip) => LINK_LOCAL.contains(&ip) || KEYS_4.contains(&ip),
        IpAddr::V6(ip) => KEYS_6.contains(&ip),
    })
}

fn is_private(ip: IpAddr) -> bool {
    match inner(ip) {
        IpAddr::V4(ip) => PRIVATE_4.iter().any(|net| net.contains(&ip)) && !PUBLIC_4.contains(&ip),
        IpAddr::V6(ip) => {
            let is_in = |nets: &[Ipv6Net]| nets.iter().any(|net| net.contains(&ip));
            !PUBLIC_6.contains(&ip) || is_in(&PRIVATE_6) && !is_in(&EXCEPT_6)
        }
    }
}

/// A local proxy that answers the questions for names with addresses of its own (`security.fake_ip_ranges`).
fn is_of_proxy(ip: IpAddr, ranges: &[IpNet]) -> bool {
    let inside = inner(ip);
    let is_nat64 = matches!(ip, IpAddr::V6(ip) if NAT64.contains(&ip));
    let counts_itself = is_nat64 && !NEVER_A_PROXY.iter().any(|net| net.contains(&inside));
    let ips = [Some(inside), counts_itself.then_some(ip)];
    ips.into_iter()
        .flatten()
        .any(|ip| ranges.iter().any(|net| net.contains(&ip)))
}

/// Why nobody may go to this address.
pub(crate) fn refusal(ip: IpAddr, allows_private: bool, ranges: &[IpNet]) -> Option<&'static str> {
    if has_keys(ip) {
        Some("cloud metadata address")
    } else if !allows_private && is_private(ip) && !is_of_proxy(ip, ranges) {
        Some("private/internal address")
    } else {
        None
    }
}

async fn ask(world: &World, name: &str, args: Args) -> Result {
    world.call(&world.name(name)?, "__call__", args).await
}

/// The settings of the person: may a link go to the private network, and which addresses belong to a local proxy.
#[derive(Clone, Default)]
struct Settings {
    allows_private: bool,
    ranges: Arc<[IpNet]>,
}

/// The settings of a gateway with one profile. They count until it ends.
static KEPT: Mutex<Option<Settings>> = Mutex::new(None);

impl Settings {
    async fn read(world: &World) -> Result<Self> {
        let own_home = "hermes_constants:get_hermes_home_override";
        if !ask(world, own_home, Args::default()).await?.is_none() {
            return Self::of_file(world).await;
        }
        if let Some(settings) = &*lock(&KEPT) {
            return Ok(settings.clone());
        }
        let settings = Self::of_file(world).await?;
        *lock(&KEPT) = Some(settings.clone());
        Ok(settings)
    }

    async fn of_file(world: &World) -> Result<Self> {
        let of_admin = |settings: Val| {
            let name = "hermes_cli.managed_scope:apply_managed_overlay";
            ask(world, name, Args::new([settings]))
        };
        let empty = Val::from_json(serde_json::json!({}));
        let pinned = of_admin(empty).await?;
        let file = ask(world, "hermes_cli.config:read_raw_config", Args::default()).await;
        let variable = environ::get("HERMES_ALLOW_PRIVATE_URLS").unwrap_or_default();
        let variable = variable.trim().to_lowercase();
        let allows_private = match (choices(&pinned).next(), &*variable) {
            // The administrator wins over the person, and the environment over the file.
            (Some(choice), _) => is_yes(&choice),
            (None, "true" | "1" | "yes") => true,
            (None, "false" | "0" | "no") => false,
            _ => file
                .as_ref()
                .is_ok_and(|file| choices(file).any(|choice| is_yes(&choice))),
        };
        let all = match file {
            Ok(file) => of_admin(file).await.unwrap_or_default(),
            Err(_) => Val::None,
        };
        let ranges = match item(&item(&all, "security"), "fake_ip_ranges") {
            text @ Val::Text(_) => networks(&[text]),
            Val::List(texts) => networks(&texts.items()),
            Val::Tuple(texts) => networks(&texts),
            _ => Vec::new(),
        };
        Ok(Self {
            allows_private,
            ranges: ranges.into(),
        })
    }
}

fn item(settings: &Val, name: &str) -> Val {
    match settings {
        Val::Dict(settings) => settings.get(name).unwrap_or_default(),
        _ => Val::None,
    }
}

/// The new name of the setting, and then the old one.
fn choices(settings: &Val) -> impl Iterator<Item = Val> {
    let choice = |part| item(&item(settings, part), "allow_private_urls");
    ["security", "browser"]
        .map(choice)
        .into_iter()
        .filter(|choice| !choice.is_none())
}

/// `utils.is_truthy_value`
fn is_yes(value: &Val) -> bool {
    match value.text() {
        Some(text) => matches!(
            text.trim().to_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        None => value.is_true(),
    }
}

fn networks(texts: &[Val]) -> Vec<IpNet> {
    let read = |text: &Val| {
        let shown = text.repr();
        let Some(net) = network(text.to_text().trim()) else {
            tracing::warn!(target: LOG, "Ignoring unparseable security.fake_ip_ranges entry: {shown}");
            return None;
        };
        let mut never = NEVER_A_PROXY.iter();
        if let Some(other) = never.find(|other| other.contains(&net) || net.contains(*other)) {
            tracing::warn!(
                target: LOG,
                "Ignoring security.fake_ip_ranges entry {shown}: it overlaps {other}, which stays blocked"
            );
            return None;
        }
        Some(net)
    };
    texts.iter().filter_map(read).collect()
}

/// `ipaddress.ip_network(text, strict=False)`
fn network(text: &str) -> Option<IpNet> {
    let Some((ip, length)) = text.split_once('/') else {
        return Some(IpNet::from(text.parse::<IpAddr>().ok()?));
    };
    let ip: IpAddr = ip.parse().ok()?;
    let length = match length.parse() {
        Ok(length) => length,
        Err(_) => ipnet::ip_mask_to_prefix(length.parse().ok()?).ok()?,
    };
    IpNet::new(ip, length).ok()
}

/// `is_safe_url`
async fn is_safe(url: &str, world: &World) -> bool {
    match check(url, world).await {
        Ok(()) => true,
        Err(why) => {
            tracing::warn!(target: LOG, "Blocked request {why}");
            false
        }
    }
}

async fn check(url: &str, world: &World) -> std::result::Result<(), String> {
    let fault = |error: Error| {
        let error = Val::from(error).to_text();
        format!("— URL safety check error for {url}: {error}")
    };
    let split = |url: String| async move {
        ask(world, "urllib.parse:urlsplit", Args::new([url.into()])).await
    };
    let scheme = field(&split(url.to_owned()).await.map_err(fault)?, "scheme").to_text();
    if !matches!(scheme.as_str(), "http" | "https") {
        let scheme = if scheme.is_empty() {
            "<empty>"
        } else {
            &scheme
        };
        return Err(format!("— unsupported URL scheme: {scheme}"));
    }
    // `str.strip` of Hermes for the edges, without the other control characters.
    let clean = url.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let parts = split(clean.to_owned()).await.map_err(fault)?;
    if let Some(why) = ambiguity(clean, &parts, world).await {
        return Err(format!("— ambiguous URL authority: {why}"));
    }
    let host = field(&parts, "hostname").text().map_or_default(ascii_host);
    if host.is_empty() {
        return Err("— no host".to_owned());
    }
    if KEY_HOSTS.contains(&host.as_str()) {
        return Err(format!("to internal hostname: {host}"));
    }
    if is_false_host(&host) {
        return Ok(());
    }
    let settings = Settings::read(world).await.map_err(fault)?;
    let allows_private = settings.allows_private || scheme == "https" && host == TRUSTED_HOST;
    let Some(found) = addresses(&host, 0).await.map_err(fault)? else {
        // Behind a proxy a name can be unknown here. The proxy finds it.
        if host.parse::<IpAddr>().is_err() && has_proxy() {
            tracing::debug!(
                target: LOG,
                "DNS resolution failed for {host} — proxy configured, allowing through for proxy-side resolution"
            );
            return Ok(());
        }
        return Err(format!("— DNS resolution failed for: {host}"));
    };
    for ip in found {
        if let Some(why) = refusal(ip, allows_private, &settings.ranges) {
            return Err(format!("to {why}: {host} -> {ip}"));
        }
    }
    Ok(())
}

fn has_proxy() -> bool {
    let names = ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"];
    let is_set = |name: &str| environ::get(name).is_some_and(|value| !value.is_empty());
    names
        .iter()
        .any(|name| is_set(name) || is_set(&name.to_lowercase()))
}

/// `socket.getaddrinfo`. `None` says that the name server does not know the host.
async fn addresses(host: &str, port: u16) -> Result<Option<Vec<IpAddr>>> {
    // Python stops at such a name before it asks the name server.
    let mut labels = host.split('.').rev();
    let last = labels.next().unwrap_or_default();
    if last.len() > 63 || labels.any(|label| !(1..64).contains(&label.len())) {
        let text = "encoding with 'idna' codec failed (UnicodeError: label empty or too long)";
        return Err(raise("builtins:UnicodeError", text));
    }
    let found = lookup_host((host, port)).await.ok();
    Ok(found.map(|found| found.map(|address| address.ip()).collect()))
}

/// The host as a browser would read it: in the letters of the name server, without the dot at the end.
fn ascii_host(host: &str) -> String {
    let ascii = if host.is_ascii() {
        host.to_owned()
    } else {
        // These are the other dots that a name can have.
        let dots = |host: &str| host.replace(['。', '．', '｡'], ".");
        idna::domain_to_ascii(host).unwrap_or_else(|_| dots(host))
    };
    let ascii = ascii.trim().to_lowercase();
    ascii.trim_end_matches('.').to_owned()
}

/// Why another program could read another host in this address than Python does.
async fn ambiguity(url: &str, parts: &Val, world: &World) -> Option<&'static str> {
    if url.contains(|letter: char| letter.is_ascii_control()) {
        return Some("control character in URL");
    }
    let netloc = field(parts, "netloc").to_text();
    let host = netloc.rsplit('@').next().unwrap_or_default();
    let rules = [
        (netloc.is_empty(), "authority not introduced by //"),
        (netloc.contains('\\'), "backslash in authority"),
        (netloc.contains('@'), "userinfo in authority"),
        (host.contains('%'), "percent-encoding in host"),
        (host.contains(char::is_whitespace), "whitespace in host"),
        (world.get(parts, "port").await.is_err(), "invalid port"),
    ];
    let mut broken = rules.into_iter().filter(|(is_broken, _)| *is_broken);
    broken.next().map(|(_, why)| why)
}

/// A client that checks the address again when it connects. The name server can give another one the second time.
fn client(mut args: Args, world: &World, is_async: bool) -> Result {
    let is_public_only = |(name, value): &(String, Val)| name == "public_only" && value.is_true();
    let public_only = args.named.iter().any(is_public_only);
    args.named.retain(|(name, _)| name != "public_only");
    let headers = args.named("headers").map_or_default(pairs);
    let headers = Headers::new(httpx::HEADERS, headers);
    headers.put_if_new("User-Agent", USER_AGENT);
    args.named.retain(|(name, _)| name != "headers");
    args.named
        .push(("headers".to_owned(), Val::object(headers)));
    let guard = SafeNetwork {
        world: world.clone(),
        public_only,
    };
    httpx::guarded_client(&args, world, is_async, Arc::new(guard))
}

struct SafeNetwork {
    world: World,
    /// The settings of the person do not count.
    public_only: bool,
}

impl SafeNetwork {
    async fn check(&self, scheme: &str, host: &str, port: u16) -> Result<Vec<IpAddr>> {
        let blocked = |text: String| Err(raise(BLOCKED, &text));
        let host = host.trim().to_lowercase();
        let host = host.trim_end_matches('.');
        if host.is_empty() {
            return blocked("Blocked request with empty hostname".to_owned());
        }
        if KEY_HOSTS.contains(&host) {
            return blocked(format!("Blocked request to internal hostname: {host}"));
        }
        let settings = Settings::read(&self.world).await?;
        let is_trusted = scheme == "https" && host == TRUSTED_HOST;
        let allows_private = !self.public_only && (settings.allows_private || is_trusted);
        let Some(found) = addresses(host, port).await? else {
            return blocked(format!(
                "Blocked request - DNS resolution failed for: {host}"
            ));
        };
        let mut safe = Vec::new();
        for ip in found {
            if self.public_only && readings(ip).into_iter().any(is_private) {
                return blocked("File transfers require public addresses".to_owned());
            }
            if let Some(why) = refusal(ip, allows_private, &settings.ranges) {
                return blocked(format!(
                    "Blocked request to {why} during connect: {host} -> {ip}"
                ));
            }
            if !safe.contains(&ip) && safe.len() < MOST_ADDRESSES {
                safe.push(ip);
            }
        }
        if safe.is_empty() {
            return blocked(format!(
                "Blocked request - DNS returned no results for: {host}"
            ));
        }
        Ok(safe)
    }
}

impl Guard for SafeNetwork {
    fn addresses<'a>(
        &'a self,
        scheme: &'a str,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, std::result::Result<Vec<IpAddr>, Refusal>> {
        Box::pin(async move { Ok(self.check(scheme, host, port).await?) })
    }
}

/// Where a redirect goes, for a hook that sees the answer before the client follows it.
async fn redirect_target(args: Args, world: &World) -> Result {
    let response = args.need(0, "response")?;
    if !field(response, "is_redirect").is_true() {
        return Ok(Val::None);
    }
    let headers = field(response, "headers");
    let place = world
        .call(&headers, "get", Args::new(["location".into()]))
        .await?;
    if place.is_true() {
        let url = field(response, "url").to_text();
        let args = Args::new([url.into(), place.to_text().into()]);
        return ask(world, "urllib.parse:urljoin", args).await;
    }
    let next = field(response, "next_request");
    Ok(match next {
        Val::None => Val::None,
        next => field(&next, "url").to_text().into(),
    })
}
