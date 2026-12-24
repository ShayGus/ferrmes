//! The addresses that the gateway can listen on, and the ones that a browser or another program opens.
//!
//! An address of this computer that only this computer can reach is open. For any other address a person must sign in.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::{Value, json};

use super::webapp;
use crate::gateway::{
    profiles::http::ask,
    python::{integer, repr, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Tuple},
    },
};

pub(super) const FIRST_HOST: &str = "127.0.0.1";
pub(super) const FIRST_PORT: u16 = 9120;
pub(super) const CHOICES: &str =
    "127.0.0.1, ::1, localhost, 0.0.0.0, :: or one IP address of this machine";
const OVERRIDE: &str = webapp!("_LISTEN_OVERRIDE");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(webapp!("configured_port"), &[], |call| {
        Some(json!(port_of(&call.get("value").unwrap_or_default())).into())
    }),
    Rule::flow(webapp!("_configured_address"), &[], |call| {
        Box::pin(async move {
            let block: Value = call.get("block").filter(is_plain)?;
            let address = Address::of(&call, &block).await;
            Some(Answer::result(address.map(|address| {
                json!(Tuple {
                    items: (address.host, address.port, address.public_url)
                })
            })))
        })
    }),
    Rule::plain(webapp!("_bare_host"), &[], |call| {
        Some(json!(bare(&call.get::<String>("host")?)).into())
    }),
    Rule::plain(webapp!("_canonical_host"), &[], |call| {
        Some(json!(canonical(&call.get::<String>("host")?)).into())
    }),
    Rule::flow(webapp!("_local_only"), &[], |call| {
        Box::pin(async move {
            let host: String = call.get("host")?;
            Some(Answer::result(
                is_local_only(&call, &host).await.map(Value::from),
            ))
        })
    }),
    Rule::plain(webapp!("_public_url"), &[], |call| {
        let url = public_url(&call.get("value").unwrap_or_default());
        Some(json!(url?).into())
    }),
    Rule::plain(webapp!("_is_loopback"), &[], |call| {
        Some(is_loopback(&call.get::<String>("host")?).into())
    }),
    Rule::plain(webapp!("_is_wildcard"), &[], |call| {
        Some(is_wildcard(&call.get::<String>("host")?).into())
    }),
    Rule::plain(webapp!("_specific_address"), &[], |call| {
        Some(specific(&call.get::<String>("host")?).is_some().into())
    }),
    Rule::plain(webapp!("loopback_companion"), &[], |call| {
        Some(json!(companion(&call.get::<String>("bind_host")?)).into())
    }),
    Rule::plain(webapp!("bind_origin"), &[], |call| {
        let (host, port): (String, Value) = (call.get("bind_host")?, call.get("port")?);
        Some(json!(specific(&host).map(|_| origin(&host, &port))).into())
    }),
    Rule::plain(webapp!("dial_host"), &[], |call| {
        Some(json!(dial_host(&call.get::<String>("bind_host")?)).into())
    }),
    Rule::plain(webapp!("dial_origin"), &[], |call| {
        let (host, port): (String, Value) = (call.get("bind_host")?, call.get("port")?);
        Some(origin(dial_host(&host), &port).into())
    }),
    Rule::flow(webapp!("parse_listen_address"), &[], |call| {
        Box::pin(async move {
            let text = call.get("raw").unwrap_or_default();
            Some(Answer::result(parse(&call, &text).await))
        })
    }),
    Rule::flow(webapp!("resolve_listen_override"), &[], |call| {
        Box::pin(async move { Some(Answer::result(chosen(&call).await)) })
    }),
];

/// `ipaddress.ip_address(text)`: an address, and the network card that an IPv6 address can name after a `%`.
fn ip(text: &str) -> Option<(IpAddr, Option<&str>)> {
    if let Ok(address) = text.parse::<Ipv4Addr>() {
        return Some((address.into(), None));
    }
    let (address, card) = match text.split_once('%') {
        Some((_, card)) if card.is_empty() || card.contains('%') => return None,
        Some((address, card)) => (address, Some(card)),
        None => (text, None),
    };
    Some((address.parse::<Ipv6Addr>().ok()?.into(), card))
}

/// The host as the check of the sign-in compares it: the short form of an address, or a name in small letters.
pub(super) fn canonical(host: &str) -> String {
    match ip(host) {
        Some((address, Some(card))) => format!("{address}%{card}"),
        Some((address, None)) => address.to_string(),
        None => host.to_lowercase(),
    }
}

/// The host without the brackets that a web address has around an IPv6 address.
pub(super) fn bare(host: &str) -> &str {
    let host = strip(host);
    let inner = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    match inner {
        Some(inner) if inner.contains(':') && !inner.contains('[') => inner,
        _ => host,
    }
}

/// Whether a program of this computer can open this address itself.
fn is_loopback(host: &str) -> bool {
    host == "localhost" || ip(host).is_some_and(|(address, _)| address.to_canonical().is_loopback())
}

