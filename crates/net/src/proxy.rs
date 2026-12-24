//! Through which proxy a request goes.

use std::{collections::HashMap, net::IpAddr, str::FromStr};

use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use url::Url;

use super::{
    environment::var,
    error::{ErrorKind, Library, WebError},
};

/// The choice of the caller.
#[derive(Clone, Debug, Default)]
pub enum Proxies {
    /// Never a proxy, also when the environment names one.
    #[default]
    None,
    /// The one of `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (`trust_env=True`).
    Environment,
    /// The same, but only for a request with TLS.
    SecureOnly,
    /// This one for each request.
    Of(Proxy),
}

impl Proxies {
    /// What another library would take for this address from the environment. `urllib` finds the same proxy as
    /// `aiohttp`.
    pub fn as_in(library: Library, url: &Url) -> Result<Self, WebError> {
        let proxy = Self::Environment.find(library, url)?;
        Ok(proxy.map_or(Self::None, Self::Of))
    }

    /// The name and the password for the proxy that the caller chose.
    pub fn with_login(self, user: &str, password: &str) -> Self {
        match self {
            Self::Of(proxy) => Self::Of(Proxy {
                login: Some((user.to_owned(), password.to_owned())),
                ..proxy
            }),
            other => other,
        }
    }
}

/// One proxy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Proxy {
    pub(super) kind: Kind,
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) login: Option<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Http,
    /// The connection to the proxy itself has TLS.
    Https,
    Socks4,
    Socks5,
}

impl Proxy {
    /// Reads `http://user:password@host:port`, and the same for `https`, `socks4`, `socks4a`, `socks5` and `socks5h`.
    /// The proxy finds the address of a server itself, as Hermes wants it for each of these.
    pub fn parse(library: Library, text: &str) -> Result<Self, WebError> {
        let wrong = |why| WebError::new(library, ErrorKind::Address, why);
        // `socks` is no scheme that `url` knows, but it reads the parts.
        let url =
            Url::parse(text.trim()).map_err(|error| wrong("Invalid proxy URL").because(error))?;
        let (kind, port) = match url.scheme() {
            "http" => (Kind::Http, 80),
            "https" => (Kind::Https, 443),
            "socks4" | "socks4a" => (Kind::Socks4, 1080),
            "socks5" | "socks5h" | "socks" => (Kind::Socks5, 1080),
            _ => return Err(wrong("Unknown scheme for proxy URL")),
        };
        let host = url.host_str().filter(|host| !host.is_empty());
        let decoded = |text: &str| percent_decode_str(text).decode_utf8_lossy().into_owned();
        let login = (
            decoded(url.username()),
            decoded(url.password().unwrap_or_default()),
        );
        Ok(Self {
            kind,
            host: host.ok_or_else(|| wrong("Invalid proxy URL"))?.to_owned(),
            port: url.port().unwrap_or(port),
            login: (!url.username().is_empty() || url.password().is_some()).then_some(login),
        })
    }

    /// The proxy finds the address of the server.
    pub(super) fn for_reqwest(&self) -> reqwest::Result<reqwest::Proxy> {
        let scheme = match self.kind {
            Kind::Http => "http",
            Kind::Https => "https",
            Kind::Socks4 => "socks4a",
            Kind::Socks5 => "socks5h",
        };
        let login = self
            .login
            .as_ref()
            .map_or_else(String::new, |(user, password)| {
                let safe = |text| utf8_percent_encode(text, NON_ALPHANUMERIC);
                format!("{}:{}@", safe(user), safe(password))
            });
        reqwest::Proxy::all(format!("{scheme}://{login}{}:{}", self.host, self.port))
    }

    pub(super) fn login(&self) -> Option<&(String, String)> {
        self.login.as_ref()
    }

    pub(super) fn is_socks(&self) -> bool {
        matches!(self.kind, Kind::Socks4 | Kind::Socks5)
    }

    /// The address without the login, as `aiohttp` shows it.
    pub(super) fn shown(&self) -> String {
        let scheme = if self.kind == Kind::Https {
            "https"
        } else {
            "http"
        };
        format!("{scheme}://{}:{}", self.host, self.port)
    }
}

impl Proxies {
    /// `None` is a direct connection.
    pub(super) fn find(&self, library: Library, url: &Url) -> Result<Option<Proxy>, WebError> {
        match self {
            Self::None => Ok(None),
            Self::Of(proxy) => Ok(Some(proxy.clone())),
            Self::SecureOnly if !matches!(url.scheme(), "https" | "wss") => Ok(None),
            Self::Environment | Self::SecureOnly => {
                let found = in_environment(library, url, var);
                found.map(|text| Proxy::parse(library, &text)).transpose()
            }
        }
    }
}

