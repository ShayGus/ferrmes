//! Small steps of the HTTP interface that ask Hermes for the owner of a profile, for the model of a request, or for the
//! answer of a bot.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except},
    busy::{NONE, made},
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Plain, Tuple},
    },
    turn::tools::{REFUSAL, give_this, given, or_nothing, run_in},
};

macro_rules! bots {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_bot_chat:", $name)
    };
}

const OWNER: &str = "gateway.session_authorities:active_authority";
const CLOSE: &str = "gateway.platforms.api_server_room_grants:_run_close_route.<locals>.handler";
const ITEM: &str = "operator:getitem";

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.api_server_authority_runs:_authority",
        |call| async {
            // The address of the request has the profile, and its scope is open already.
            let find = Live::name(call, OWNER);
            find.make("", [given("adapter.gateway_runner")]).await
        }
    )
    .keeps(KEPT),
    flow!(bots!("_authority"), |call| async {
        let runner = Live::argument(call, "runner");
        match runner.child("session_authority").await? {
            Some(_) => runner.made_by(OWNER, [&runner]).await,
            None => Ok(None),
        }
    })
    .keeps(KEPT),
    flow!(bots!("_refusal"), |call| refused(call)).keeps(KEPT),
    flow!(bots!("_owner_published"), |call| published(call)).keeps(KEPT),
    flow!(bots!("_receipt"), |call| async {
        let near = Live::argument(call, "authority");
        let result = "gateway.session_bot:_result";
        let result = made(result, &(&near, given("record")));
        near.made_by("operator:or_", (given("record"), result))
            .await
    })
    .keeps(KEPT),
    flow!(
        "gateway.platforms.api_server_media_parts:audio_input_native",
        |call| takes_sound(call)
    )
    .keeps(&["adapter", "route", "overrides"]),
    flow!(
        "gateway.platforms.api_server_room_grants:_run_close_route",
        |call| async {
            let this = Live::argument(call, "self");
            this.callback(CLOSE, json!({"self": this}), &["request"])
                .await
        }
    )
    .keeps(KEPT),
    flow!(CLOSE, |call| async {
        let close = "gateway.platforms.api_server_room_grants:_handle_room_member_run_close";
        let args = [given("self"), given("request")];
        Live::name(call, close).make("", args).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_api_media:_image_urls",
        |call, content: Plain| async move {
            for part in content.0.as_array().into_iter().flatten() {
                if part.get("type").is_none_or(|kind| kind != "image_url") {
                    continue;
                }
                let image = part.get("image_url").filter(|image| is_true(image));
                let address = match image {
                    None => json!(""),
                    Some(Value::Object(image)) => {
                        image.get("url").cloned().unwrap_or_else(|| json!(""))
                    }
                    Some(_) => {
                        return Err(HermesError::new(
                            "builtins:AttributeError",
                            "an image of a message has no object with its address",
                        ));
                    }
                };
                give_this(call, Plain(address)).await?;
            }
            Ok(())
        }
    ),
];

const KEPT: &[&str] = &[
    "adapter",
    "runner",
    "authority",
    "record",
    "tip",
    "exc",
    "self",
    "request",
];

