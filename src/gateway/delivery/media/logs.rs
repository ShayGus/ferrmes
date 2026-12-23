//! Web addresses and paths in the log. An address can have a password or a key in it, and that never goes to the log.

use std::{net::Ipv6Addr, sync::LazyLock};

use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization as _;

use crate::gateway::{
    delivery::python_text::{len, strip},
    pattern::{Pattern, group},
    python::first_letters,
    rules::{
        Rule,
        values::{AnyText, Dict, members},
    },
};

const NOT_SHOWN: &str = "<unparseable URL redacted>";
const ENVIRONMENT: &str = "os:environ.copy()";
/// The kinds of settings about a proxy that a library here reads from the environment.
const PROXY_KINDS: [&str; 7] = ["https", "http", "all", "wss", "ws", "socks", "grpc"];

static FILE_NAME: Pattern = Pattern::new(r"[\w-]{1,40}\.[A-Za-z0-9]{1,5}", "");
static HOST: Pattern = Pattern::new(r"[\w.-]+|[0-9a-f:.]+(%[\w.-]+)?", "");
/// An address with a scheme, a host and a port and nothing more.
static ONLY_HOST: LazyLock<Pattern> = LazyLock::new(|| {
    let source =
        r"([A-Za-z][A-Za-z0-9+.-]*)://(\[[^\]]*\]|[^:/@?#\[\]]*)(?::([0-9]{1,5}))?/*".to_owned();
    Pattern::built(source, "")
});

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base_log_safety:_fit",
        &[],
        |_call, safe: String, max_len: i64| fit(&safe, max_len)
    ),
    plain!(
        "gateway.platforms.base_log_safety:safe_url_for_log",
        &[],
        |_call, url: Option<AnyText>, max_len: i64| { safe_address(&text(url), max_len) }
    ),
    plain!(
        "gateway.platforms.base_log_safety:safe_proxy_url_for_log",
        &[],
        |_call, url: Option<AnyText>, max_len: i64| { safe_proxy(&text(url), max_len) }
    ),
    plain!(
        "gateway.platforms.base_log_safety:describe_proxy_error",
        &[".exc.__class__.__name__"],
        |call, proxy_url: Option<AnyText>| {
            let proxy = text(proxy_url);
            if proxy.is_empty() || is_shown_in_full(&proxy) {
                None
            } else {
                let class: String = call.need(".exc.__class__.__name__")?;
                let most = i64::try_from(len(&proxy)).ok()?.checked_add(64)?;
                Some(format!("{class} via {}", safe_proxy(&proxy, most)))
            }
        }
    ),
    plain!(
        "gateway.platforms.base_log_safety:env_proxy_for_redaction",
        &[ENVIRONMENT],
        |call, target_urls: Value, trust_env: bool| {
            let targets = members(&target_urls)?;
            let targets = targets.iter().filter_map(Value::as_str);
            let targets: Vec<&str> = targets.filter(|url| !url.is_empty()).collect();
            let Dict(environment) = call.need(ENVIRONMENT)?;
            let environment = settings(&environment);
            trust_env
                .then(|| proxy_of(&environment, &targets))
                .flatten()
        }
    ),
    plain!(
        "gateway.platforms.base_log_safety:_no_proxy_bypasses_all",
        &[ENVIRONMENT],
        |call, values: Vec<String>, targets: Vec<String>| {
            let Dict(environment) = call.need(ENVIRONMENT)?;
            let environment = settings(&environment);
            let values: Vec<&str> = values.iter().map(String::as_str).collect();
            let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
            is_without_proxy(&environment, &values, &targets)
        }
    ),
    plain!(
        "gateway.platforms.base_log_safety:_proxy_scheme",
        &[],
        |_call, value: String| scheme_of(&value)
    ),
    plain!(
        "gateway.platforms.base_log_safety:_bypasses",
        &[],
        |_call, no_proxy: String, host: Option<String>, netloc: String| {
            bypasses(&no_proxy, host.as_deref(), &netloc)
        }
    ),
    plain!(
        "gateway.platforms.base_log_safety:_shown_in_full",
        &[],
        |_call, proxy: String| is_shown_in_full(&proxy)
    ),
    plain!(
        "gateway.platforms.base_log_safety:_log_safe_path",
        &[],
        |_call, path: AnyText| safe_path(&path.0)
    ),
];