/// `urllib.request.getproxies_environment`: the values of the variables `<name>_proxy`. One in small letters wins, also
/// when it is empty. A CGI program gets a header of the client as `HTTP_PROXY`.
#[must_use]
pub fn all_in_environment(variables: &[(String, String)]) -> HashMap<String, String> {
    let named = |(name, value): &(String, String)| {
        let start = name.len().checked_sub("_proxy".len())?;
        let (start, end) = name.split_at_checked(start)?;
        let is_proxy = end.eq_ignore_ascii_case("_proxy") && !start.is_empty();
        is_proxy.then(|| (start.to_lowercase(), end == "_proxy", value.clone()))
    };
    let (small, large): (Vec<_>, Vec<_>) = variables
        .iter()
        .filter_map(named)
        .partition(|(_, is_small, _)| *is_small);
    let mut found: HashMap<_, _> = large
        .into_iter()
        .map(|(name, _, value)| (name, value))
        .collect();
    if variables.iter().any(|(name, _)| name == "REQUEST_METHOD") {
        found.remove("http");
    }
    found.extend(small.into_iter().map(|(name, _, value)| (name, value)));
    found.retain(|_, value| !value.is_empty());
    found
}

/// `urllib.request.getproxies` and the rules of each library for it.
pub(super) fn in_environment(
    library: Library,
    url: &Url,
    read: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let names =
        ["http", "https", "all", "ws", "wss", "socks", "no"].map(|name| format!("{name}_proxy"));
    let names = names
        .into_iter()
        .flat_map(|name| [name.to_uppercase(), name]);
    let names = names.chain(["REQUEST_METHOD".to_owned()]);
    let variables: Vec<_> = names
        .filter_map(|name| read(&name).map(|value| (name, value)))
        .collect();
    let mut proxies = all_in_environment(&variables);
    let mut one_of = |schemes: &[&str]| schemes.iter().find_map(|scheme| proxies.remove(*scheme));
    let found = match (library, url.scheme()) {
        // `aiohttp` does not look at ALL_PROXY, and a web socket has a variable of its own.
        (Library::Aiohttp, scheme) => one_of(&[scheme]),
        (Library::Httpx, scheme) => one_of(&[scheme, "all"]),
        (Library::Websockets, "wss") => one_of(&["wss", "socks", "https"]),
        (Library::Websockets, _) => one_of(&["ws", "socks", "https", "http"]),
    }?;
    let excluded = proxies.remove("no").unwrap_or_default();
    if is_excluded(library, url, &excluded) {
        return None;
    }
    // Both libraries take an address without a scheme as `http`.
    Some(if found.contains("://") {
        found
    } else {
        format!("http://{found}")
    })
}

/// `urllib.request.proxy_bypass_environment`: is `host`, or `host:port`, in the list `excluded`? A name counts for its
/// lower names too.
#[must_use]
pub fn is_in_no_proxy(host: &str, excluded: &str) -> bool {
    if excluded == "*" {
        return true;
    }
    let host = host.to_lowercase();
    let bare = host.rsplit_once(':');
    let bare = bare.filter(|(_, port)| port.bytes().all(|digit| digit.is_ascii_digit()));
    let bare = bare.map_or(&*host, |(bare, _)| bare);
    let names = excluded
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty());
    names.map(str::to_lowercase).any(|name| {
        let name = name.trim_start_matches('.');
        [bare, &host].into_iter().any(|host| {
            let rest = host.strip_suffix(name);
            rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    })
}

fn is_excluded(library: Library, url: &Url, excluded: &str) -> bool {
    let host = url.host_str().unwrap_or_default().to_lowercase();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = url.port_or_known_default().unwrap_or_default();
    match library {
        Library::Aiohttp => is_in_no_proxy(host, excluded),
        Library::Websockets => is_in_no_proxy(&format!("{host}:{port}"), excluded),
        Library::Httpx => {
            let names = excluded.split(',').map(str::trim);
            let mut names = names.filter(|name| !name.is_empty());
            names.any(|name| {
                name == "*" || excluded_by_httpx(url.scheme(), host, port, &name.to_lowercase())
            })
        }
    }
}

fn excluded_by_httpx(scheme: &str, host: &str, port: u16, name: &str) -> bool {
    let (wanted, name) = match name.split_once("://") {
        Some((wanted, name)) => (Some(wanted), name),
        None => (None, name),
    };
    if wanted.is_some_and(|wanted| wanted != "all" && wanted != scheme) {
        return false;
    }
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    if IpAddr::from_str(bare).is_ok() || bare == "localhost" {
        return host == bare;
    }
    let (name, wanted) = match name.rsplit_once(':') {
        Some((name, wanted)) if wanted.parse::<u16>().is_ok() => (name, wanted.parse().ok()),
        _ => (name, None),
    };
    if wanted.is_some_and(|wanted: u16| wanted != port) {
        return false;
    }
    // `example.org` is also for `www.example.org`, and `.example.org` only for the lower names.
    let is_lower = |name: &str| {
        host.strip_suffix(name)
            .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
    };
    match name.strip_prefix('.') {
        Some(name) => is_lower(name),
        None => host == name || is_lower(name),
    }
}