/// The code and the text for a message of another bot that the profile does not take. `not_found` says nothing to the
/// other side, so a chat that is no local one gets its own code and a hint.
async fn refused(call: &Call) -> Done<Tuple<(Value, String)>> {
    let (error, tip) = (Live::argument(call, "exc"), Live::argument(call, "tip"));
    let reason: Value = error.field("reason").await?;
    let place: Value = tip.call("get", ["chat_id"]).await?;
    if reason != "not_found" || or_nothing(&place).starts_with("local-") {
        let text = format!("Bot Chat admission refused: {}", str_of(&reason));
        return Ok(Tuple {
            items: (reason, text),
        });
    }
    let owner = tip.given("authority");
    let store = tip
        .other(bots!("authority_store"))
        .part_of("", [&owner])
        .await?;
    let named = json!({"rule": made("gateway.session_persistence:owner_rule", &NONE)});
    let check = tip.other("session_rules.legacy_local:validate_legacy_row");
    let its = run_in(&store, "sessions.store_owner", Vec::new());
    let (reason, hint) = match check.make_named("", (its, &tip), named).await {
        Ok(_) => (
            "bot_chat_unbound",
            "open it once with `hermes chat -c \"Bot Chat\"` on that host",
        ),
        Err(wrong) if wrong.is(REFUSAL) => {
            let can_move = "gateway.session_bot:displaceable_bot_chat";
            let hint = match tip.made_by(can_move, (&owner, &tip)).await? {
                Some(_) => {
                    "it is a conversation the gateway cannot own; it is moved aside as 'Bot Chat (<source> <id>)' on \
                     the next delivery"
                }
                // Another login or another profile owns it, so this message never moves it.
                None => {
                    "it is local history owned by another login or profile; open or rename it from the client that \
                     owns it"
                }
            };
            ("bot_chat_not_local", hint)
        }
        Err(wrong) => return Err(wrong),
    };
    let id: Value = tip.call("__getitem__", ["id"]).await?;
    let (field, detail): (Value, Value) =
        (error.field("field").await?, error.field("detail").await?);
    tracing::warn!(
        "Peer DM into Bot Chat {} refused: {reason} (not_found: field={} detail={})",
        str_of(&id),
        str_of(&field),
        str_of(&detail)
    );
    let text = format!(
        "Bot Chat admission refused: {reason} (this profile's 'Bot Chat' is not a local chat; {hint})"
    );
    Ok(Tuple {
        items: (reason.into(), text),
    })
}

/// Waits until the owner saved the result of the delivery. The other side must not read `queued` after it has the answer.
async fn published(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let Some(all) = owner.child("_bot_reply_watchers").await? else {
        return Ok(());
    };
    let id = made(ITEM, &(given("record"), "delivery_id"));
    let Some(watcher) = all.make("get", [id]).await? else {
        return Ok(());
    };
    let Some(task) = watcher.item(1).await? else {
        return Ok(());
    };
    if task.says("done", ()).await? {
        return Ok(());
    }
    let rest = match call.get::<Option<f64>>("deadline").flatten() {
        Some(end) => {
            let clock = owner.other("asyncio:get_running_loop").part_of("", ());
            let now: f64 = clock.await?.call("time", ()).await?;
            Some((end - now).max(0.0))
        }
        None => None,
    };
    let wait = owner.other("asyncio:wait");
    wait.make_named("", [[task]], json!({"timeout": rest}))
        .await
        .map(drop)
}

/// Whether the model of this request takes sound itself. It is the runtime that the agent will have.
async fn takes_sound(call: &Call) -> Done<bool> {
    let (adapter, all) = (
        Live::argument(call, "adapter"),
        Live::argument(call, "overrides"),
    );
    let wanted = |name: &str| run_in(&all, "get", vec![name.into()]);
    let named = json!({
        "session_id": given("session_key"), "gateway_session_key": given("session_key"),
        "route": given("route"), "requested_model": wanted("requested_model"),
        "requested_provider": wanted("requested_provider"),
    });
    let find = "gateway.platforms.api_server_request_options:resolve_agent_runtime";
    let runtime = adapter.other(find).part_of_named("", [&adapter], named);
    let runtime = match except(runtime.await)? {
        Ok(runtime) => runtime,
        Err(error) => {
            // The turn meets the same error and tells the person the real reason.
            let error = error.text();
            tracing::debug!(
                "audio admission: runtime resolution failed; deferring to the run: {error}"
            );
            return Ok(true);
        }
    };
    let model: Value = runtime.value(0).await?;
    let settings = runtime.part_of("__getitem__", [1]).await?;
    let provider: Value = settings.call("get", ["provider"]).await?;
    let kind: Value = settings.call("get", ["api_mode"]).await?;
    let wanted: Value = all.call("get", ["requested_provider"]).await?;
    let config = made("hermes_cli.config:load_config", &NONE);
    let args = ("audio", or_nothing(&provider), or_nothing(&model), config);
    let named = json!({
        "requested_provider": or_nothing(&wanted), "api_mode": or_nothing(&kind),
    });
    let decide = adapter.other("agent.media_input:decide_media_input_mode");
    Ok(decide.call_named::<Value>("", args, named).await? == "native")
}