/// Whether this means all addresses of the computer.
pub(super) fn is_wildcard(host: &str) -> bool {
    matches!(host, "0.0.0.0" | "::")
}

/// One address that a network card of this computer can have. It is not one that only this computer can reach, not one
/// for many computers, and not one that needs the name of its card.
pub(super) fn specific(host: &str) -> Option<IpAddr> {
    let (address, card) = ip(host)?;
    let is_specific = match address {
        // 224 and more are for many computers or for nobody, and no card has 0.x.x.x.
        IpAddr::V4(address) => !matches!(address.octets()[0], 0 | 127 | 224..),
        // 2000::/3 is the internet, fc00::/7 a private network, and fec0::/10 an old kind of one.
        IpAddr::V6(address) => {
            card.is_none()
                && matches!(address.segments()[0], 0x2000..=0x3fff | 0xfc00..=0xfdff | 0xfec0..=0xfeff)
        }
    };
    is_specific.then_some(address)
}

/// The address on which the gateway listens too, next to a specific one. Programs of this computer open only this one.
pub(super) fn companion(host: &str) -> Option<&'static str> {
    specific(host).map(|address| if address.is_ipv6() { "::1" } else { FIRST_HOST })
}

/// The address that programs of this computer open. A name comes back as it is, and only a browser can use it.
pub(super) fn dial_host(host: &str) -> &str {
    match host {
        host if is_loopback(host) => host,
        "::" => "::1",
        host => companion(host).unwrap_or(FIRST_HOST),
    }
}

/// `http://host:port`.
pub(super) fn origin(host: &str, port: &Value) -> String {
    if host.contains(':') {
        format!("http://[{host}]:{port}")
    } else {
        format!("http://{host}:{port}")
    }
}

/// A port of the settings. They can also have the number as a text, because `${NAME}` in them gives a text.
pub(super) fn port_of(value: &Value) -> Option<Value> {
    let number = match value {
        Value::String(text) => {
            let digits = text.trim_start_matches('0');
            let is_number =
                (1..=5).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
            integer(digits).filter(|_| is_number)
        }
        value => value.as_i64(),
    };
    number
        .filter(|number| (1..=65535).contains(number))
        .map(Value::from)
}

/// Whether all names in a dictionary are texts. Python has the other ones.
pub(super) fn is_plain(block: &Value) -> bool {
    block.is_object() && block.get("$map").is_none()
}

/// The address in the settings of the web app. `None` is a part that is wrong.
pub(super) struct Address {
    pub(super) host: Option<String>,
    pub(super) port: Option<Value>,
    pub(super) public_url: Option<String>,
}

impl Address {
    pub(super) async fn of(call: &Call, block: &Value) -> Result<Self, HermesError> {
        let given = |name| block.get(name).cloned();
        let host = given("host").unwrap_or_else(|| json!(FIRST_HOST));
        let host = match host.as_str() {
            Some(host) => usable(call, canonical(bare(host))).await?,
            None => None,
        };
        let port = given("port").unwrap_or_else(|| json!(FIRST_PORT));
        let url = given("public_url").unwrap_or_default();
        let public_url = match public_url(&url) {
            Some(url) => url,
            // Python knows the rare forms.
            None => ask(call, webapp!("_public_url"), json!([url])).await?,
        };
        Ok(Self {
            host,
            port: port_of(&port),
            public_url,
        })
    }
}

/// The host, if the gateway can listen there.
async fn usable(call: &Call, host: String) -> Result<Option<String>, HermesError> {
    let is_usable =
        is_local_only(call, &host).await? || is_wildcard(&host) || specific(&host).is_some();
    Ok(is_usable.then_some(host))
}

/// Whether nobody has to sign in at this address, because only this computer can reach it.
async fn is_local_only(call: &Call, host: &str) -> Result<bool, HermesError> {
    let check = "hermes_cli.web_server_boundary:should_require_auth";
    Ok(!ask::<bool>(call, check, json!([host])).await?)
}

/// The address of a proxy in front of the web app, without the last `/`. It is empty when there is none. The inner
/// `None` is a wrong one, and the outer `None` is one that only Python can judge.
#[expect(clippy::option_option, reason = "both have a meaning of their own")]
pub(super) fn public_url(value: &Value) -> Option<Option<String>> {
    let text = match value {
        Value::Null => return Some(Some(String::new())),
        Value::String(text) if text.is_empty() => return Some(Some(String::new())),
        Value::String(text)
            if !text.contains([
                '"', '\'', '<', '>', ' ', '\t', '\r', '\n', '?', '#', '@', '\\',
            ]) =>
        {
            text
        }
        _ => return Some(None),
    };
    let url = text.trim_end_matches('/');
    let Some((scheme, rest)) = url.split_once("://") else {
        return Some(None);
    };
    let host = rest.split('/').next()?;
    let is_plain = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        // Python leaves out a control character at the start, so it can still see `http` there.
        return scheme.bytes().all(|b| b.is_ascii_graphic()).then_some(None);
    }
    let (host, port) = host.split_once(':').unwrap_or((host, ""));
    let is_port = port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit());
    if !is_plain(host) || !is_port {
        return None;
    }
    let is_open = port.is_empty() || (1..=65535).contains(&port.parse::<u32>().ok()?);
    Some(is_open.then(|| url.to_owned()))
}

