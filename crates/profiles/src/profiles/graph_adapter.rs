//! What the door for Microsoft Graph holds, and the way of a notification into the work of the agent.

use serde_json::{Value, json};

use crate::{
    access::ask::Done,
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Items, Object, is_true},
    },
    turn::tools::{
        bound, each_of, fields, given, inside, refusal, run_in, set_all, start_as, storage,
    },
};

macro_rules! graph {
    ($name:literal) => {
        concat!("gateway.platforms.msgraph_webhook:", $name)
    };
}
macro_rules! door {
    ($name:literal) => {
        concat!(
            "gateway.platforms.msgraph_webhook:MSGraphWebhookAdapter.",
            $name
        )
    };
}

const SAVE: &str = door!("_admit_notification.<locals>.admit");

pub(super) const RULES: &[Rule] = &[
    plain!(
        graph!("check_msgraph_webhook_requirements"),
        &[":AIOHTTP_AVAILABLE"],
        |call| call.need::<Value>(":AIOHTTP_AVAILABLE")?
    ),
    flow!(door!("__init__"), |call| async {
        start(&Live::argument(call, "self")).await
    }),
    Rule::plain(door!("set_notification_scheduler"), &[], |_| {
        fields(&[("_notification_scheduler", given("scheduler"))])
    }),
    Rule::plain(door!("token"), &[], |_| {
        Some(given("self._client_state").into())
    }),
    flow!(door!("_admit_notification"), |call| async {
        admit(&Live::argument(call, "self")).await
    }),
    inner!(SAVE, |call| async {
        let store = Live::argument(call, "store");
        let named = json!({
            "epoch": given("owner.epoch"), "principal_id": given("sender"), "session_id": given("chat.session_id"),
            "request_id": given("event.message_id"), "payload": given("payload"),
            "gate": run_in(&store.given("owner"), "gate_refusal", Vec::new()),
        });
        let saved = store.part_of_named("admissions.admit", (), named).await?;
        store
            .made_by(
                "gateway.session_authority:admission_row",
                [saved.item(0).await?],
            )
            .await
    }),
];

/// The settings of the door, and the empty list of the notifications that it saw.
async fn start(this: &Live<'_>) -> Done<()> {
    let config = this.given("config");
    let app = json!(Object::name(graph!("Platform.MSGRAPH_WEBHOOK")));
    start_as(
        this,
        "gateway.platforms.base:BasePlatformAdapter",
        vec![json!(config), app],
    )
    .await?;
    let extra = match config.child("extra").await? {
        Some(extra) if extra.is_true().await? => extra,
        _ => this.other("builtins:dict").part_of("", ()).await?,
    };
    let name = |name: &str| {
        json!(Object::name(&format!(
            "gateway.platforms.msgraph_webhook:{name}"
        )))
    };
    let setting = |key: &str, default: Value| run_in(&extra, "get", vec![key.into(), default]);
    let whole = |key: &str, default: &str| made("builtins:int", &[setting(key, name(default))]);
    let at_least_one = |key, default| made("builtins:max", &(1, whole(key, default)));
    let path = |key, default| made(graph!("_normalize_path"), &[setting(key, default)]);
    let host: Value = extra.call("get", ("host", name("DEFAULT_HOST"))).await?;
    let host = Some(host).filter(is_true);
    let wanted: Option<Items<Value>> = extra.call("get", ["accepted_resources"]).await?;
    let wanted = wanted.map_or_else(Vec::new, |Items(wanted)| wanted);
    let wanted = wanted.iter().map(|name| strip(&str_of(name)).to_owned());
    let wanted: Vec<_> = wanted.filter(|name| !name.is_empty()).collect();
    let secret = made(
        graph!("_string_or_none"),
        &[setting("client_state", Value::Null)],
    );
    let networks = setting("allowed_source_cidrs", Value::Null);
    set_all(
        this,
        &[
            ("_host", host.as_ref().map(str_of).into()),
            ("_port", whole("port", "DEFAULT_PORT")),
            (
                "_webhook_path",
                path("webhook_path", name("DEFAULT_WEBHOOK_PATH")),
            ),
            ("_health_path", path("health_path", "/health".into())),
            ("_accepted_resources", wanted.into()),
            ("_client_state", secret),
            (
                "_max_seen_receipts",
                at_least_one("max_seen_receipts", "DEFAULT_MAX_SEEN_RECEIPTS"),
            ),
            (
                "_max_body_bytes",
                at_least_one("max_body_bytes", "DEFAULT_MAX_BODY_BYTES"),
            ),
            (
                "_allowed_source_networks",
                made(graph!("_parse_allowed_source_cidrs"), &[networks]),
            ),
            ("_runner", Value::Null),
            ("_notification_scheduler", Value::Null),
            // The home of the profile at the time of the connection. Without a plugin that takes the notifications, each
            // one looks there if the profile wants the plugin for meetings. Then it does not go to the agent.
            ("_profile_home", Value::Null),
            ("_pipeline_selected", false.into()),
            ("_unbound_pipeline_warned", false.into()),
            ("_seen_receipts", made("builtins:set", &NONE)),
            ("_seen_receipt_order", made("collections:deque", &NONE)),
            ("_accepted_count", 0.into()),
            ("_duplicate_count", 0.into()),
        ],
    )
    .await
}

