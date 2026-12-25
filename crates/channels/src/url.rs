//! Web addresses as `urllib.parse` of Python reads them.
//!
//! Hermes signs and logs the text of an address. The crate `url` cannot do this, because it repairs an address first.

use std::net::Ipv6Addr;

use crate::{
    python::{is_word, str_repr},
    text::first_characters,
};

/// The parts of an address, without the marks between them.
pub(crate) struct SplitUrl {
    pub(crate) scheme: String,
    /// The user, the host and the port.
    pub(crate) authority: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) fragment: String,
}

/// An address that Python cannot read.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum UrlError {
    #[error("Invalid IPv6 URL")]
    Brackets,
    #[error("{} does not appear to be an IPv4 or IPv6 address", str_repr(.0))]
    Address(String),
    #[error("IPvFuture address is invalid")]
    FutureAddress,
    #[error("Port could not be cast to integer value as {}", str_repr(.0))]
    PortText(String),
    #[error("Port out of range 0-65535")]
    PortRange,
}

impl SplitUrl {
    /// `urlsplit(url)`.
    pub(crate) fn new(url: &str) -> Result<Self, UrlError> {
        let url = url
            .trim_start_matches(|ch| ch <= ' ')
            .replace(['\t', '\r', '\n'], "");
        let (scheme, rest) = match url.split_once(':') {
            Some((scheme, rest)) if is_scheme(scheme) => (scheme.to_lowercase(), rest),
            _ => (String::new(), url.as_str()),
        };
        let (authority, rest) = match rest.strip_prefix("//") {
            Some(rest) => rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len())),
            None => ("", rest),
        };
        check_brackets(authority)?;
        let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        Ok(Self {
            scheme,
            authority: authority.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            fragment: fragment.to_owned(),
        })
    }

    fn host_and_port(&self) -> (&str, &str) {
        let host = after_user(&self.authority);
        match host.split_once('[') {
            Some((_, host)) => {
                let (host, rest) = host.split_once(']').unwrap_or((host, ""));
                (host, rest.split_once(':').map_or("", |(_, port)| port))
            }
            None => host.split_once(':').unwrap_or((host, "")),
        }
    }

    /// The host in small letters, without the brackets of IPv6.
    pub(crate) fn host(&self) -> Option<String> {
        let (host, _) = self.host_and_port();
        let (name, zone) = host.split_at(host.find('%').unwrap_or(host.len()));
        (!host.is_empty()).then(|| name.to_lowercase() + zone)
    }

    pub(crate) fn port(&self) -> Result<Option<u16>, UrlError> {
        let (_, port) = self.host_and_port();
        if port.is_empty() {
            return Ok(None);
        }
        if !port.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(UrlError::PortText(port.to_owned()));
        }
        port.parse().map(Some).map_err(|_| UrlError::PortRange)
    }
}

fn is_scheme(text: &str) -> bool {
    text.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"+-.".contains(&ch))
}

fn after_user(authority: &str) -> &str {
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
}

fn check_brackets(authority: &str) -> Result<(), UrlError> {
    if authority.contains('[') != authority.contains(']') {
        return Err(UrlError::Brackets);
    }
    let Some((before, rest)) = after_user(authority).split_once('[') else {
        return Ok(());
    };
    let (host, port) = rest.split_once(']').unwrap_or((rest, ""));
    if !before.is_empty() || !(port.is_empty() || port.starts_with(':')) {
        return Err(UrlError::Brackets);
    }
    if let Some(future) = host.strip_prefix('v') {
        let is_valid = future.split_once('.').is_some_and(|(version, address)| {
            !version.is_empty()
                && version.bytes().all(|digit| digit.is_ascii_hexdigit())
                && !address.is_empty()
        });
        return is_valid.then_some(()).ok_or(UrlError::FutureAddress);
    }
    let (address, _zone) = host.split_once('%').unwrap_or((host, ""));
    match address.parse::<Ipv6Addr>() {
        Ok(_) => Ok(()),
        Err(_) => Err(UrlError::Address(host.to_owned())),
    }
}

const HIDDEN: &str = "<unparseable URL redacted>";

/// Shows an address without the parts that can hold a secret: only the scheme, the host and the name of a file stay.
pub(crate) fn url_for_log(url: &str, most: usize) -> String {
    let hidden = || first_characters(HIDDEN, most).to_owned();
    if url.is_empty() || most == 0 {
        return String::new();
    }
    let Ok(split) = SplitUrl::new(url) else {
        return hidden();
    };
    if split.scheme == "file" && split.authority.is_empty() && !url.contains('@') {
        let path = url.split(['?', '#']).next().unwrap_or_default();
        return shorten(path, most);
    }
    let Some(host) = host_for_log(url, &split) else {
        return hidden();
    };
    let file = split.path.rsplit('/').next().unwrap_or_default();
    let end = if matches!(split.path.as_str(), "" | "/") {
        String::new()
    } else if is_file_name(file) {
        format!("/.../{file}")
    } else {
        "/...".to_owned()
    };
    shorten(&format!("{}://{host}{end}", split.scheme), most)
}

/// The host and the port, or nothing if one of them can be a part of a password.
fn host_for_log(url: &str, split: &SplitUrl) -> Option<String> {
    let count = |text: &str| text.matches('@').count();
    if split.scheme.is_empty() || count(url) != count(&split.authority) {
        return None;
    }
    let host = split.host()?;
    let port = split.port().ok()?;
    if !is_host_name(&host) {
        return None;
    }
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

/// A name in the domain name system, or an address with numbers.
fn is_host_name(host: &str) -> bool {
    let is_name = |text: &str| {
        let mut chars = text.chars();
        chars.all(|ch| is_word(ch) || matches!(ch, '.' | '-'))
    };
    let (address, zone) = host.split_once('%').unwrap_or((host, "0"));
    let is_address = address
        .bytes()
        .all(|ch| matches!(ch, b'0'..=b'9' | b'a'..=b'f' | b':' | b'.'));
    is_name(host) || (is_address && !zone.is_empty() && is_name(zone))
}

/// A short name with an extension. A longer one can be a secret.
fn is_file_name(text: &str) -> bool {
    text.rsplit_once('.').is_some_and(|(name, extension)| {
        (1..=40).contains(&name.chars().count())
            && name.chars().all(|ch| is_word(ch) || ch == '-')
            && (1..=5).contains(&extension.len())
            && extension.bytes().all(|ch| ch.is_ascii_alphanumeric())
    })
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        text.to_owned()
    } else if most <= 3 {
        ".".repeat(most)
    } else {
        format!("{}...", first_characters(text, most - 3))
    }
}
