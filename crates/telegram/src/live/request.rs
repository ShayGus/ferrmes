//! The connections of the bot as the library shows them: `HTTPXRequest`.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use super::no_method;
use crate::{
    client::{Connection, Usual},
    net::{Net, Route},
    ways::Ways,
    wire::Limits,
};

const MODULE: &str = "plugins.platforms.telegram.adapter";
/// All ways to Telegram share this time to connect.
const BUDGET: Duration = Duration::from_secs(15);

pub(super) struct RequestObject(pub(super) Arc<Connection<Net>>);

/// A time limit in seconds. `None` of Python is no limit.
pub(super) fn seconds(value: &Val) -> Option<Duration> {
    Duration::try_from_secs_f64(value.number()?).ok()
}

impl RequestObject {
    pub(super) fn new(route: Route, addresses: Vec<Ipv4Addr>, usual: Usual) -> Arc<Self> {
        let ways = Ways::new(move |address| Net::new(&route, address), addresses, BUDGET);
        Arc::new(Self(Arc::new(Connection::new(ways, usual))))
    }

    /// What the library takes when nobody gives other limits.
    pub(super) fn usual() -> Arc<Self> {
        let limit = |seconds| Some(Duration::from_secs(seconds));
        let limits = Limits {
            connect: limit(5),
            read: limit(5),
            write: limit(5),
            pool: limit(1),
        };
        let usual = Usual {
            limits,
            write_files: limit(20),
        };
        Self::new(Route::default(), Vec::new(), usual)
    }
}

impl Object for RequestObject {
    fn class(&self) -> &'static str {
        "telegram.request:HTTPXRequest"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "_client").then_some(Val::None)
    }

    fn has(&self, name: &str) -> bool {
        ["initialize", "shutdown", "parse_json_payload"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "initialize" => world.later(async move {
                    self.0.open();
                    Ok(Val::None)
                }),
                "shutdown" => world.later(async move {
                    self.0.close();
                    Ok(Val::None)
                }),
                "parse_json_payload" => {
                    let payload = args.need(0, "payload")?;
                    let value = serde_json::from_slice(payload.bytes().unwrap_or_default());
                    Val::from_json(value.map_err(|_| {
                        Error::new("telegram.error:TelegramError", "Invalid server response")
                    })?)
                }
                _ => return Err(no_method(self.class(), name)),
            })
        })
    }
}

/// `TelegramAdapter._instrument_polling_request`: Hermes sees each answer to the question for new messages. So it knows
/// that they still arrive.
pub(super) fn watch(args: &Args, world: &World) -> Result {
    let (adapter, request) = (
        args.need(0, "self")?.clone(),
        args.need(1, "request")?.clone(),
    );
    let connection = request.as_object::<RequestObject>();
    let connection = connection
        .ok_or_else(|| Error::new("builtins:TypeError", "it is no request of Telegram"))?;
    let world = world.clone();
    // The connections own the watcher, so it must not own them.
    let own = Arc::downgrade(&connection);
    connection.0.watch(Box::new(move |answer| {
        let (world, adapter, own) = (world.clone(), adapter.clone(), own.upgrade());
        Box::pin(async move {
            let Some(own) = own else { return };
            let seen = async {
                let now = world.name(&format!("{MODULE}:_POLLING_GENERATION_CONTEXT"))?;
                let now = world.call(&now, "get", Args::default()).await?;
                let answer = Val::tuple([answer.status.into(), answer.body.to_vec().into()]);
                let args = Args::new([Val::Object(own), now, answer]);
                world
                    .call(&adapter, "_observe_polling_request_result", args)
                    .await
            };
            if let Err(error) = seen.await {
                tracing::error!("Hermes did not see an answer of Telegram: {error}");
            }
        })
    }));
    Ok(request)
}