fn text(value: Option<AnyText>) -> String {
    value.map_or_else(String::new, |AnyText(text)| text)
}

/// A path for one line of the log. The model writes the path, and it must not make a line of its own.
pub(super) fn safe_path(path: &str) -> String {
    let safe = path.chars().map(|letter| match letter {
        '\0'..='\u{1f}' | '\u{7f}' | '\u{85}' | '\u{2028}' | '\u{2029}' => '?',
        letter => letter,
    });
    safe.take(200).collect()
}

fn fit(text: &str, most: i64) -> String {
    let Ok(most) = usize::try_from(most) else {
        return String::new();
    };
    if len(text) <= most {
        text.to_owned()
    } else if most <= 3 {
        ".".repeat(most)
    } else {
        format!("{}...", first_letters(text, most - 3))
    }
}

/// The parts of a web address, as `urllib.parse.urlsplit` finds them.
pub(in crate::gateway::delivery) struct Address {
    pub(in crate::gateway::delivery) scheme: String,
    pub(in crate::gateway::delivery) place: String,
    pub(in crate::gateway::delivery) path: String,
}

impl Address {
    /// `None` when the address cannot be right.
    pub(in crate::gateway::delivery) fn parse(url: &str) -> Option<Self> {
        let url = url.trim_start_matches(|letter: char| letter <= ' ');
        let url = url.replace(['\t', '\r', '\n'], "");
        let (mut scheme, mut rest) = (String::new(), url.as_str());
        if let Some((start, end)) = url.split_once(':')
            && start.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && start
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '-' | '.'))
        {
            (scheme, rest) = (start.to_ascii_lowercase(), end);
        }
        let mut place = "";
        if let Some(after) = rest.strip_prefix("//") {
            let end = after.find(['/', '?', '#']).unwrap_or(after.len());
            (place, rest) = after.split_at(end);
        }
        let has = |bracket| place.contains(bracket);
        if has('[') != has(']') || (has('[') && !is_right_host(place)) || !is_plain(place) {
            return None;
        }
        let path = rest.split('#').next().unwrap_or_default();
        let path = path.split('?').next().unwrap_or_default();
        Some(Self {
            scheme,
            place: place.to_owned(),
            path: path.to_owned(),
        })
    }

    /// The part after the name and the password.
    fn after_user(&self) -> &str {
        after_user(&self.place)
    }

    /// The name of the computer, in small letters.
    pub(in crate::gateway::delivery) fn host(&self) -> Option<String> {
        let (host, _) = host_and_port(self.after_user());
        if host.is_empty() {
            return None;
        }
        // The zone of an address keeps its letters.
        let end = host.find('%').unwrap_or(host.len());
        Some(host[..end].to_lowercase() + &host[end..])
    }

    /// The error is a port that is no number or too big.
    fn port(&self) -> Result<Option<u16>, ()> {
        let (_, port) = host_and_port(self.after_user());
        if port.is_empty() {
            return Ok(None);
        }
        if !port.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(());
        }
        let digits = port.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        digits.parse().map(Some).map_err(drop)
    }
}

fn after_user(place: &str) -> &str {
    place.rsplit('@').next().unwrap_or_default()
}

fn host_and_port(place: &str) -> (&str, &str) {
    let (host, after) = match place.split_once('[') {
        Some((_, rest)) => {
            let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
            return (host, after.split_once(':').map_or("", |(_, port)| port));
        }
        None => place.split_once(':').unwrap_or((place, "")),
    };
    (host, after)
}

