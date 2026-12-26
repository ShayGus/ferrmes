//! Check the submitted address, each redirect and all the DNS answers used
//! to open a direct connection. Ported from Hermes v1.0.8 `utils/url_safety.py`.
//! See test-kit/HERMES-LICENSE.
mod address;
#[cfg(test)]
mod tests;
use crate::{
    Proxies,
    url::{SplitUrl, url_for_log},
    web_client::names,
};
use ipnet::IpNet;
use reqwest::Url;
use serde_json::Value;
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, OnceLock},
};
use tracing::{debug, warn};

const LOG: &str = "utils.url_safety";
const MAX_ADDRESSES: usize = 8;

/// Hermes uses the resolver's spelling in its diagnostics. IPv4-mapped
/// IPv6 addresses in particular have several equivalent presentations.
struct DnsAnswer {
    ip: IpAddr,
    text: String,
}

async fn resolve(name: &str) -> io::Result<Vec<DnsAnswer>> {
    Ok(names::look_up(name)
        .await?
        .into_iter()
        .map(|addr| {
            let ip = addr.ip();
            DnsAnswer {
                ip,
                text: ip.to_string(),
            }
        })
        .collect())
}

#[derive(Default)]
struct Declared {
    entries: Vec<String>,
    ranges: OnceLock<Vec<IpNet>>,
}

/// URL policy for one profile. The default permits public destinations.
#[derive(Clone, Default)]
pub struct UrlPolicy {
    allow_private: bool,
    declared: Arc<Declared>,
}

fn truth(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::Bool(v) => *v,
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn toggle(profile: &Value) -> impl Iterator<Item = bool> + '_ {
    ["security", "browser"].into_iter().filter_map(|key| {
        let value = &profile[key]["allow_private_urls"];
        (!value.is_null()).then(|| truth(value))
    })
}

impl UrlPolicy {
    /// Read the profile and managed settings separately. A managed value
    /// overrides the environment, which takes precedence over the profile.
    #[must_use]
    pub fn read(profile: &Value, managed: &Value, variable: Option<&str>) -> Self {
        let allow_private = toggle(managed).next().unwrap_or_else(|| {
            match variable
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "yes" | "1" | "true" => true,
                "no" | "0" | "false" => false,
                _ => toggle(profile).any(|enabled| enabled),
            }
        });
        let declarations = managed["security"]
            .get("fake_ip_ranges")
            .unwrap_or(&profile["security"]["fake_ip_ranges"]);
        let entries = match declarations {
            Value::String(text) => vec![text.clone()],
            Value::Array(values) => values
                .iter()
                .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        Self {
            allow_private,
            declared: Arc::new(Declared {
                entries,
                ranges: OnceLock::new(),
            }),
        }
    }
    fn block(&self, ip: IpAddr, allow_private: bool) -> Option<&'static str> {
        address::reason(ip, allow_private, || {
            self.declared.ranges.get_or_init(|| {
                self.declared
                    .entries
                    .iter()
                    .filter_map(|value| address::range(value))
                    .collect()
            })
        })
    }

    pub(crate) async fn permits(&self, raw: &str, proxies: Option<&Proxies>) -> bool {
        let proxy = proxies
            .is_some_and(|vars| vars.http.is_some() || vars.https.is_some() || vars.all.is_some());
        self.check(raw, proxy, |name| async move { resolve(&name).await })
            .await
    }

    async fn check<F: Future<Output = io::Result<Vec<DnsAnswer>>>>(
        &self,
        raw: &str,
        proxy: bool,
        lookup: impl FnOnce(String) -> F,
    ) -> bool {
        let Some((scheme, host)) = target(raw) else {
            return false;
        };
        let trusted = trusted(&scheme, &host);
        let Ok(addrs) = lookup(host.clone()).await else {
            if proxy && host.parse::<IpAddr>().is_err() {
                debug!(target:LOG,"DNS resolution failed for {host} — proxy configured, allowing through for proxy-side resolution");
                return true;
            }
            warn!(target:LOG,"Blocked request — DNS resolution failed for: {host}");
            return false;
        };
        for DnsAnswer { ip, text } in addrs {
            if let Some(reason) = self.block(ip, self.allow_private || trusted) {
                warn!(target:LOG,"Blocked request to {reason}: {host} -> {text}");
                return false;
            }
        }
        if self.allow_private {
            debug!(target:LOG,"Allowing private/internal resolution (security.allow_private_urls=true): {host}");
        } else if trusted {
            debug!(target:LOG,"Allowing trusted hostname despite private/internal resolution: {host}");
        }
        true
    }

    pub(crate) async fn addresses(&self, url: &Url) -> Result<Vec<SocketAddr>, String> {
        let host = normalized(url.host_str().unwrap_or_default().trim_matches(['[', ']']));
        let port = url
            .port_or_known_default()
            .ok_or("Blocked request with empty hostname")?;
        check_name(&host)?;
        let answers = resolve(&host).await;
        self.validated(&host, port, url.scheme(), answers)
    }

    fn validated(
        &self,
        name: &str,
        port: u16,
        scheme: &str,
        answers: io::Result<Vec<DnsAnswer>>,
    ) -> Result<Vec<SocketAddr>, String> {
        let host = normalized(name);
        check_name(&host)?;
        let allow_private = self.allow_private || trusted(scheme, &host);
        let mut safe = Vec::new();
        for DnsAnswer { ip, text } in
            answers.map_err(|_| format!("Blocked request - DNS resolution failed for: {host}"))?
        {
            if let Some(reason) = self.block(ip, allow_private) {
                return Err(format!(
                    "Blocked request to {reason} during connect: {host} -> {text}"
                ));
            }
            let address = SocketAddr::new(ip, port);
            if safe.len() < MAX_ADDRESSES && !safe.contains(&address) {
                safe.push(address);
            }
        }
        if safe.is_empty() {
            return Err(format!(
                "Blocked request - DNS returned no results for: {host}"
            ));
        }
        Ok(safe)
    }
}

