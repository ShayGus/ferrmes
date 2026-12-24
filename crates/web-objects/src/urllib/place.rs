//! Which server an address means, and whether a secret may go there (`hermes_cli.urllib_security`).

use std::net::IpAddr;

use ferrmes_objects::{Result, Val};
use percent_encoding::percent_decode_str;

use super::answer::url_error;
use crate::common::raise;

/// The part before the first `:`, when it is a scheme.
pub(super) fn scheme_of(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let is_scheme = !scheme.is_empty() && !scheme.contains('/');
    is_scheme.then(|| scheme.to_lowercase())
}

/// The scheme, the host in small letters and the port of an address.
#[derive(PartialEq, Eq)]
pub(super) struct Origin {
    pub(super) scheme: String,
    pub(super) host: String,
    port: Option<u16>,
}

impl Origin {
    pub(super) fn of(url: &str) -> Result<Self> {
        let scheme = scheme_of(url).unwrap_or_default();
        let (host, port) = host_of(url);
        let port = match port {
            None | Some("") => match scheme.as_str() {
                "http" => Some(80),
                "https" => Some(443),
                _ => None,
            },
            Some(port) => {
                let number: Option<u64> = port.parse().ok();
                let text = if number.is_some() {
                    "Port out of range 0-65535".to_owned()
                } else {
                    let port = Val::from(port).repr();
                    format!("Port could not be cast to integer value as {port}")
                };
                let number = number.and_then(|number| u16::try_from(number).ok());
                Some(number.ok_or_else(|| raise("builtins:ValueError", &text))?)
            }
        };
        let host = host.trim_end_matches('.').to_owned();
        Ok(Self { scheme, host, port })
    }
}

impl From<Origin> for Val {
    fn from(origin: Origin) -> Self {
        let port = origin.port.map(usize::from);
        Self::tuple([origin.scheme.into(), origin.host.into(), port.into()])
    }
}

/// The host in small letters, without the brackets of IPv6, and the text after it.
pub(super) fn host_of(url: &str) -> (String, Option<&str>) {
    let rest = url.split_once("//").map_or("", |(_, rest)| rest);
    let place = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let place = place.rsplit('@').next().unwrap_or_default();
    let (host, port) = match place
        .strip_prefix('[')
        .and_then(|place| place.split_once(']'))
    {
        Some((host, port)) => (host, port.strip_prefix(':')),
        None => place
            .split_once(':')
            .map_or((place, None), |(host, port)| (host, Some(port))),
    };
    (host.to_lowercase(), port)
}

pub(super) fn dials_loopback(url: &str) -> bool {
    let (host, _) = host_of(url);
    host == "localhost." || is_loopback(&host)
}

/// `agent.proxy_bypass.is_loopback_host`
pub(super) fn is_loopback(host: &str) -> bool {
    let ip = host.parse::<IpAddr>().map(|ip| ip.to_canonical());
    host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback())
}

/// Plain HTTP carries a secret only to this computer. The error is the text for the person.
pub(super) fn may_have_secret(url: &str) -> std::result::Result<(), String> {
    let scheme = scheme_of(url).unwrap_or_default();
    let (host, _) = host_of(url);
    if matches!(scheme.as_str(), "https" | "wss")
        || matches!(scheme.as_str(), "http" | "ws") && is_loopback(&host)
    {
        return Ok(());
    }
    let scheme = if scheme.is_empty() {
        "(no scheme)"
    } else {
        &scheme
    };
    Err(format!(
        "{scheme}://{host} must use https:// or wss:// (plaintext http:// and ws:// are accepted only for localhost)"
    ))
}

/// The path of a file in a `file:` address, without its scheme.
pub(super) fn path_of(url: &str) -> Result<String> {
    let path = match url.strip_prefix("//") {
        Some(rest) if rest.starts_with('/') => rest,
        Some(rest) => {
            let path = rest.strip_prefix("localhost");
            let path = path.filter(|path| path.starts_with('/'));
            let why = "file:// scheme is supported only on localhost";
            path.ok_or_else(|| url_error(why.into()))?
        }
        None => url,
    };
    Ok(percent_decode_str(path).decode_utf8_lossy().into_owned())
}
