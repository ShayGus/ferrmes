//! The connections to Telegram: the address that the next request takes, and the end of old connections.
//!
//! A request first goes to the address that worked last, then to the known IPv4 addresses, and at the end to the name
//! of the server. The connections to one address close when nothing uses them any more.

use serde_json::{Value, json};

use super::{
    Done,
    network::{HOST, MAY_BE_SENT, NOT_SENT, here, to_address, with_wait},
    start::nested,
    tasks::event_loop,
};
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner, plain},
        values::{Object, Tuple},
    },
};

const POOLS: &str = "plugins.platforms.telegram.telegram_pool";
const RELEASE: &str = "plugins.platforms.telegram.telegram_pool:PoolGeneration.handle_async_request.<locals>.release_once";
const CLOSE_LATE: &str =
    "plugins.platforms.telegram.telegram_pool:PoolGeneration.retire.<locals>.<lambda>";
/// The connections to the name of the server.
const MAIN: &str = "_primary";
/// The connections to each address.
const OTHERS: &str = "_fallbacks";
/// The address that worked last.
const GOOD: &str = "_sticky_ip";
const LAST_FAULT: &str = "_last_failure";

/// A name of the module with the connections.
fn pools(name: &str) -> String {
    format!("{POOLS}:{name}")
}

/// An IPv4 address, or `None` for the name of the server.
type Way = Option<String>;

fn shown(way: &Way) -> &str {
    way.as_deref().unwrap_or(HOST)
}

/// The way that worked last, if there is one.
fn good_way(value: Value) -> Option<Way> {
    match value {
        Value::Null => Some(None),
        Value::String(address) => Some(Some(address)),
        _ => None,
    }
}

/// All ways, the best one first. A broken IPv6 address gives no error, only a long wait, so the name comes last.
fn order(good: Option<Way>, addresses: Vec<String>) -> Vec<Way> {
    let mut order: Vec<Way> = good.into_iter().collect();
    for way in addresses.into_iter().map(Some).chain([None]) {
        if !order.contains(&way) {
            order.push(way);
        }
    }
    order
}

/// The part of the time for one way. The first one gets the most, and the others get the same.
#[expect(clippy::cast_precision_loss, reason = "there are only a few ways")]
fn share(rest: f64, count: usize, index: usize) -> f64 {
    let (left, part) = (count - index, rest / (count - index) as f64);
    if index == 0 && left > 1 {
        rest - part
    } else {
        part
    }
}

/// The ways of one client to the server.
struct Ways<'a> {
    it: Live<'a>,
}