fn trusted(scheme: &str, name: &str) -> bool {
    scheme == "https" && name == "multimedia.nt.qq.com.cn"
}
fn check_name(host: &str) -> Result<(), String> {
    match host {
        "" => Err("Blocked request with empty hostname".to_owned()),
        "metadata.google.internal" | "metadata.goog" => {
            Err(format!("Blocked request to internal hostname: {host}"))
        }
        _ => Ok(()),
    }
}
fn normalized(name: &str) -> String {
    name.trim().trim_end_matches('.').to_lowercase()
}

fn ambiguity(raw: &str, parsed: &SplitUrl) -> Option<&'static str> {
    let authority = &parsed.authority;
    if raw.chars().any(|ch| ch.is_ascii_control()) {
        Some("control character in URL")
    } else if authority.is_empty() {
        Some("authority not introduced by //")
    } else if authority.contains('\\') {
        Some("backslash in authority")
    } else if authority.contains('@') {
        Some("userinfo in authority")
    } else if authority.contains('%') {
        Some("percent-encoding in host")
    } else if authority.chars().any(crate::python::is_whitespace) {
        Some("whitespace in host")
    } else if parsed.port().is_err() {
        Some("invalid port")
    } else {
        None
    }
}

fn target(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim_matches(|ch: char| ch.is_ascii_whitespace() || ch == '\u{b}');
    let parsed = match SplitUrl::new(raw) {
        Ok(url) => url,
        Err(error) => {
            warn!(target:LOG,"Blocked request — URL safety check error for {raw}: {error}");
            return None;
        }
    };
    if !matches!(parsed.scheme.as_str(), "http" | "https") {
        let scheme = if parsed.scheme.is_empty() {
            "<empty>"
        } else {
            &parsed.scheme
        };
        warn!(target:LOG,"Blocked request — unsupported URL scheme: {scheme}");
        return None;
    }
    if let Some(reason) = ambiguity(raw, &parsed) {
        warn!(target:LOG,"Blocked request — ambiguous URL authority: {reason}");
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let host = normalized(url.host_str()?.trim_matches(['[', ']']));
    if let Err(reason) = check_name(&host) {
        warn!(target:LOG,"{reason}");
        return None;
    }
    Some((parsed.scheme, host))
}

pub(crate) fn safe_url_for_log(url: &str) -> String {
    url_for_log(url, 80)
}
