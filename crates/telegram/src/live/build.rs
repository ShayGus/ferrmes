//! Makes the app and its connections from the settings of Hermes.

use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use super::{
    app::App,
    bot::checked,
    claims::{Claims, object},
    lanes::Lanes,
    no_method,
    request::{RequestObject, seconds},
};
use crate::{
    client::{Settings, Usual},
    net::Route,
    wire::Limits,
};

const NETWORK: &str = "plugins.platforms.telegram.telegram_network";
const POOL: &str = "plugins.platforms.telegram.telegram_pool";
const LIMITS: &str = "gateway.platforms._http_client_limits:platform_httpx_limits";

/// The TLS settings with only the older key exchange. Some networks drop the larger first message of the new one.
struct Classic;

impl Object for Classic {
    fn class(&self) -> &'static str {
        "ssl:SSLContext"
    }
}

/// `_classic_key_exchange_context`
pub(super) fn classic() -> Val {
    Val::object(Classic)
}

fn part(value: &Val, name: &str) -> Val {
    let part = object(value).ok().and_then(|value| value.get(name));
    part.unwrap_or_default()
}

fn count(value: &Val) -> Option<usize> {
    usize::try_from(value.int()?).ok()
}

/// `build_ptb_requests`: the connections for messages, and those for the questions for new messages.
pub(super) async fn requests(args: Args, world: &World) -> Result {
    let run = async |name: &str, args: Args| world.run(&world.name(name)?, args).await;
    let kwargs = run(&format!("{NETWORK}:ptb_request_kwargs"), Args::default()).await?;
    let Val::Dict(kwargs) = kwargs else {
        return Err(Error::new(
            "builtins:TypeError",
            "the time limits are no dictionary",
        ));
    };
    let get = |name: &str| kwargs.get(name).unwrap_or_default();
    let limit = |name: &str| seconds(&get(name));
    let usual = Usual {
        limits: Limits {
            connect: limit("connect_timeout"),
            read: limit("read_timeout"),
            write: limit("write_timeout"),
            pool: limit("pool_timeout"),
        },
        write_files: limit("media_write_timeout"),
    };
    let proxy = args
        .named("proxy_url")
        .filter(|proxy| proxy.is_true())
        .map(Val::to_text);
    let addresses = match (&proxy, args.named("fallback_ips")) {
        (None, Some(ips)) => {
            run(
                &format!("{NETWORK}:_cap_fallback_ips"),
                Args::new([ips.clone()]),
            )
            .await?
        }
        _ => Val::None,
    };
    let addresses: Vec<Ipv4Addr> = match &addresses {
        Val::List(all) => {
            let all = all.items();
            all.iter()
                .filter_map(|ip| ip.text()?.parse().ok())
                .collect()
        }
        _ => Vec::new(),
    };
    let mut route = Route {
        proxy,
        is_classic: args
            .named("verify")
            .is_some_and(|verify| verify.as_object::<Classic>().is_some()),
        most: count(&get("connection_pool_size")),
        ..Route::default()
    };
    let mut of_updates = route.clone();
    let base = run(LIMITS, Args::default()).await?;
    if !base.is_none() {
        let limits = Args::default()
            .with("max_connections", get("connection_pool_size"))
            .with(
                "max_keepalive_connections",
                part(&base, "max_keepalive_connections"),
            )
            .with("keepalive_expiry", part(&base, "keepalive_expiry"));
        let limits = run("httpx:Limits", limits).await?;
        let paths = Args::new([limits]).with("paths", addresses.len() + 1);
        let pool = run(&format!("{POOL}:fd_bounded_limits"), paths).await?;
        let expiry = seconds(&part(&base, "keepalive_expiry"));
        let idle = format!("{NETWORK}:getupdates_keepalive_connections");
        let idle = run(&idle, Args::default()).await?;
        route = Route {
            most: count(&part(&pool, "max_connections")),
            idle: count(&part(&pool, "max_keepalive_connections")),
            expiry,
            ..route
        };
        of_updates = Route {
            idle: count(&idle),
            ..route.clone()
        };
    }
    let request = |route| Val::Object(RequestObject::new(route, addresses.clone(), usual) as _);
    Ok(Val::tuple([request(route), request(of_updates)]))
}

/// `Application.builder()`: the settings of the next app. It can make more than one app.
#[derive(Default)]
struct Builder(Mutex<Plan>);

#[derive(Clone, Default)]
struct Plan {
    token: String,
    base: Option<String>,
    base_files: Option<String>,
    is_local: bool,
    request: Val,
    updates: Val,
    lanes: Val,
    adapter: Val,
}

pub(super) fn builder() -> Val {
    Val::object(Builder::default())
}

impl Builder {
    fn plan(&self) -> std::sync::MutexGuard<'_, Plan> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn build(&self, world: &World) -> Result {
        const HOST: &str = "https://api.telegram.org";
        let plan = self.plan().clone();
        let settings = Settings {
            token: plan.token,
            base: plan.base.unwrap_or_else(|| format!("{HOST}/bot")),
            base_files: plan
                .base_files
                .unwrap_or_else(|| format!("{HOST}/file/bot")),
            is_local: plan.is_local,
        };
        let request = |given: &Val| {
            given
                .as_object::<RequestObject>()
                .unwrap_or_else(RequestObject::usual)
        };
        let bot = checked(settings, &request(&plan.updates), &request(&plan.request))?;
        let lanes = plan.lanes.as_object::<Lanes>();
        let lanes = lanes.unwrap_or_else(|| Arc::new(Lanes::new(1, Val::None)));
        let claims = Claims::new(plan.adapter, world).await?;
        Ok(Val::Object(App::new(bot, lanes, claims) as _))
    }
}

const STEPS: [&str; 9] = [
    "token",
    "application_class",
    "base_url",
    "base_file_url",
    "local_mode",
    "request",
    "get_updates_request",
    "concurrent_updates",
    "build",
];

impl Object for Builder {
    fn class(&self) -> &'static str {
        "telegram.ext:ApplicationBuilder"
    }

    fn has(&self, name: &str) -> bool {
        STEPS.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "build" {
                return self.build(world).await;
            }
            if !self.has(name) {
                return Err(no_method(self.class(), name));
            }
            let value = args.items.first().cloned().unwrap_or_default();
            {
                let mut plan = self.plan();
                match name {
                    "token" => plan.token = value.to_text(),
                    "base_url" => plan.base = Some(value.to_text()),
                    "base_file_url" => plan.base_files = Some(value.to_text()),
                    "local_mode" => plan.is_local = value.is_true(),
                    "request" => plan.request = value,
                    "get_updates_request" => plan.updates = value,
                    "concurrent_updates" => plan.lanes = value,
                    // The class is always the one of Hermes. Its arguments have the adapter.
                    _ => {
                        if let Some(Val::Dict(more)) = args.get(1, "kwargs") {
                            plan.adapter = more.get("adapter").unwrap_or_default();
                        }
                    }
                }
            }
            Ok(Val::Object(self))
        })
    }
}

/// `PerChatUpdateProcessor(most, adopt=...)`
pub(super) fn lanes(args: &Args) -> Result {
    let most = args.need(0, "max_concurrent_updates")?;
    let most = count(most)
        .unwrap_or(1)
        .min(tokio::sync::Semaphore::MAX_PERMITS);
    let adopt = args.get(1, "adopt").cloned().unwrap_or_default();
    Ok(Val::object(Lanes::new(most, adopt)))
}
