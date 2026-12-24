//! Who may come in at the web address of the gateway: `hermes_cli.web_server_boundary`. These functions run for each new
//! connection, so they do not ask the Python program.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Key, Names, Native, Result, Set, Table, Val, World};
use ferrmes_stdlib::environ;

macro_rules! name {
    ($name:literal) => {
        concat!("hermes_cli.web_server_boundary:", $name)
    };
}

/// The names of this computer.
const NEAR: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
/// The addresses that a client on this computer has. The last one is of the tests of `starlette`.
const NEAR_CLIENTS: [&str; 4] = ["127.0.0.1", "::1", "localhost", "testclient"];
const PROTOCOL: &str = "hermes-gateway-v1";
const TICKET: &str = "hermes-gateway-ticket.";

pub(crate) const NAMES: Names = &[
    (
        name!("_dashboard_public_hosts"),
        Native::Function(|_, world| {
            Box::pin(async move {
                let read = world.function("hermes_cli.dashboard_auth.prefix:resolve_public_url");
                let url = world.run(&read, Args::default()).await?;
                public_hosts(&url, world).await
            })
        }),
    ),
    (
        name!("public_url_hosts"),
        Native::Function(|args, world| {
            Box::pin(async move { public_hosts(args.need(0, "public_url")?, world).await })
        }),
    ),
    (
        name!("should_require_auth"),
        Native::Function(|args, _| {
            Box::pin(async move { Ok((!is_near(args.text(0, "host")?)).into()) })
        }),
    ),
    (
        name!("public_hosts_engage_gate"),
        Native::Function(|args, _| {
            Box::pin(async move { Ok(has_public(args.need(0, "trusted_public_hosts")?).into()) })
        }),
    ),
    (
        name!("listener_auth_required"),
        Native::Function(|args, _| {
            Box::pin(async move {
                let host = args.text(0, "host")?;
                if !is_near(host) {
                    return Ok(true.into());
                }
                // The Desktop app starts a private gateway with a key of its own.
                let is_of_desktop = environ::get("HERMES_DESKTOP").as_deref() == Some("1")
                    && environ::get("HERMES_DASHBOARD_SESSION_TOKEN")
                        .is_some_and(|token| !token.is_empty());
                let hosts = args.need(1, "trusted_public_hosts")?;
                Ok((!is_of_desktop && has_public(hosts)).into())
            })
        }),
    ),
    (
        name!("_gateway_ws_ticket_from_subprotocol"),
        Native::Function(|args, world| {
            Box::pin(async move {
                let socket = args.need(0, "ws")?;
                let protocols = header(world, socket, "sec-websocket-protocol").await?;
                let (ticket, reason) = ticket_of(&protocols);
                Ok(Val::tuple([ticket.into(), reason.into()]))
            })
        }),
    ),
    (
        name!("ws_client_reason"),
        Native::Function(|args, world| {
            Box::pin(async move {
                let (socket, state) = (args.need(0, "ws")?, args.need(1, "state")?);
                client_reason(socket, state, world).await.map(Val::from)
            })
        }),
    ),
    (
        name!("ws_host_origin_reason"),
        Native::Function(|args, world| {
            Box::pin(async move {
                let (socket, state) = (args.need(0, "ws")?, args.need(1, "state")?);
                origin_reason(socket, state, world).await.map(Val::from)
            })
        }),
    ),
];

/// Whether this name is of this computer.
pub(crate) fn is_near(host: &str) -> bool {
    NEAR.contains(&host)
}

fn members(hosts: &Val) -> Vec<Val> {
    match hosts {
        Val::Set(hosts) => hosts
            .items()
            .iter()
            .map(|(host, _)| host.0.clone())
            .collect(),
        Val::List(hosts) => hosts.items().clone(),
        Val::Tuple(hosts) => hosts.to_vec(),
        _ => Vec::new(),
    }
}

fn has_public(hosts: &Val) -> bool {
    let is_public = |host: &Val| !host.text().is_some_and(is_near);
    members(hosts).iter().any(is_public)
}

/// `getattr(object, name, None)`
async fn field(world: &World, object: &Val, name: &str) -> Result {
    match world.get(object, name).await {
        Err(error) if world.comes_from(error.class(), "builtins:AttributeError") => Ok(Val::None),
        found => found,
    }
}