/// Saves a notification in the list of the work. Before this, the door checked its sender, its size and its secret.
async fn admit<'a>(this: &Live<'a>) -> Done<Option<Live<'a>>> {
    let event = this.given("event");
    let scope = this.other("gateway.platforms.webhook_ingress:producer_scope");
    let scope = scope.open("", (this, &event), json!({})).await?;
    let owner = scope.object()?;
    let done = save(this, &owner, &event).await;
    scope.leave(done).await
}

async fn save<'a>(this: &Live<'a>, owner: &Live<'_>, event: &Live<'_>) -> Done<Option<Live<'a>>> {
    owner.call::<()>("_require_admission_open", ()).await?;
    let who = "gateway.session_ingress_context:capture_provenance";
    let Some(who) = this.made_by(who, (inside(owner, "runner"), event)).await? else {
        return Err(refusal("permission_denied"));
    };
    let source = inside(event, "source");
    // The new route is a write too, so another thread does it.
    let route = (inside(owner, "_reserve_route"), &source);
    let route = this.other("asyncio:to_thread").part_of("", route).await?;
    let mut args = vec![source.clone()];
    args.extend(each_of(&route).await?);
    let chat = owner.part_of("_publish_route", args).await?;
    let id = inside(&chat, "session_id");
    let state = owner.part_of("sessions.__getitem__", [&id]).await?;
    let route: String = state.field("route").await?;
    let sender = event.part_of("source.to_dict", ()).await?;
    sender
        .put("", "is_bot", inside(event, "source.is_bot"))
        .await?;
    let utc = Object::name("datetime:UTC");
    let start = this
        .other("datetime:datetime.fromtimestamp")
        .part_of("", (0, utc))
        .await?;
    let start: String = start.call("isoformat", ()).await?;
    let envelope = json!({
        "source": sender, "route": route, "provenance": who, "timestamp": start,
        "event": {"message_id": inside(event, "message_id")},
        "automation": {"identity": inside(event, "message_id"), "owner": id},
    });
    let store = storage(owner).await?;
    let known = json!({
        "store": store, "owner": owner, "chat": chat, "event": event, "sender": format!("msgraph:{route}"),
        "payload": {"text": inside(event, "text"), "native_text_v1": envelope},
    });
    let write = json!(this.callback(SAVE, known, &[]).await?);
    // Another thread writes, in the order of the arrivals, and Microsoft gets its answer after the end of the write. A
    // database that is busy must not stop all chats.
    let named = json!({
        "then": bound(owner, "_admitted", vec![json!(chat), json!(event)]), "ordered": true,
        "after": bound(owner, "_schedule_admitted", vec![json!(chat)]),
        "refused": bound(owner, "_wake_full_fifo", vec![json!(chat)]),
    });
    let run = this.other("gateway.session_runtime_workers:tracked_write");
    run.make_named("", (owner, write), named).await
}