/// The host and the port of `--listen`.
async fn parse(call: &Call, raw: &Value) -> Result<Value, HermesError> {
    let error = |text: String| HermesError::new(webapp!("ListenAddressError"), text);
    let text = strip(raw.as_str().unwrap_or_default());
    if text.is_empty() {
        let text = "listen address must be HOST:PORT (e.g. 127.0.0.1:9119 or [::1]:9119)";
        return Err(error(text.to_owned()));
    }
    let shown = repr(raw);
    let (host, port) = if text.starts_with('[') {
        let parts = text.split_once(']').and_then(|(host, rest)| {
            let port = rest.strip_prefix(':')?;
            Some((format!("{host}]"), port))
        });
        parts.ok_or_else(|| {
            error(format!(
                "malformed IPv6 listen address {shown}; expected [HOST]:PORT (e.g. [::1]:9119)"
            ))
        })?
    } else {
        let parts = text.split_once(':').filter(|(_, port)| !port.contains(':'));
        let (host, port) = parts.ok_or_else(|| {
            error(format!(
                "malformed listen address {shown}; expected HOST:PORT (wrap IPv6 in brackets, e.g. [::1]:9119)"
            ))
        })?;
        (host.to_owned(), port)
    };
    if host.is_empty() || host != strip(&host) {
        let text = format!("malformed host in listen address {shown}; expected HOST:PORT");
        return Err(error(text));
    }
    let Some(port) = port_of(&json!(port)) else {
        let text = format!("invalid port in listen address {shown}; port must be 1-65535");
        return Err(error(text));
    };
    match usable(call, canonical(bare(&host))).await? {
        Some(host) => Ok(json!(Tuple {
            items: (host, port)
        })),
        None => Err(error(format!(
            "unsupported host {} in listen address; host must be {CHOICES}",
            repr(&json!(host))
        ))),
    }
}

/// The address that a person gave for this one run, or `None`.
async fn chosen(call: &Call) -> Result<Value, HermesError> {
    match call.get("listen").unwrap_or_default() {
        Value::Null => {
            ask(
                call,
                "operator:call",
                json!([Object::name(&format!("{OVERRIDE}.get"))]),
            )
            .await
        }
        listen => parse(call, &listen).await,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{bare, canonical, companion, dial_host, port_of, public_url, specific};

    #[test]
    fn an_address_has_one_short_form() {
        assert_eq!(canonical("0:0:0:0:0:0:0:1"), "::1");
        assert_eq!(canonical("FD7A::5%eth0"), "fd7a::5%eth0");
        assert_eq!(canonical("LocalHost"), "localhost");
        // Python and Rust both refuse a number that starts with 0.
        assert_eq!(canonical("127.0.0.01"), "127.0.0.01");
        assert_eq!((bare(" [::1] "), bare("[a]")), ("::1", "[a]"));
    }

    #[test]
    fn only_an_address_of_one_network_card_is_specific() {
        for host in [
            "100.64.1.5",
            "169.254.10.20",
            "fd7a::5",
            "2001:db8::1",
            "fec0::1",
        ] {
            assert!(specific(host).is_some(), "{host}");
        }
        for host in [
            "127.0.0.2",
            "0.1.2.3",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "ff02::1",
            "fd7a::5%eth0",
            "::ffff:100.64.1.5",
            "name",
            "",
        ] {
            assert!(specific(host).is_none(), "{host}");
        }
        assert_eq!((companion("fd7a::5"), companion("::")), (Some("::1"), None));
        assert_eq!(
            (dial_host("::"), dial_host("10.0.0.7")),
            ("::1", "127.0.0.1")
        );
    }

    #[test]
    fn a_port_is_a_number_or_its_digits() {
        assert_eq!(port_of(&json!("0009120")), Some(json!(9120)));
        for value in [
            json!("0"),
            json!("65536"),
            json!(" 80"),
            json!(0),
            json!(true),
            json!(80.0),
            json!(null),
        ] {
            assert_eq!(port_of(&value), None, "{value}");
        }
    }

    #[test]
    fn the_address_of_a_proxy_has_no_user_and_no_query() {
        let url = |text: &str| public_url(&json!(text));
        assert_eq!(
            url("https://a.example/chat//"),
            Some(Some("https://a.example/chat".into()))
        );
        assert_eq!(url("https://a.example:0"), Some(None));
        assert_eq!(url("https://me@a.example"), Some(None));
        for wrong in ["a.example", "https://", "ftp://a.example", "//a.example"] {
            assert_eq!(url(wrong), Some(None), "{wrong}");
        }
        // Python decides about these.
        assert_eq!(
            (url("\u{1}http://a.example"), url("https://[::1]:90")),
            (None, None)
        );
    }
}
