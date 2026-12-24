//! The web address of a profile that has no port of its own. It is a part of `gateway/platforms/shared_ingress.py` of
//! Hermes.
//!
//! The default profile has the one web server of the gateway. The bots of the other profiles get their requests from
//! it, under `/p/<profile>/`. A profile without such a bot never gets the bot of another profile. The server itself
//! belongs to another part of the port.

use serde_json::{Value, json};

use super::{
    adapters::{get, method},
    source::App,
};
use crate::{
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, to_text},
    },
};

const PROFILE: &str = ".adapter._shared_listener_profile";
/// Writes something to the file with the state of the gateway.
const NOTE: &str = "_write_runtime_status_safe";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.shared_ingress:is_wildcard_host",
        &[],
        |call| Some(is_everywhere(&call.get("host")?)?.into()),
    ),
    Rule::plain(
        "gateway.platforms.shared_ingress:shared_ingress_profile",
        &[PROFILE],
        |call| {
            let profile: Value = call.need(PROFILE).unwrap_or_default();
            Some(if is_true(&profile) {
                Answer::of(&Object::argument("adapter._shared_listener_profile"))?
            } else {
                Value::Null.into()
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.shared_ingress:listener_base_url",
        &[],
        |call| Some(address(&call.get("host")?, &call.get("port")?)?.into()),
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:shared_listener_base",
        &[],
        |call| {
            Box::pin(async move {
                Some(match server(&Live::argument(&call, "runner")).await {
                    Ok(Some((host, port))) => address(&host, &port)?.into(),
                    Ok(None) => Value::Null.into(),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:publish_shared_ingress",
        &[PROFILE, ".adapter.platform.value"],
        |call| {
            Box::pin(async move {
                let path: String = call.get("ingress_path")?;
                let profile = to_text(&call.need(PROFILE).unwrap_or_default())?;
                let app: Option<String> = call.maybe(".adapter.platform.value").ok()?;
                let app = app.unwrap_or_else(|| "adapter".to_owned());
                let adapter = Live::argument(&call, "adapter");
                Some(Answer::result(
                    publish(&adapter, &app, &profile, &path).await,
                ))
            })
        },
    ),
    function!(
        "gateway.platforms.shared_ingress:bind_listener",
        &[],
        |call| listen(&call).await.map(|server| json!(server))
    ),
    function!(
        "gateway.platforms.shared_ingress:dispatch_profile_ingress",
        &[],
        |call| pass_on(&call).await.map(|answer| json!(answer))
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:shared_ingress_apps",
        &[],
        |call| {
            Box::pin(async move {
                let profile: Option<String> = call.get("profile")?;
                let runner = Live::argument(&call, "runner");
                let bots = bots_of(&runner, &profile.unwrap_or_default()).await;
                Some(Answer::result(bots.map(|bots| json!(bots))))
            })
        },
    ),
];

/// Whether a server with this host listens on all addresses. `None` is a host that only Python can read.
fn is_everywhere(host: &Value) -> Option<bool> {
    let host = match host {
        Value::Null => String::new(),
        host => to_text(host)?,
    };
    Some(["", "0.0.0.0", "::", "*"].contains(&strip(&host)))
}

/// The address for a program on this computer.
fn address(host: &Value, port: &Value) -> Option<String> {
    let mut host = if is_everywhere(host)? {
        "127.0.0.1".to_owned()
    } else {
        to_text(host)?
    };
    if host.contains(':') && !host.starts_with('[') {
        host = format!("[{host}]");
    }
    let port = if is_true(port) {
        to_text(port)?
    } else {
        "0".to_owned()
    };
    Some(format!("http://{host}:{port}"))
}

/// The host and the port of the web server of the default profile.
async fn server(runner: &Live<'_>) -> Result<Option<(Value, Value)>, HermesError> {
    let adapters = runner.child("adapters").await?;
    for app in ["api_server", "webhook"] {
        let app = json!(App(app.to_owned()));
        if let Some(adapter) = get(adapters.as_ref(), &app).await? {
            let field = async |name| adapter.known_field::<Value>(name).await;
            let host = field("_host").await?.unwrap_or_default();
            return Ok(Some((host, field("_port").await?.unwrap_or_default())));
        }
    }
    Ok(None)
}

/// Gives the web program of a bot to the server, and writes down its address.
async fn publish(
    adapter: &Live<'_>,
    app: &str,
    profile: &str,
    path: &str,
) -> Result<(), HermesError> {
    let web = Live::other(
        adapter,
        "gateway.platforms.shared_ingress:shared_listener_base",
    );
    let program = Object::argument("app");
    let freeze = adapter.other("operator:methodcaller");
    if let Some(freeze) = freeze.make("", json!(["freeze"])).await? {
        freeze.make("", json!([program])).await?;
    }
    adapter.set("_shared_ingress_app", &program).await?;
    let runner = adapter.child("gateway_runner").await?;
    let server: Option<String> = web.call("", json!([runner])).await?;
    let prefix = format!("/p/{profile}");
    let base = format!("{}{prefix}", server.as_deref().unwrap_or_default());
    adapter.set("_shared_ingress_base", &base).await?;
    let url = format!("{base}{path}");
    adapter.set("_shared_ingress_url", &url).await?;
    if server.is_some() {
        tracing::info!(
            "[{app}] profile '{profile}' is served on the default profile's shared listener: {url} \
             (point the vendor's callback URL at this path behind your public host)"
        );
    } else {
        tracing::warn!(
            "[{app}] profile '{profile}' is in shared-listener mode but the default profile has no live api_server \
             or webhook listener yet; it will be reachable at <listener>{prefix}{path} once one is up"
        );
    }
    if let Some(write) = method(Some(adapter), NOTE).await? {
        let named = json!({"ingress_url": url});
        write
            .make_named("", json!(["shared_ingress"]), named)
            .await?;
    }
    Ok(())
}

/// Starts the web server of a bot. In a profile without a port of its own, the server of the default profile gets the
/// web program, and this function gives nothing.
async fn listen<'a>(call: &'a Call) -> Result<Option<Live<'a>>, HermesError> {
    let adapter = Live::argument(call, "adapter");
    let app = adapter.given("app");
    let mine = |name: &str| adapter.other(&format!("gateway.platforms.shared_ingress:{name}"));
    let profile: Value = mine("shared_ingress_profile").call("", [&adapter]).await?;
    if is_true(&profile) {
        let args = (&adapter, app, adapter.given("ingress_path"));
        mine("publish_shared_ingress").run("", args).await?;
        return Ok(None);
    }
    let mut named = json!({});
    let log = adapter.given_or_none("access_log");
    let usual = adapter.other("builtins:Ellipsis");
    let is_usual = match &log {
        Some(log) => log.same(&usual).await?,
        None => false,
    };
    if !is_usual {
        named["access_log"] = json!(log);
    }
    let server = adapter.other("aiohttp.web:AppRunner");
    let server = server.part_of_named("", [app], named).await?;
    server.run("setup", ()).await?;
    let (host, port): (Value, Value) = (
        call.get("host").unwrap_or_default(),
        call.get("port").unwrap_or_default(),
    );
    let again: Value = call.get("reuse_address").unwrap_or_default();
    let site = adapter.other("aiohttp.web:TCPSite");
    let site = site.part_of_named("", (&server, &host, &port), json!({"reuse_address": again}));
    if let Err(error) = site.await?.run("start", ()).await {
        server.run("cleanup", ()).await?;
        return Err(error);
    }
    // With the port 0, the system chose one.
    let places: Value = server.field("addresses").await?;
    let mut places = places.as_array().into_iter().flatten();
    let real = places.find_map(|place| place["$tuple"].get(1));
    let port = real.cloned().unwrap_or(port);
    let base: Value = mine("listener_base_url").call("", (host, port)).await?;
    adapter.set("_bound_listener_base", &base).await?;
    if let Some(write) = method(Some(&adapter), NOTE).await? {
        let named = json!({"listener_base": base});
        write.run_named("", ["listener"], named).await?;
    }
    Ok(Some(server))
}

/// Gives a request for `/p/<profile>/<path>` to the bot of this profile that has the path.
async fn pass_on<'a>(call: &'a Call) -> Result<Option<Live<'a>>, HermesError> {
    let runner = Live::argument(call, "runner");
    let request = runner.given("request");
    let profile: Option<String> = call.get("profile").unwrap_or_default();
    let find = "gateway.platforms.shared_ingress:shared_ingress_apps";
    let find = runner.other(find).part_of("", (&runner, &profile));
    let bots = find.await?.items().await?;
    let is_paused = runner.other("gateway.run_runtime:profile_parked");
    if bots.is_empty() && is_paused.says("", (&runner, &profile)).await? {
        let headers = "gateway.parked_route_refusal:ParkedRouteRefused.headers";
        let headers = runner.other(headers);
        let named = json!({"text": "Profile temporarily unavailable; retry", "headers": headers});
        return refuse(&runner, "HTTPServiceUnavailable", named).await;
    }
    let profile = profile.filter(|profile| !profile.is_empty() && !bots.is_empty());
    let Some(profile) = profile else {
        let named = json!({"text": "Unknown or unconfigured profile"});
        return refuse(&runner, "HTTPNotFound", named).await;
    };
    let tail: String = runner.given("tail").field("").await?;
    let path = format!("/{}", tail.trim_start_matches('/'));
    let url = json!({"keep_query": true, "keep_fragment": true});
    let url = request.part_of_named("rel_url.with_path", [path], url);
    let url = url.await?;
    let asked = request.part_of_named("clone", (), json!({"rel_url": url}));
    let asked = asked.await?;
    let mut own = None;
    for bot in &bots {
        let Some(app) = bot.item(1).await? else {
            continue;
        };
        let found = app.part_of("router.resolve", [&asked]).await?;
        // Another bot of the profile can have the path. A wrong method is an answer of this one.
        let no_path = ["aiohttp.web_urldispatcher:MatchInfoError"];
        if found.is_one_of(&no_path).await?
            && found.field::<i64>("http_exception.status").await? == 404
        {
            continue;
        }
        own = Some(app);
        break;
    }
    let Some(app) = own else {
        let named = json!({"text": "No adapter serves this path for the profile"});
        return refuse(&runner, "HTTPNotFound", named).await;
    };
    // Each bot has its own limit for the size of a request.
    let most: Value = app.field("_client_max_size").await?;
    let named = json!({"rel_url": url, "client_max_size": most});
    let asked = request.part_of_named("clone", (), named).await?;
    let answer = async { app.make("_handle", [asked]).await };
    if call.get("scoped").as_ref().is_some_and(is_true) {
        return answer.await;
    }
    let home = runner.other("hermes_cli.profiles:get_profile_dir");
    let home = home.part_of("", [profile]).await?;
    let scope = runner.other("gateway.run:_profile_runtime_scope");
    scope.within("", [home], answer).await
}

/// The error of the web library that is the answer to a request.
async fn refuse<T>(near: &Live<'_>, class: &str, named: Value) -> Result<T, HermesError> {
    let class = format!("aiohttp.web:{class}");
    let error = near.other(&class).part_of_named("", (), named).await?;
    Err(HermesError::made(&class, &error))
}

/// The bots of a profile that get their requests from the server, each with its web program.
async fn bots_of(runner: &Live<'_>, profile: &str) -> Result<Vec<Value>, HermesError> {
    let mut bots = Vec::new();
    if ["", "default"].contains(&profile) {
        return Ok(bots);
    }
    let profiles = runner.child("_profile_adapters").await?;
    let Some(adapters) = get(profiles.as_ref(), &profile.into()).await? else {
        return Ok(bots);
    };
    let adapters = adapters.make("values", json!([])).await?;
    let list = runner.other("builtins:list");
    let Some(adapters) = list.make("", json!([adapters])).await? else {
        return Ok(bots);
    };
    for index in 0..adapters.length().await? {
        if let Some(adapter) = adapters.item(index).await?
            && let Some(program) = adapter.child("_shared_ingress_app").await?
        {
            let items = (adapter, program);
            bots.push(json!(Tuple { items }));
        }
    }
    Ok(bots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_for_all_addresses_is_on_this_computer() {
        let address = |host: Value, port: Value| address(&host, &port).unwrap();
        for host in [
            json!(null),
            json!(""),
            json!(" 0.0.0.0 "),
            json!("::"),
            json!("*"),
        ] {
            assert_eq!(address(host, json!(80)), "http://127.0.0.1:80");
        }
        assert_eq!(address(json!("::1"), json!(null)), "http://[::1]:0");
        assert_eq!(address(json!("[::1]"), json!("8080")), "http://[::1]:8080");
        assert_eq!(address(json!("a.example"), json!(1)), "http://a.example:1");
    }
}
