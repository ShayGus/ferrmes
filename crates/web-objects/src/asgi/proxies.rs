//! The headers that a proxy in front of the gateway adds: `ProxyHeadersMiddleware` of `uvicorn`.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
};

use ferrmes_objects::{Args, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use ipnet::IpNet;

use super::{headers_of, kind_of, part};

/// An application behind the proxies that the person trusts.
pub(super) struct Behind {
    pub(super) app: Val,
    pub(super) trusted: Vec<IpNet>,
}

impl Behind {
    fn trusts(&self, host: &str) -> bool {
        let ip = host.parse::<IpAddr>();
        ip.is_ok_and(|ip| self.trusted.iter().any(|net| net.contains(&ip)))
    }

    /// The first address from the right that is no proxy.
    fn client(&self, forwarded: &str) -> Option<(String, u16)> {
        let hosts = || forwarded.split(',').map(|host| host_and_port(host.trim()));
        let client = hosts().rev().find(|(host, _)| !self.trusts(host));
        let (host, port) = client.or_else(|| hosts().next())?;
        (!host.is_empty()).then(|| (host.to_owned(), port))
    }

    fn read(&self, scope: &Val) {
        let Val::Dict(fields) = scope else { return };
        let client = match part(scope, "client") {
            Some(Val::Tuple(client)) => client.first().map(Val::to_text),
            Some(Val::List(client)) => client.items().first().map(Val::to_text),
            _ => None,
        };
        if !client.is_some_and(|client| self.trusts(&client)) {
            return;
        }
        let headers = headers_of(part(scope, "headers").as_ref());
        let all = |wanted: &str| {
            let values = headers.iter().filter(|(name, _)| name == wanted.as_bytes());
            let values = values.map(|(_, value)| value.iter().copied().map(char::from).collect());
            values.collect::<Vec<String>>()
        };
        if let Some(scheme) = all("x-forwarded-proto").last() {
            let scheme = scheme.trim();
            if ["http", "https", "ws", "wss"].contains(&scheme) {
                let is_socket = kind_of(scope) == "websocket";
                let scheme = if is_socket {
                    scheme.replace("http", "ws")
                } else {
                    scheme.to_owned()
                };
                fields.put("scheme", scheme);
            }
        }
        let forwarded = all("x-forwarded-for");
        if !forwarded.is_empty()
            && let Some((host, port)) = self.client(&forwarded.join(", "))
        {
            fields.put("client", Val::tuple([host.into(), port.into()]));
        }
    }
}

impl Object for Behind {
    fn class(&self) -> &'static str {
        "uvicorn.middleware.proxy_headers:ProxyHeadersMiddleware"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "app").then(|| self.app.clone())
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let own = world.clone();
            Ok(world.later(async move {
                self.read(args.need(0, "scope")?);
                own.run(&self.app, args).await
            }))
        })
    }
}

/// `1.2.3.4`, `1.2.3.4:5`, `::1` or `[::1]:5`. A text that is none of them stays whole, and nobody trusts it.
fn host_and_port(value: &str) -> (&str, u16) {
    if let Some(rest) = value.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((host, "")) => (host, 0),
            Some((host, port)) => match port.strip_prefix(':') {
                Some(port) => (host, port.parse().unwrap_or_default()),
                None => (value, 0),
            },
            None => (value, 0),
        };
    }
    match value.split_once(':') {
        Some((host, port)) if !port.contains(':') => match port.parse() {
            Ok(port) => (host, port),
            Err(_) => (value, 0),
        },
        _ => (value, 0),
    }
}

/// An address or a network that the person trusts. Python takes a mask too, as in `10.0.0.0/255.0.0.0`. `None` means
/// that it is no address, or that it is all addresses.
pub(super) fn network(text: &str) -> Option<IpNet> {
    let Some((ip, size)) = text.split_once('/') else {
        return Some(IpNet::from(text.parse::<IpAddr>().ok()?));
    };
    let ip: IpAddr = ip.parse().ok()?;
    let is_number = !size.is_empty() && size.bytes().all(|letter| letter.is_ascii_digit());
    let net = if is_number {
        IpNet::new(ip, size.parse().ok()?).ok()?
    } else {
        let mask: Ipv4Addr = size.parse().ok().filter(|_| ip.is_ipv4())?;
        let net = IpNet::with_netmask(ip, mask.into());
        net.or_else(|_| IpNet::with_netmask(ip, (!mask).into()))
            .ok()?
    };
    (net.prefix_len() > 0).then(|| net.trunc())
}

/// The computer itself.
pub(super) fn near() -> Vec<IpNet> {
    vec![
        IpAddr::from(Ipv4Addr::LOCALHOST).into(),
        IpAddr::from(Ipv6Addr::LOCALHOST).into(),
    ]
}