async fn text(world: &World, object: &Val, name: &str) -> Result<String> {
    let value = field(world, object, name).await?;
    Ok(value.text().unwrap_or_default().to_owned())
}

async fn header(world: &World, socket: &Val, name: &str) -> Result<String> {
    let headers = world.get(socket, "headers").await?;
    let args = Args::new([name.into(), "".into()]);
    let value = world.call(&headers, "get", args).await?;
    Ok(value.text().unwrap_or_default().to_owned())
}

/// The parts of a web address, as Python reads them.
struct Address {
    scheme: String,
    host: Option<String>,
    /// The host with its port, as it is in the address.
    place: String,
    /// 0 when the address has none, and `None` when it is no number, or too large.
    port: Option<u16>,
}

/// `None` for a text that is no address.
async fn address(world: &World, url: &str) -> Result<Option<Address>> {
    let is_wrong = |error: &Error| world.comes_from(error.class(), "builtins:ValueError");
    let split = world.function("urllib.parse:urlsplit");
    let parts = match world.run(&split, Args::new([url.into()])).await {
        Err(error) if is_wrong(&error) => return Ok(None),
        parts => parts?,
    };
    let port = match world.get(&parts, "port").await {
        Err(error) if is_wrong(&error) => None,
        port => port?.int().map_or(Some(0), |port| u16::try_from(port).ok()),
    };
    let host = world.get(&parts, "hostname").await?;
    Ok(Some(Address {
        scheme: text(world, &parts, "scheme").await?,
        host: host.text().map(str::to_owned),
        place: text(world, &parts, "netloc").await?,
        port,
    }))
}

/// The host of the public address. A wrong address gives none, so nobody comes in with it.
async fn public_hosts(url: &Val, world: &World) -> Result {
    let url = url.text().unwrap_or_default();
    let host = match address(world, url).await? {
        Some(address) if !url.is_empty() => address.host,
        _ => None,
    };
    let mut hosts = Table::default();
    if let Some(host) = host.filter(|host| !host.is_empty()) {
        hosts.insert(Key(host.to_lowercase().into()), Val::None);
    }
    Ok(Val::Set(Arc::new(Set::new(hosts, true))))
}

/// The ticket in the protocols that a client offers. It must be the only one, and the protocol of the gateway must be
/// there too.
fn ticket_of(protocols: &str) -> (&str, &'static str) {
    let protocols = || protocols.split(',').map(str::trim);
    let mut tickets = protocols().filter_map(|name| name.strip_prefix(TICKET));
    match (tickets.next(), tickets.next()) {
        (None, _) => ("", "none"),
        (Some(ticket), None) if !ticket.is_empty() && protocols().any(|name| name == PROTOCOL) => {
            (ticket, "ok")
        }
        _ => ("", "invalid"),
    }
}

/// Why this client may not come in.
async fn client_reason(socket: &Val, state: &Val, world: &World) -> Result<Option<String>> {
    if field(world, state, "auth_required").await?.is_true() {
        return Ok(None);
    }
    let bound = text(world, state, "bound_host").await?;
    let bound = bound.trim().to_lowercase();
    if !bound.is_empty() && !NEAR_CLIENTS.contains(&bound.as_str()) {
        return Ok(None);
    }
    let client = field(world, socket, "client").await?;
    let host = if client.is_true() {
        text(world, &client, "host").await?
    } else {
        String::new()
    };
    let bound = if bound.is_empty() { "?" } else { &bound };
    Ok(if host.is_empty() {
        Some(format!("missing_or_empty_peer bound={bound}"))
    } else if NEAR_CLIENTS.contains(&host.as_str()) {
        None
    } else {
        Some(format!("peer_not_loopback peer={host} bound={bound}"))
    })
}

