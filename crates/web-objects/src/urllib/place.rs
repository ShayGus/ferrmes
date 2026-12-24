//! Which server an address means, and whether a secret may go there (`hermes_cli.urllib_security`).

use std::net::IpAddr;

use ferrmes_objects::{Result, Val};
use ferrmes_stdlib::urllib_parse::Server;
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
    pub(super) port: Option<u16>,
}

impl Origin {
    pub(super) fn of(url: &str) -> Result<Self> {
        let server = Server::of(url)?;
        let usual = match server.scheme.as_str() {
            "http" => Some(80),
            "https" => Some(443),
            _ => None,
        };
        Ok(Self {
            port: server.port()?.or(usual),
            host: server.host.trim_end_matches('.').to_owned(),
            scheme: server.scheme,
        })
    }
}

impl From<Origin> for Val {
    fn from(origin: Origin) -> Self {
        let port = origin.port.map(usize::from);
        Self::tuple([origin.scheme.into(), origin.host.into(), port.into()])
    }
}

pub(super) fn dials_loopback(url: &str) -> Result<bool> {
    let host = Server::of(url)?.host;
    Ok(host == "localhost." || is_loopback(&host))
}

/// `agent.proxy_bypass.is_loopback_host`
pub(super) fn is_loopback(host: &str) -> bool {
    let ip = host.parse::<IpAddr>().map(|ip| ip.to_canonical());
    host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback())
}

/// Plain HTTP carries a secret only to this computer.
pub(super) fn may_have_secret(url: &str) -> Result<()> {
    let Server { scheme, host, .. } = Server::of(url)?;
    let is_safe = match scheme.as_str() {
        "https" | "wss" => true,
        "http" | "ws" => is_loopback(&host),
        _ => false,
    };
    if is_safe {
        return Ok(());
    }
    let scheme = if scheme.is_empty() {
        "(no scheme)"
    } else {
        &scheme
    };
    let text = format!(
        "{scheme}://{host} must use https:// or wss:// (plaintext http:// and ws:// are accepted only for localhost)"
    );
    Err(raise("builtins:ValueError", &text))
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