impl<'a> Ways<'a> {
    async fn send(&self, request: &Live<'a>) -> Done<Live<'a>> {
        let near = &self.it;
        let host: String = request.field("url.host").await?;
        let addresses: Vec<String> = near.field("_fallback_ips").await?;
        if host != HOST || addresses.is_empty() {
            let main = near.part_of("_get_primary", ()).await?;
            let answer = match main.part_of("handle_async_request", [request]).await {
                Err(error) if is_maybe_sent(near, &error).await? => {
                    near.call::<()>("_reset_primary", [main]).await?;
                    return Err(error);
                }
                answer => answer?,
            };
            let close = Object::argument("self._reset_primary");
            return self.watched(answer, json!([close, main])).await;
        }
        self.walk(request, order(self.good().await?, addresses))
            .await
    }

    async fn good(&self) -> Done<Option<Way>> {
        Ok(good_way(self.it.field(GOOD).await?))
    }

    /// Tries one way after the other, until Telegram answers.
    async fn walk(&self, request: &Live<'a>, order: Vec<Way>) -> Done<Live<'a>> {
        let near = &self.it;
        let time = async || near.function::<f64>(&here("time.monotonic"), ()).await;
        let start = time().await?;
        let most: Option<f64> = near.field("_connect_budget").await?;
        let (mut faults, mut last) = (Vec::new(), None);
        for (index, way) in order.iter().enumerate() {
            let mut wish = request.clone();
            if let Some(most) = most {
                let wait = share(most - (time().await? - start), order.len(), index);
                if wait <= 0.0 && last.is_some() {
                    // The caller has its own limit. It must see the real error before that.
                    break;
                }
                wish = with_wait(&wish, wait).await?;
            }
            let pool = match way {
                None => near.part_of("_get_primary", ()).await?,
                Some(address) => {
                    wish = to_address(&wish, address).await?;
                    near.part_of("_get_fallback", [address]).await?
                }
            };
            match caught(pool.part_of("handle_async_request", [&wish]).await)? {
                Ok(answer) => {
                    self.note_good(way).await?;
                    let close = Object::argument("self._retire_path");
                    return self.watched(answer, json!([close, way, pool])).await;
                }
                Err(error) => {
                    self.note_fault(way, &pool, &error, &mut faults).await?;
                    last = Some(error);
                }
            }
        }
        let Some(last) = last else {
            let text = "All Telegram fallback IPs exhausted but no error was recorded";
            return Err(HermesError::new("builtins:RuntimeError", text));
        };
        let reason = if faults.len() == order.len() {
            "unreachable via all paths"
        } else {
            "connect budget exhausted before all paths were tried"
        };
        warn(reason, &faults);
        Err(last)
    }

    /// An answer whose connections close when the rest of it does not come.
    async fn watched(&self, answer: Live<'a>, close: Value) -> Done<Live<'a>> {
        let stream = answer.part("stream").await?;
        let close = nested("functools:partial", &close);
        let watched = nested(&here("_RetireOnReadFailure"), &json!([stream, close]));
        answer.set("stream", watched).await?;
        Ok(answer)
    }

    async fn note_good(&self, way: &Way) -> Done<()> {
        let near = &self.it;
        let fault: Option<Tuple<(String, String)>> = near.field(LAST_FAULT).await?;
        if let Some(Tuple {
            items: (failed, fault),
        }) = fault
        {
            near.set(LAST_FAULT, None::<()>).await?;
            let way = shown(way);
            tracing::info!(
                "[Telegram] Telegram API transport recovered via {way} after {failed} failed: {fault}"
            );
        }
        if self.good().await?.as_ref() == Some(way) {
            return Ok(());
        }
        let keep = async {
            near.set(GOOD, way).await?;
            if let Some(address) = way {
                tracing::info!(
                    "[Telegram] Using sticky IPv4 Telegram API path {address} (dual-stack hostname tried last — #87015)"
                );
            }
            Ok(())
        };
        near.hold("_sticky_lock", keep).await
    }

    /// Notes that a way did not work. The error comes back when the next way must not be tried.
    async fn note_fault(
        &self,
        way: &Way,
        pool: &Live<'a>,
        error: &HermesError,
        faults: &mut Vec<(String, String)>,
    ) -> Done<()> {
        let near = &self.it;
        if is_maybe_sent(near, error).await? {
            near.call::<()>("_retire_path", (way, pool)).await?;
        }
        let describe = near.other(&here("_describe_transport_error"));
        if !is_not_sent(near, error).await? {
            if !faults.is_empty() {
                let (way, text) = (shown(way), describe.call::<String>("", [error]).await?);
                let reason = format!("failed on {way} ({text}) after earlier paths failed");
                warn(&reason, faults);
            }
            return Err(error.clone());
        }
        let text: String = describe.call("", [error]).await?;
        let fault = (shown(way).to_owned(), text.clone());
        near.set(LAST_FAULT, Tuple { items: &fault }).await?;
        faults.push(fault);
        if self.forget_good(way).await? {
            tracing::info!(
                "[Telegram] Sticky Telegram path {} failed; re-walking IPv4 literals before the hostname",
                shown(way)
            );
        }
        if let Some(address) = way {
            tracing::info!("[Telegram] IPv4 Telegram API IP {address} failed: {text}");
            near.call("_reset_fallback", (address, pool)).await
        } else {
            near.call::<()>("_reset_primary", [pool]).await?;
            tracing::info!("[Telegram] Dual-stack api.telegram.org path failed ({text})");
            Ok(())
        }
    }

    /// Says if this was the way that worked last. The next request does not start with it.
    async fn forget_good(&self, way: &Way) -> Done<bool> {
        if self.good().await?.as_ref() != Some(way) {
            return Ok(false);
        }
        let forget = self.it.set(GOOD, Object::name(&here("_UNSET")));
        self.it.hold("_sticky_lock", forget).await?;
        Ok(true)
    }

    /// The connections of a way that are in use now.
    async fn now(&self, way: &Way) -> Done<Option<Live<'a>>> {
        match way {
            None => self.it.child(MAIN).await,
            Some(address) => self.it.make(&format!("{OTHERS}.get"), [address]).await,
        }
    }

    async fn is_now(&self, way: &Way, pool: &Live<'a>) -> Done<bool> {
        match self.now(way).await? {
            Some(now) => now.same(pool).await,
            None => Ok(false),
        }
    }

    /// Takes the connections of a way out of use, after an error that came when Telegram could have the request. A late
    /// error of older connections changes nothing.
    async fn retire(&self, way: &Way, pool: &Live<'a>) -> Done<()> {
        if !self.is_now(way, pool).await? {
            return Ok(());
        }
        self.forget_good(way).await?;
        match way {
            None => self.it.call::<()>("_reset_primary", [pool]).await?,
            Some(address) => {
                let place = (address, pool);
                self.it.call::<()>("_reset_fallback", place).await?;
            }
        }
        tracing::info!(
            "[Telegram] Retired the {} pool after a failure past the request write",
            shown(way)
        );
        Ok(())
    }

    /// Takes all connections out of use. One that hangs at its end must not keep the others open.
    async fn close(&self) -> Done<()> {
        let near = &self.it;
        let mut old = Vec::new();
        let main = async {
            old.extend(near.child(MAIN).await?);
            near.set(MAIN, None::<()>).await
        };
        near.hold("_primary_lock", main).await?;
        let others = async {
            let all = nested(
                "builtins:dict.values",
                &json!([Object::argument("self._fallbacks")]),
            );
            let all = near.other("builtins:list").part_of("", [all]).await?;
            for number in 0..all.length().await? {
                old.extend(all.item(number).await?);
            }
            near.call(&format!("{OTHERS}.clear"), ()).await
        };
        near.hold::<()>("_fallback_lock", others).await?;
        for pool in &old {
            pool.call::<()>("mark_retired", ()).await?;
        }
        let mut ends = Vec::new();
        for pool in &old {
            ends.extend(pool.later("retire", ()).await?);
        }
        near.function::<Value>("asyncio:gather", ends).await?;
        Ok(())
    }
}

fn warn(reason: &str, faults: &[(String, String)]) {
    let faults = faults.iter().map(|(way, fault)| format!("{way} ({fault})"));
    let faults = faults.collect::<Vec<_>>().join("; ");
    tracing::warn!("[Telegram] Telegram API {reason}: {faults}");
}

async fn is_maybe_sent(near: &Live<'_>, error: &HermesError) -> Done<bool> {
    let classes = MAY_BE_SENT.map(here);
    is_a(near, error, &classes.each_ref().map(String::as_str)).await
}

async fn is_not_sent(near: &Live<'_>, error: &HermesError) -> Done<bool> {
    let classes = NOT_SENT.map(here);
    is_a(near, error, &classes.each_ref().map(String::as_str)).await
}

/// Lets the end of some connections go on alone. The module holds the task until it is done.
async fn go_on(near: &Live<'_>, work: impl serde::Serialize) -> Done<()> {
    let task = near.other(&pools("asyncio.ensure_future"));
    let task = task.later("", [work]).await?.ok_or_else(for_python)?;
    let all = near.other(&pools("_close_tasks"));
    all.call::<()>("add", [&task]).await?;
    let forget = Object::name(&pools("_close_tasks.discard"));
    task.call("add_done_callback", [forget]).await
}

/// Closes the connections that no request uses, but that the library still counts. A proxy can leave such ones.
async fn close_unused(transport: &Live<'_>) -> Done<()> {
    let Some(pool) = transport.child("_pool").await? else {
        return Ok(());
    };
    let Some(requests) = pool.child("_requests").await? else {
        return Ok(());
    };
    let list = transport.other("builtins:list");
    let requests = list.part_of("", [requests]).await?;
    let mut used = Vec::new();
    for number in 0..requests.length().await? {
        if let Some(request) = requests.item(number).await? {
            used.extend(request.child("connection").await?);
        }
    }
    let Some(all) = pool.child("connections").await? else {
        return Ok(());
    };
    let all = list.part_of("", [all]).await?;
    'all: for number in 0..all.length().await? {
        let Some(connection) = all.item(number).await? else {
            continue;
        };
        for one in &used {
            if one.same(&connection).await? {
                continue 'all;
            }
        }
        if connection.call::<bool>("is_idle", ()).await?
            || connection.call::<bool>("is_closed", ()).await?
        {
            continue;
        }
        let shown: String = connection.call("info", ()).await?;
        tracing::debug!("[Telegram] Closing unowned pool connection {shown}");
        go_on(transport, connection.later("aclose", ()).await?).await?;
    }
    Ok(())
}

/// Sends a request and counts it until its answer is read.
async fn counted<'a>(near: &Live<'a>, request: &Live<'a>) -> Done<Live<'a>> {
    let count: i64 = near.field("_active").await?;
    near.set("_active", count + 1).await?;
    let answer = match near.part_of("_inner.handle_async_request", [request]).await {
        Ok(answer) => answer,
        Err(error) => {
            close_unused(&near.part("_inner").await?).await?;
            near.call::<()>("_release", ()).await?;
            return Err(error);
        }
    };
    let is_done = json!({"self": near, "is_done": nested("builtins:list", &json!([]))});
    let end = near.callback(RELEASE, is_done, &[]).await?;
    let stream = answer.part("stream").await?;
    let stream = nested(&pools("_LeasedStream"), &json!([stream, end]));
    answer.set("stream", stream).await?;
    Ok(answer)
}

/// Closes the connections, once.
async fn close_pool(near: &Live<'_>) -> Done<()> {
    if near.field("_closed").await? {
        return Ok(());
    }
    near.set("_closed", true).await?;
    if let Some(timer) = near.child("_grace").await? {
        timer.call::<()>("cancel", ()).await?;
        near.set("_grace", None::<()>).await?;
    }
    if let Err(error) = near.call::<()>("_inner.aclose", ()).await {
        let classes = [
            "builtins:OSError",
            "builtins:RuntimeError",
            &pools("httpx.HTTPError"),
        ];
        if !is_a(near, &error, &classes).await? {
            return Err(error);
        }
        tracing::debug!("[Telegram] Error closing retired Telegram pool: {error}");
    }
    Ok(())
}

/// Closes the connections when nothing uses them, but not later than after a long time.
async fn retire_pool(near: &Live<'_>) -> Done<()> {
    near.call::<()>("mark_retired", ()).await?;
    if near.field::<i64>("_active").await? <= 0 {
        return near.call("_close", ()).await;
    }
    if near.child("_grace").await?.is_some() {
        return Ok(());
    }
    let close = near
        .callback(CLOSE_LATE, json!({"self": near}), &[])
        .await?;
    let late = (Object::name(&pools("RETIRE_GRACE_S")), close);
    let timer = event_loop(near).await?.later("call_later", late).await?;
    near.set("_grace", timer).await
}

/// The limits of the library, so that all connections to Telegram use only a part of what the program may open.
async fn limits_for(limits: Live<'_>, paths: i64) -> Done<Live<'_>> {
    let open: Option<i64> = limits.function(&pools("_nofile_soft_limit"), ()).await?;
    let wished: Option<i64> = limits.field("max_connections").await?;
    let (Some(open), Some(wished)) = (open, wished) else {
        return Ok(limits);
    };
    // There are two clients, and Telegram gets a quarter.
    let most = (open / 4 / (2 * paths.max(1))).max(4);
    if wished <= most {
        return Ok(limits);
    }
    tracing::info!(
        "[Telegram] HTTP pool capped at {most} connections per path (requested {wished}; RLIMIT_NOFILE {open}, {paths} paths)"
    );
    let kept: Option<i64> = limits.field("max_keepalive_connections").await?;
    let named = json!({
        "max_connections": most, "max_keepalive_connections": kept.map_or(most, |kept| kept.min(most)),
        "keepalive_expiry": limits.field::<Value>("keepalive_expiry").await?,
    });
    limits
        .other(&pools("httpx.Limits"))
        .part_of_named("", (), named)
        .await
}

/// New connections with the settings of the client.
async fn new_pool<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let settings = near.part("_transport_kwargs").await?;
    let fields: Vec<String> = near.function("builtins:list", [&settings]).await?;
    let named = fields.into_iter().map(|name| {
        let value = nested("operator:getitem", &json!([settings, name]));
        (name, value)
    });
    let class = near.other(&here("PoolGeneration"));
    class.part_of_named("", (), named.collect()).await
}

macro_rules! ways {
    ($name:literal, |$ways:ident, $call:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(
            concat!("plugins.platforms.telegram.telegram_network:TelegramFallbackTransport.", $name),
            |call $(, $param: $type)*| async {
                let ($call, $ways) = (call, Ways { it: Live::argument(call, "self") });
                $work
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    ways!("_get_primary", |ways, _call| {
        let near = &ways.it;
        let work = async {
            if let Some(pool) = near.child(MAIN).await? {
                return Ok(pool);
            }
            let pool = new_pool(near).await?;
            near.set(MAIN, &pool).await?;
            Ok(pool)
        };
        near.hold("_primary_lock", work).await
    }),
    ways!("_get_fallback", |ways, _call, ip: String| {
        let near = &ways.it;
        let work = async {
            if let Some(pool) = ways.now(&Some(ip.clone())).await? {
                return Ok(pool);
            }
            let pool = new_pool(near).await?;
            near.put(OTHERS, &ip, &pool).await?;
            Ok(pool)
        };
        near.hold("_fallback_lock", work).await
    }),
    ways!("_reset_primary", |ways, call| {
        // The broken connections still hold their sockets. The next request must not get them.
        let pool = Live::argument(call, "transport");
        let work = async {
            let is_now = ways.is_now(&None, &pool).await?;
            if is_now {
                ways.it.set(MAIN, None::<()>).await?;
            }
            Ok(is_now)
        };
        if ways.it.hold("_primary_lock", work).await? {
            pool.call::<()>("retire", ()).await?;
        }
        Ok::<_, HermesError>(())
    }),
    ways!("_reset_fallback", |ways, call, ip: String| {
        let (pool, way) = (Live::optional(call, "transport"), Some(ip));
        let work = async {
            let Some(now) = ways.now(&way).await? else {
                return Ok(None);
            };
            if let Some(pool) = &pool
                && !now.same(pool).await?
            {
                return Ok(None);
            }
            ways.it
                .call::<()>(&format!("{OTHERS}.__delitem__"), [&way])
                .await?;
            Ok(Some(now))
        };
        if let Some(pool) = ways.it.hold("_fallback_lock", work).await? {
            pool.call::<()>("retire", ()).await?;
        }
        Ok::<_, HermesError>(())
    }),
    plain!(
        "plugins.platforms.telegram.telegram_network:TelegramFallbackTransport._attempt_order",
        &[GOOD, "_fallback_ips"],
        |call| order(
            good_way(call.need(GOOD).unwrap_or_default()),
            call.need("_fallback_ips")?
        )
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:TelegramFallbackTransport._connect_share",
        &["_connect_budget", ":time.monotonic()"],
        |call, order: Vec<Value>, index: usize, walk_started: f64| match call
            .need::<f64>("_connect_budget")
        {
            Some(most) => share(
                most - (call.need::<f64>(":time.monotonic()")? - walk_started),
                order.len(),
                index
            ),
            None => 0.0,
        }
    ),
    ways!("handle_async_request", |ways, call| ways
        .send(&Live::argument(call, "request"))
        .await),
    ways!("_retire_path", |ways, call, ip: Way| ways
        .retire(&ip, &Live::argument(call, "transport"))
        .await),
    ways!("aclose", |ways, _call| ways.close().await),
    flow!(
        "plugins.platforms.telegram.telegram_pool:_spawn",
        |call| async { go_on(&Live::name(call, POOLS), Object::argument("coro")).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:_nofile_soft_limit",
        |call| async {
            let limits = Live::name(call, "resource:getrlimit");
            let limits =
                limits.call::<Tuple<(i64, i64)>>("", [Object::name("resource:RLIMIT_NOFILE")]);
            match limits.await {
                // Windows has no such limit.
                Err(error) if error.is("builtins:ModuleNotFoundError") => Ok(None),
                limits => limits.map(|limits| Some(limits.items.0).filter(|most| *most > 0)),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:fd_bounded_limits",
        |call, paths: i64| async { limits_for(Live::argument(call, "limits"), paths).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:_close_unowned_connections",
        |call| async { close_unused(&Live::argument(call, "transport")).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration.handle_async_request",
        |call| async {
            counted(
                &Live::argument(call, "self"),
                &Live::argument(call, "request"),
            )
            .await
        }
    ),
    inner!(RELEASE, |call| async {
        let is_done = Live::argument(call, "is_done");
        if is_done.length().await? == 0 {
            is_done.call::<()>("append", [true]).await?;
            Live::argument(call, "self")
                .call::<()>("_release", ())
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration._release",
        &["_active", "_retired"],
        |call| async {
            let near = Live::argument(call, "self");
            let count = call.need::<i64>("_active").ok_or_else(for_python)? - 1;
            near.set("_active", count).await?;
            if count <= 0 && call.need("_retired").ok_or_else(for_python)? {
                go_on(&near, near.later("_close", ()).await?).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration._close",
        |call| async { close_pool(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration.mark_retired",
        |call| async { Live::argument(call, "self").set("_retired", true).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration.retire",
        |call| async { retire_pool(&Live::argument(call, "self")).await }
    ),
    inner!(CLOSE_LATE, |call| async {
        let near = Live::argument(call, "self");
        go_on(&near, near.later("_close", ()).await?).await
    }),
    flow!(
        "plugins.platforms.telegram.telegram_pool:PoolGeneration.aclose",
        |call| async { Live::argument(call, "self").call::<()>("retire", ()).await }
    ),
];