/// Whether the text in brackets is an address of the new kind (IPv6), with nothing beside it but the port.
fn is_right_host(place: &str) -> bool {
    static FUTURE: Pattern = Pattern::new(r"v[a-fA-F0-9]+\..+", "");
    let place = after_user(place);
    let host = match place.split_once('[') {
        Some((before, rest)) => {
            let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
            if !before.is_empty() || !(after.is_empty() || after.starts_with(':')) {
                return false;
            }
            host
        }
        None => place.split(':').next().unwrap_or_default(),
    };
    if host.starts_with('v') {
        return FUTURE.fits(host).is_some();
    }
    let (number, zone) = host
        .split_once('%')
        .map_or((host, None), |(host, zone)| (host, Some(zone)));
    let is_zone = zone.is_none_or(|zone| !zone.is_empty() && !zone.contains('%'));
    is_zone && number.parse::<Ipv6Addr>().is_ok()
}

/// Whether no letter changes to one of the signs that divide an address, when a program makes the letters simple.
fn is_plain(place: &str) -> bool {
    if place.is_ascii() {
        return true;
    }
    let text = place.replace(['@', ':', '#', '?'], "");
    let simple: String = text.nfkc().collect();
    simple == text || !simple.contains(['/', '?', '#', '@', ':'])
}

