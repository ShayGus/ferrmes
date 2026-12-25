use std::fmt;

use reqwest::Url;
use tracing::warn;

use crate::{
    netrc::{Login, NetrcFile},
    url::SplitUrl,
};

/// The proxies in the environment, with the rules of Python and of `aiohttp`.
///
/// The rules of `reqwest` are others. It takes `ALL_PROXY` too, and it reads `NO_PROXY` in another way.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Proxies {
    http: Option<String>,
    https: Option<String>,
    /// The hosts without a proxy.
    no: Option<String>,
    is_empty: bool,
    /// The logins for proxies that have none in their address.
    netrc: Option<NetrcFile>,
}

/// The address of a proxy can hold a password.
impl fmt::Debug for Proxies {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Proxies").finish_non_exhaustive()
    }
}

impl Proxies {
    /// Finds the proxies in the variables of the environment.
    #[must_use]
    pub fn from_variables(variables: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut is_web_program = false;
        let (mut netrc, mut home) = (None, None);
        let mut found: Vec<_> = variables
            .into_iter()
            .inspect(|(name, value)| match name.as_str() {
                "REQUEST_METHOD" => is_web_program = true,
                "NETRC" => netrc = Some(NetrcFile::named(value)),
                "HOME" => home = Some(NetrcFile::of_home(value)),
                _ => {}
            })
            .filter_map(|(name, value)| {
                let (scheme, end) = name.rsplit_once('_')?;
                let is_proxy = !scheme.is_empty() && end.eq_ignore_ascii_case("proxy");
                is_proxy.then(|| (scheme.to_lowercase(), end == "proxy", value))
            })
            .collect();
        // A name in small letters wins, also when it is empty.
        found.sort_by_key(|(_, is_small, _)| *is_small);
        let value = |wanted: &str| {
            found
                .iter()
                .rev()
                .find(|(scheme, is_small, value)| {
                    // A client of a web server can set `HTTP_PROXY` with a header.
                    let is_safe = *is_small || !(is_web_program && wanted == "http");
                    scheme == wanted && is_safe && (*is_small || !value.is_empty())
                })
                .map(|(.., value)| value.clone())
                .filter(|value| !value.is_empty())
        };
        Self {
            http: value("http"),
            https: value("https"),
            no: value("no"),
            is_empty: found.iter().all(|(.., value)| value.is_empty()),
            netrc: netrc.or(home),
        }
    }

    /// If the environment has no proxy at all. Then Python asks the settings of macOS.
    pub(crate) fn is_empty(&self) -> bool {
        self.is_empty
    }

    /// The proxy for an address, or the text of the error if the proxy has no correct address.
    pub(crate) fn for_url(&self, url: &Url) -> Result<Option<Url>, String> {
        if self.is_direct(url) {
            return Ok(None);
        }
        let proxy = match url.scheme() {
            "http" => &self.http,
            "https" => &self.https,
            _ => &None,
        };
        let Some(proxy) = proxy else {
            return Ok(None);
        };
        let split = SplitUrl::new(proxy).map_err(|error| error.to_string())?;
        if split.host().is_none() {
            return Err(proxy.clone());
        }
        split.port().map_err(|error| error.to_string())?;
        if speaks_tls(&split) {
            return Ok(None);
        }
        // `aiohttp` speaks HTTP with each other kind of proxy.
        let mut url =
            Url::parse(&format!("http://{}", split.authority)).map_err(|_| proxy.clone())?;
        if url.username().is_empty()
            && url.password().is_none()
            && let Some(login) = split.host().and_then(|host| self.login(&host))
        {
            url.set_username(&login.user)
                .and_then(|()| url.set_password(Some(&login.password)))
                .map_err(|()| proxy.clone())?;
        }
        Ok(Some(url))
    }

    fn login(&self, host: &str) -> Option<Login> {
        self.netrc.as_ref()?.login(host)
    }

    /// If `.netrc` has a login for this server.
    pub(crate) fn has_login(&self, url: &Url) -> bool {
        url.host_str()
            .is_some_and(|host| self.login(host).is_some())
    }

    /// Writes a line if there is a `.netrc` that nobody can read.
    pub(crate) fn log_netrc(&self) {
        if let Some(mistake) = self.netrc.as_ref().and_then(NetrcFile::mistake) {
            warn!(target: "aiohttp.client", "{mistake}");
        }
    }

    /// Writes a line for each proxy that [`for_url`](Self::for_url) leaves out because of its kind.
    pub(crate) fn log_unsupported(&self) {
        for proxy in [&self.http, &self.https].into_iter().flatten() {
            if let Ok(split) = SplitUrl::new(proxy)
                && speaks_tls(&split)
            {
                let host = split.authority.rsplit('@').next().unwrap_or_default();
                warn!(
                    target: "aiohttp.client",
                    "{} proxies {}://{host} are not supported, ignoring",
                    split.scheme.to_uppercase(),
                    split.scheme,
                );
            }
        }
    }

    /// `proxy_bypass_environment(host)`.
    pub(crate) fn is_direct(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        self.no.as_deref().is_some_and(|hosts| {
            hosts == "*"
                || hosts
                    .split(',')
                    .map(|name| name.trim().trim_start_matches('.').to_lowercase())
                    .filter(|name| !name.is_empty())
                    .any(|name| {
                        host.strip_suffix(&name)
                            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
                    })
        })
    }
}

/// `aiohttp` cannot use a proxy that it must reach with TLS.
fn speaks_tls(proxy: &SplitUrl) -> bool {
    matches!(proxy.scheme.as_str(), "https" | "wss")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The other rules have scenarios in `hermes/sms_scenarios.json`. This one counts only on macOS.
    #[test]
    fn an_environment_can_have_no_proxy() {
        for (variables, is_empty) in [
            (&[][..], true),
            (&[("SOME_VARIABLE", "x"), ("_proxy", "x")], true),
            (&[("http_proxy", "")], true),
            (&[("no_proxy", "x")], false),
            (&[("FTP_PROXY", "x")], false),
        ] {
            let variables = variables
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
            assert_eq!(Proxies::from_variables(variables).is_empty(), is_empty);
        }
    }
}
