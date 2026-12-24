//! `build_listener_server` of Hermes, and `uvicorn.Config`.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use ferrmes_net::{error::Library, socket::SocketOptions};
use ferrmes_objects::{Args, Dict, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use ipnet::IpNet;

use super::{
    proxies::{self, Behind},
    server::Server,
};
use crate::{
    boundary,
    common::{lock, no_field, seconds},
    record::Record,
};

const LOG: &str = "hermes_cli.web_server_lifecycle";
/// So many clients can wait for a connection.
pub(super) const BACKLOG: i32 = 2048;
/// The largest message of a web socket. The Desktop app sends a whole file in one of them.
pub(super) const MOST: usize = 384 << 20;
/// The pings when the settings say nothing.
const PING: Duration = Duration::from_secs(20);
/// A proxy ends a quiet connection after about this time. A lost client must be found before that.
const MOST_WAIT: Duration = Duration::from_secs(100);

/// `uvicorn.Config`
pub(super) struct Config {
    app: Val,
    /// The proxies whose headers count. `None` when no header counts.
    trusted: Option<Vec<IpNet>>,
    /// The application that answers.
    loaded: Mutex<Option<Val>>,
    pub(super) sockets: SocketOptions,
    /// So long the server waits for its last answers. `None` waits without an end.
    pub(super) last_answers: Option<Duration>,
}

/// `build_listener_server(served_app, host, port, *, auth_required, ws_ping, timeout_graceful_shutdown, lifespan)`
pub(super) async fn build(args: Args, world: &World) -> Result {
    let app = args.need(0, "served_app")?.clone();
    let host = args.text(1, "host")?;
    let must_sign_in = args.need(3, "auth_required")?.is_true();
    let read = world.function("hermes_cli.config:load_config");
    // A broken file of settings must not stop the listener.
    let settings = match world.run(&read, Args::default()).await {
        Ok(Val::Dict(settings)) => settings.get("dashboard").filter(Val::is_true),
        _ => None,
    };
    let settings = match settings {
        Some(Val::Dict(settings)) => settings,
        _ => Arc::default(),
    };
    let pings = match args.named("ws_ping").filter(|pings| !pings.is_none()) {
        Some(Val::Tuple(pings)) => match &pings[..] {
            [after, wait] => seconds(after).zip(seconds(wait)),
            _ => None,
        },
        _ => pings(host, &settings),
    };
    let last_answers = args.named("timeout_graceful_shutdown");
    let config = Arc::new(Config {
        app,
        trusted: must_sign_in.then(|| trusted(&settings)),
        loaded: Mutex::default(),
        sockets: SocketOptions {
            max_message: Some(MOST),
            ping_after: pings.map(|(after, _)| after),
            ping_wait: pings.map(|(_, wait)| wait),
            lost_pings: lost_pings(pings),
            explains_bad_text: false,
            // Hermes compresses only for a client on another computer, or for one behind a login.
            compresses: must_sign_in || !boundary::is_near(host),
            ..SocketOptions::new(Library::Websockets)
        },
        last_answers: last_answers.map_or(Some(Duration::from_secs(3)), seconds),
    });
    let server = Val::object(Server::new(Arc::clone(&config)));
    Ok(Val::tuple([Val::Object(config), server]))
}

/// How often a ping goes out, and how long its answer can take. A client on this computer gets none, and `null` or `0`
/// in the settings turns them off.
fn pings(host: &str, settings: &Dict) -> Option<(Duration, Duration)> {
    if boundary::is_near(host) {
        return None;
    }
    let setting = |name: &str| {
        let number = match settings.get(name) {
            None | Some(Val::Bool(true)) => return Some(PING),
            Some(Val::None | Val::Bool(false)) => return None,
            Some(Val::Text(text)) => text.trim().parse().ok(),
            Some(value) => value.number(),
        };
        match number {
            Some(0.0) => None,
            Some(number) if number < 0.0 || number.is_nan() => Some(PING),
            // A number that is too large never comes.
            Some(number) => Some(Duration::try_from_secs_f64(number).unwrap_or(Duration::MAX / 4)),
            None => Some(PING),
        }
    };
    setting("ws_ping_interval").zip(setting("ws_ping_timeout"))
}

/// A computer that slept answers the next ping, so one lost ping is no proof. But two must fit into the time that a
/// proxy gives.
fn lost_pings(pings: Option<(Duration, Duration)>) -> u8 {
    let fits = |(after, wait): (Duration, Duration)| after + 2 * wait <= MOST_WAIT;
    if pings.is_some_and(fits) { 2 } else { 1 }
}

/// The proxies whose headers count: this computer and those of the settings.
fn trusted(settings: &Dict) -> Vec<IpNet> {
    let entries = match settings.get("trusted_proxies") {
        None | Some(Val::None) => Vec::new(),
        Some(Val::Text(text)) if text.is_empty() => Vec::new(),
        Some(text @ Val::Text(_)) => vec![text],
        Some(Val::List(entries)) => entries.items().clone(),
        Some(Val::Tuple(entries)) => entries.to_vec(),
        Some(other) => {
            tracing::warn!(
                target: LOG,
                "dashboard.trusted_proxies must be a list of IP addresses or CIDR networks; ignoring {}",
                other.repr()
            );
            Vec::new()
        }
    };
    let mut trusted = proxies::near();
    let usual = trusted.len();
    for entry in entries {
        let text = entry.text().map(str::trim).filter(|text| !text.is_empty());
        let Some(text) = text else {
            tracing::warn!(
                target: LOG,
                "Ignoring invalid dashboard.trusted_proxies entry {}; expected an IP address or CIDR network",
                entry.repr()
            );
            continue;
        };
        match proxies::network(text) {
            Some(net) if trusted.contains(&net) => {}
            Some(net) => trusted.push(net),
            None => tracing::warn!(
                target: LOG,
                "Ignoring unsafe dashboard.trusted_proxies entry {}; use a bounded IP address or CIDR network, never \
                 '*' or a /0 network",
                entry.repr()
            ),
        }
    }
    if trusted.len() > usual {
        let shown = trusted.iter().map(|net| {
            let is_one = net.prefix_len() == net.max_prefix_len();
            if is_one {
                net.addr().to_string()
            } else {
                net.to_string()
            }
        });
        let shown: Vec<_> = shown.collect();
        tracing::info!(target: LOG, "Dashboard trusted proxies: {}", shown.join(", "));
    }
    trusted
}

impl Config {
    /// The application that answers, with the proxies in front of it.
    pub(super) fn load(&self) -> Val {
        let mut loaded = lock(&self.loaded);
        let app = loaded.get_or_insert_with(|| match &self.trusted {
            Some(trusted) => Val::object(Behind {
                app: self.app.clone(),
                trusted: trusted.clone(),
            }),
            None => self.app.clone(),
        });
        app.clone()
    }
}

impl Object for Config {
    fn class(&self) -> &'static str {
        "uvicorn.config:Config"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "app" => self.app.clone(),
            "backlog" => BACKLOG.into(),
            "loaded" => lock(&self.loaded).is_some().into(),
            "loaded_app" => lock(&self.loaded).clone()?,
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let is_known = name == "loaded_app";
        if is_known {
            *lock(&self.loaded) = Some(value);
        }
        is_known
    }

    fn has(&self, name: &str) -> bool {
        ["load", "lifespan_class"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "load" => {
                    self.load();
                    Ok(Val::None)
                }
                // The gateway starts and ends the application itself.
                "lifespan_class" => Ok(Record::of(
                    "uvicorn.lifespan.off:LifespanOff",
                    [
                        ("should_exit", false.into()),
                        ("state", Val::Dict(Arc::default())),
                    ],
                )),
                _ => Err(no_field(self.class(), name)),
            }
        })
    }
}
