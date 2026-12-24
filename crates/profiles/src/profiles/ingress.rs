//! The one address of a gateway with many profiles. The app of another profile gives its web application to the listener
//! of the first profile, and that one sends each request for `/p/NAME/` to it.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, things},
    busy::made,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{attributes, given, inside, tell},
};

macro_rules! shared {
    ($name:literal) => {
        concat!("gateway.platforms.shared_ingress:", $name)
    };
}

const BASE: &str = "_bound_listener_base";

pub(super) const RULES: &[Rule] = &[
    flow!(shared!("bind_listener"), |call, port: Value| bind(
        call, port
    ))
    .keeps(&["adapter", "app"]),
    flow!(
        shared!("dispatch_profile_ingress"),
        |call, tail: String, scoped: bool| dispatch(call, tail, scoped)
    )
    .keeps(&["runner", "request"]),
];

/// Starts the listener of an app. An app of another profile has none: it only shows where its requests go.
async fn bind(call: &Call, port: Value) -> Done<Option<Live<'_>>> {
    let adapter = Live::argument(call, "adapter");
    let profile = shared!("shared_ingress_profile");
    if let Some(profile) = adapter.made_by(profile, [&adapter]).await?
        && profile.is_true().await?
    {
        let publish = adapter.other(shared!("publish_shared_ingress"));
        let args = (&adapter, given("app"), given("ingress_path"));
        return publish.make("", args).await.map(|_| None);
    }
    let log = given("access_log");
    let standard = Object::name("builtins:Ellipsis");
    let is_standard: bool = adapter.function("operator:is_", (&log, standard)).await?;
    let named = if is_standard {
        json!({})
    } else {
        json!({"access_log": log})
    };
    let runner = adapter.other("aiohttp.web:AppRunner");
    let runner = runner.part_of_named("", [given("app")], named).await?;
    tell(&runner, "setup", ()).await?;
    let site = adapter.other("aiohttp.web:TCPSite");
    let named = json!({"reuse_address": given("reuse_address")});
    let args = (&runner, given("host"), &port);
    let site = site.part_of_named("", args, named).await?;
    if let Err(error) = tell(&site, "start", ()).await {
        tell(&runner, "cleanup", ()).await?;
        return Err(error);
    }
    // The system picks the port when the settings say 0. A reader that does not load the app needs the real one.
    let places: Value = runner.field("addresses").await?;
    let places = places
        .as_array()
        .into_iter()
        .flatten()
        .cloned()
        .map(serde_json::from_value::<Tuple<Vec<Value>>>);
    let bound = places
        .flatten()
        .find_map(|place| place.items.get(1).cloned());
    let bound = made(
        shared!("listener_base_url"),
        &(given("host"), bound.unwrap_or(port)),
    );
    adapter.set(BASE, bound).await?;
    let write_name = "_write_runtime_status_safe";
    let [write] = attributes(&adapter, [write_name]).await?;
    if adapter.function("builtins:callable", [&write]).await? {
        let named = json!({"listener_base": inside(&adapter, BASE)});
        adapter.make_named(write_name, ["listener"], named).await?;
    }
    Ok(Some(runner))
}

/// An error of the web library with a text for the other side.
async fn refuse(near: &Live<'_>, class: &str, mut named: Value, text: &str) -> Done<HermesError> {
    named["text"] = text.into();
    let error = near.other(class).part_of_named("", (), named).await?;
    Ok(HermesError::made(class, &error))
}

/// Gives a request for `/p/NAME/...` to the app of that profile which has the path. No app of another profile gets it.
async fn dispatch(call: &Call, tail: String, scoped: bool) -> Done<Live<'_>> {
    const NOBODY: &str = "aiohttp.web:HTTPNotFound";
    let (request, profile) = (Live::argument(call, "request"), given("profile"));
    let apps = made(shared!("shared_ingress_apps"), &(given("runner"), &profile));
    let apps = things(&request, apps).await?;
    if apps.is_empty() {
        let is_parked = "gateway.run_runtime:profile_parked";
        if request
            .function(is_parked, (given("runner"), &profile))
            .await?
        {
            // The app comes back with its profile. The other side sends the request again after a 503.
            let headers = "gateway.parked_route_refusal:ParkedRouteRefused.headers";
            let headers = json!({"headers": Object::name(headers)});
            let class = "aiohttp.web:HTTPServiceUnavailable";
            let text = "Profile temporarily unavailable; retry";
            return Err(refuse(&request, class, headers, text).await?);
        }
        let text = "Unknown or unconfigured profile";
        return Err(refuse(&request, NOBODY, json!({}), text).await?);
    }
    let path = format!("/{}", tail.trim_start_matches('/'));
    let keep = json!({"keep_query": true, "keep_fragment": true});
    let address = request
        .part_of_named("rel_url.with_path", [path], keep)
        .await?;
    let copy = json!({"rel_url": address});
    let copy = request.part_of_named("clone", (), copy).await?;
    let mut chosen = None;
    for row in apps {
        let app = row.part_of("__getitem__", [1]).await?;
        let found = app.part_of("router.resolve", [&copy]).await?;
        let error = ["aiohttp.web_urldispatcher:MatchInfoError"];
        if !found.is_one_of(&error).await?
            || found.field::<Value>("http_exception.status").await? != 404
        {
            chosen = Some(app);
            break;
        }
    }
    let Some(app) = chosen else {
        let text = "No adapter serves this path for the profile";
        return Err(refuse(&request, NOBODY, json!({}), text).await?);
    };
    // Each app has its own limit for the size of a request.
    let copy = json!({"rel_url": address, "client_max_size": inside(&app, "_client_max_size")});
    let copy = request.part_of_named("clone", (), copy).await?;
    let work = async { app.part_of("_handle", [&copy]).await };
    if scoped {
        return work.await;
    }
    let home = made("hermes_cli.profiles:get_profile_dir", &[&profile]);
    let scope = request.other("gateway.run:_profile_runtime_scope");
    scope.within("", [home], work).await
}
