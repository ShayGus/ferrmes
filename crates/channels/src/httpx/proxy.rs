//! Proxy selection used by httpx. SMS follows the separate aiohttp rules in proxies.rs.

use std::net::IpAddr;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use percent_encoding::percent_decode_str;
use reqwest::{Url, header::HeaderValue};

use super::{ErrorKind, HttpError};
use crate::{
    Proxies,
    url::{SplitUrl, UrlError},
};

#[derive(Default)]
pub(super) struct Routes {
    http: Option<Url>,
    https: Option<Url>,
    all: Option<Url>,
    direct: Vec<Pattern>,
}

struct Pattern {
    scheme: Option<String>,
    host: String,
    port: Option<u16>,
    subdomains: bool,
    exact: bool,
}

impl Routes {
    pub(super) fn new(
        variables: Option<Proxies>,
        explicit: Option<&str>,
    ) -> Result<Self, HttpError> {
        if let Some(url) = explicit {
            return Ok(Self {
                all: Some(proxy(url)?),
                ..Self::default()
            });
        }
        let Some(variables) = variables else {
            return Ok(Self::default());
        };
        let exceptions = variables.no.as_deref().unwrap_or_default();
        let hosts = exceptions
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty());
        if hosts.clone().any(|host| host == "*") {
            return Ok(Self::default());
        }
        let supplied = |text: Option<String>| {
            text.map(|s| {
                if s.contains("://") {
                    proxy(&s)
                } else {
                    proxy(&format!("http://{s}"))
                }
            })
            .transpose()
        };
        Ok(Self {
            http: supplied(variables.http)?,
            https: supplied(variables.https)?,
            all: supplied(variables.all)?,
            direct: hosts.map(Pattern::new).collect::<Result<_, _>>()?,
        })
    }

    pub(super) fn for_url(&self, url: &Url) -> Option<&Url> {
        if self.direct.iter().any(|rule| rule.matches(url)) {
            return None;
        }
        let selected = match url.scheme() {
            "http" => self.http.as_ref(),
            "https" => self.https.as_ref(),
            _ => None,
        };
        selected.or(self.all.as_ref())
    }
}

fn invalid(error: UrlError) -> HttpError {
    let message = match error {
        UrlError::PortText(port) => format!("Invalid port: '{port}'"),
        other => other.to_string(),
    };
    HttpError::new(ErrorKind::InvalidUrl, message)
}

fn proxy(text: &str) -> Result<Url, HttpError> {
    let parts = SplitUrl::new(text).map_err(invalid)?;
    parts.port().map_err(invalid)?;
    if !matches!(&*parts.scheme, "http" | "https" | "socks5" | "socks5h") {
        let host = parts.authority.rsplit('@').next().unwrap_or_default();
        return Err(HttpError::new(
            ErrorKind::InvalidUrl,
            format!(
                "Unknown scheme for proxy URL URL('{}://{host}{}')",
                parts.scheme, parts.path
            ),
        ));
    }
    Url::parse(text).map_err(|error| HttpError::new(ErrorKind::InvalidUrl, error.to_string()))
}

impl Pattern {
    fn new(text: &str) -> Result<Self, HttpError> {
        let explicit = text.contains("://");
        let parts = if explicit {
            SplitUrl::new(text)
        } else if text.parse::<std::net::Ipv6Addr>().is_ok() {
            SplitUrl::new(&format!("all://[{text}]"))
        } else {
            SplitUrl::new(&format!("all://{text}"))
        }
        .map_err(invalid)?;
        let host = parts.host().unwrap_or_default();
        let exact = !host.starts_with('.') && !host.starts_with("*.");
        let subdomains = host.starts_with('*')
            || (!explicit && host.parse::<IpAddr>().is_err() && host != "localhost");
        let port = parts.port().map_err(invalid)?;
        Ok(Self {
            scheme: (parts.scheme != "all").then_some(parts.scheme),
            host: host
                .trim_start_matches('*')
                .trim_start_matches('.')
                .to_owned(),
            port,
            subdomains,
            exact,
        })
    }

    fn matches(&self, url: &Url) -> bool {
        if self.scheme.as_deref().is_some_and(|s| s != url.scheme())
            || self.port.is_some_and(|p| url.port() != Some(p))
        {
            return false;
        }
        let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
        self.host.is_empty()
            || self.exact && host == self.host
            || self.subdomains
                && host
                    .strip_suffix(&self.host)
                    .is_some_and(|first| first.ends_with('.'))
    }
}

pub(super) fn credentials(url: &Url) -> Option<(String, String)> {
    if url.username().is_empty() && url.password().is_none() {
        return None;
    }
    let decoded = |part: &str| percent_decode_str(part).decode_utf8_lossy().into_owned();
    Some((
        decoded(url.username()),
        decoded(url.password().unwrap_or_default()),
    ))
}

pub(crate) fn authorization(url: &Url) -> Option<HeaderValue> {
    let (user, password) = credentials(url)?;
    let encoded = BASE64_STANDARD.encode(format!("{user}:{password}"));
    let mut header = HeaderValue::from_str(&format!("Basic {encoded}")).ok()?;
    header.set_sensitive(true);
    Some(header)
}