/// The host and the port for the log. `None` when a part of a password could be in it.
/// It is `gateway.platforms.base_log_safety:_authority_for_log` of Hermes.
fn host_for_log(raw: &str, address: &Address) -> Option<String> {
    let count = |text: &str| text.matches('@').count();
    let host = address.host()?;
    if count(raw) != count(&address.place) {
        return None;
    }
    let port = address.port().ok()?;
    HOST.fits(&host)?;
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Some(match port {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

/// A web address for the log: only the scheme, the host, the port and the name of a file.
pub(in crate::gateway::delivery) fn safe_address(url: &str, most: i64) -> String {
    if most <= 0 || url.is_empty() {
        return String::new();
    }
    let not_shown = || {
        let most = usize::try_from(most).unwrap_or_default();
        first_letters(NOT_SHOWN, most).to_owned()
    };
    let Some(address) = Address::parse(url) else {
        return not_shown();
    };
    if address.scheme == "file" && address.place.is_empty() && !url.contains('@') {
        let path = url.split('?').next().unwrap_or_default();
        return fit(path.split('#').next().unwrap_or_default(), most);
    }
    let has_place = !address.scheme.is_empty() && !address.place.is_empty();
    let Some(host) = has_place.then(|| host_for_log(url, &address)).flatten() else {
        return not_shown();
    };
    let name = address.path.rsplit('/').next().unwrap_or_default();
    let end = match address.path.as_str() {
        "" | "/" => String::new(),
        _ if FILE_NAME.fits(name).is_some() => format!("/.../{name}"),
        _ => "/...".to_owned(),
    };
    fit(&format!("{}://{host}{end}", address.scheme), most)
}

/// The address of a proxy for the log. Its path says nothing about the way, so it can only be a secret.
fn safe_proxy(url: &str, most: i64) -> String {
    if most <= 0 {
        return String::new();
    }
    let short = |text: &str| {
        let most = usize::try_from(most).unwrap_or_default();
        first_letters(text, most).to_owned()
    };
    if Address::parse(url).is_some_and(|address| address.scheme == "file") {
        return short(NOT_SHOWN);
    }
    let all = i64::try_from(len(url)).unwrap_or(i64::MAX - 64) + 64;
    let safe = safe_address(url, all);
    if safe == NOT_SHOWN {
        return short(NOT_SHOWN);
    }
    fit(safe.split("/...").next().unwrap_or_default(), most)
}

fn settings(environment: &Map<String, Value>) -> Vec<(&str, &str)> {
    let settings = environment.iter();
    settings
        .filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
        .collect()
}

/// The settings that a library can use as the proxy. The one with a secret comes first.
fn proxy_of(environment: &[(&str, &str)], targets: &[&str]) -> Option<String> {
    let is_proxy = |name: &str| {
        let name = name.to_lowercase();
        let kind = name.strip_suffix("_proxy");
        kind.is_some_and(|kind| PROXY_KINDS.contains(&kind))
    };
    let values = environment.iter().filter(|(name, _)| is_proxy(name));
    let values = values.map(|(_, value)| strip(value));
    let values: Vec<&str> = values.filter(|value| !value.is_empty()).collect();
    if !targets.is_empty() && is_without_proxy(environment, &values, targets) {
        return None;
    }
    let secret = values.iter().find(|value| !is_shown_in_full(value));
    secret.or(values.first()).map(|value| (*value).to_owned())
}

/// Whether no library can have used a proxy for these addresses.
fn is_without_proxy(environment: &[(&str, &str)], values: &[&str], targets: &[&str]) -> bool {
    let is_unclear = |value: &&str| {
        let address = with_scheme(value);
        safe_proxy(&address, 80) == NOT_SHOWN
            || (!is_shown_in_full(value) && !["http", "https"].contains(&scheme_of(value).as_str()))
    };
    if values.iter().any(is_unclear) {
        return false;
    }
    let names = ["no_proxy", "NO_PROXY"];
    let is_set = |(name, value): &(&str, &str)| names.contains(name) && !value.is_empty();
    if !environment.iter().any(is_set) {
        return false;
    }
    let hosts = targets.iter().map(|url| {
        let address = Address::parse(url)?;
        Some((address.host(), address.after_user().to_owned()))
    });
    let Some(hosts) = hosts.collect::<Option<Vec<_>>>() else {
        return false;
    };
    let mut without = environment
        .iter()
        .filter(|(name, _)| name.to_lowercase() == "no_proxy");
    without.all(|(_, value)| {
        let mut hosts = hosts.iter();
        hosts.all(|(host, place)| bypasses(value, host.as_deref(), place))
    })
}

fn with_scheme(proxy: &str) -> String {
    if proxy.contains("://") {
        proxy.to_owned()
    } else {
        format!("http://{proxy}")
    }
}

fn scheme_of(value: &str) -> String {
    let scheme = value.split_once("://");
    scheme.map_or("http".to_owned(), |(scheme, _)| scheme.to_lowercase())
}

/// Whether each library reads this setting so that it goes to the host without a proxy.
fn bypasses(without: &str, host: Option<&str>, place: &str) -> bool {
    if without == "*" {
        return true;
    }
    let Some(host) = host.filter(|host| !host.is_empty()) else {
        return false;
    };
    let all_ascii = [host, place, without].iter().all(|text| text.is_ascii());
    if without.contains('*') || !all_ascii || host.to_lowercase().contains("xn--") {
        return false;
    }
    if !(is_in_list(host, without) && is_in_list(place, without)) {
        return false;
    }
    without.split(',').any(|entry| {
        let end = entry.strip_prefix('.');
        entry == host || end.is_some_and(|end| host.ends_with(entry) && host != end)
    })
}

/// `urllib.request.proxy_bypass_environment(host, {"no": without})`.
fn is_in_list(host: &str, without: &str) -> bool {
    static PORT: Pattern = Pattern::new(r"(.*):([0-9]*)", "s");
    let host = host.to_lowercase();
    let only = match PORT.fits(&host) {
        Some(found) => group(&found, 1).map_or(host.as_str(), |only| only),
        None => &host,
    };
    let names = without.split(',').map(strip);
    names.filter(|name| !name.is_empty()).any(|name| {
        let name = name.trim_start_matches('.').to_lowercase();
        let is_below = |host: &str| host == name || host.ends_with(&format!(".{name}"));
        is_below(only) || is_below(&host)
    })
}

/// Whether the log can show all of the address of a proxy, because it has only a scheme, a host and a port.
fn is_shown_in_full(proxy: &str) -> bool {
    let proxy = with_scheme(proxy);
    let Some(found) = ONLY_HOST.fits(&proxy) else {
        return false;
    };
    let part = |number| group(&found, number).unwrap_or_default();
    let mut all = format!("{}://{}", part(1).to_lowercase(), part(2).to_lowercase());
    if let Ok(port) = part(3).parse::<u32>() {
        all = format!("{all}:{port}");
    }
    let most = i64::try_from(len(&proxy)).unwrap_or(i64::MAX - 64) + 64;
    safe_proxy(&proxy, most) == all
}