/// The name in a `Host` header, in small letters. `None` for anything that is not clear.
fn name_of(host: &str) -> Option<String> {
    let host = host.trim();
    let is_strange = host.contains("://")
        || host.contains([
            '"', '\'', '<', '>', ' ', '\n', '\r', '\t', '/', '?', '#', '@',
        ]);
    if host.is_empty() || is_strange {
        return None;
    }
    let is_port = |port: &str| !port.is_empty() && port.chars().all(char::is_numeric);
    let name = if let Some(rest) = host.strip_prefix('[') {
        let (name, rest) = rest.split_once(']')?;
        let is_right = rest.is_empty() || rest.strip_prefix(':').is_some_and(is_port);
        // Only an address of version 6 has these brackets.
        name.contains(':').then_some(name).filter(|_| is_right)?
    } else {
        match host.split_once(':') {
            Some((name, port)) => Some(name).filter(|name| !name.is_empty() && is_port(port))?,
            None => host,
        }
    };
    Some(name.to_lowercase())
}

/// The names that a client can use for the listener.
struct Known {
    bound: String,
    public: Vec<Val>,
    /// The listener has a second address, for the programs of this computer.
    has_near: bool,
}

impl Known {
    fn has(&self, host: &str) -> bool {
        let Some(name) = name_of(host) else {
            return false;
        };
        let is_public = self.public.iter().any(|host| host.text() == Some(&name));
        // For each address of this computer, the network has to keep others out.
        if is_public || ["0.0.0.0", "::"].contains(&self.bound.as_str()) {
            return true;
        }
        let bound = self.bound.to_lowercase();
        if is_near(&bound) || (self.has_near && is_near(&name)) {
            return is_near(&name);
        }
        name == bound
    }
}

/// Why the name of the server, or the page that asks, is not right. A page of another place could use the browser of the
/// person to talk with the gateway.
async fn origin_reason(socket: &Val, state: &Val, world: &World) -> Result<Option<String>> {
    let bound = text(world, state, "bound_host").await?;
    if bound.is_empty() {
        return Ok(None);
    }
    let names = Known {
        public: members(&field(world, state, "trusted_public_hosts").await?),
        has_near: field(world, state, "loopback_companion").await?.is_true(),
        bound,
    };
    let bound = &names.bound;
    let host = header(world, socket, "host").await?;
    if !names.has(&host) {
        let host = if host.is_empty() { "?" } else { &host };
        return Ok(Some(format!("host_mismatch host={host} bound={bound}")));
    }
    let origin = header(world, socket, "origin").await?;
    if origin.is_empty() {
        return Ok(None);
    }
    let wrong = || {
        Ok(Some(format!(
            "origin_mismatch origin={origin} bound={bound}"
        )))
    };
    let Some(address) = address(world, &origin).await? else {
        return wrong();
    };
    if !["http", "https"].contains(&address.scheme.as_str()) {
        // An app and not a page.
        return Ok(None);
    }
    if address.place.is_empty() || !names.has(&address.place) {
        return wrong();
    }
    // A page of another port of this computer is of another program.
    let is_same = address.place.to_lowercase() == host.trim().to_lowercase();
    let is_near = address.host.as_deref().is_some_and(is_near);
    if is_near && !is_same && !is_own_page(&address, state, world).await? {
        return wrong();
    }
    Ok(None)
}

/// The scheme, the host and the port of a page on this computer.
fn near_page(address: &Address) -> Option<(&str, &str, u16)> {
    let usual = match address.scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let host = address.host.as_deref().filter(|host| is_near(host))?;
    let port = address
        .port
        .map(|port| if port == 0 { usual } else { port })?;
    Some((&address.scheme, host, port))
}

/// Whether the page is of this gateway: from its port, from the public address, or from the Desktop app of a developer.
async fn is_own_page(origin: &Address, state: &Val, world: &World) -> Result<bool> {
    let Some(page) = near_page(origin) else {
        return Ok(false);
    };
    let (scheme, host, port) = page;
    if field(world, state, "bound_port").await?.int() == Some(port.into()) {
        return Ok(true);
    }
    let own = Val::tuple([scheme.into(), host.into(), port.into()]);
    let public = field(world, state, "trusted_public_origins").await?;
    if members(&public).iter().any(|page| page.is_equal(&own)) {
        return Ok(true);
    }
    let of_developer = environ::get("HERMES_DESKTOP_DEV_SERVER").unwrap_or_default();
    let of_developer = address(world, &of_developer).await?;
    Ok(of_developer.as_ref().and_then(near_page) == Some(page))
}
