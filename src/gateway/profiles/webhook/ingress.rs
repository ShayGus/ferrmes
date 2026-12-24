//! The way of an event from a service into the list of the work of the agent. The gateway answers the service only after
//! the event is in the list, and the same event gets into it only once.

use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};

use crate::gateway::{
    profiles::{
        http::{
            Halt, Made, Word, ask, finish, is_a, later, made, or_python, part_of, refusal, together,
        },
        served::{TO_THREAD, and_then_always, is_set},
    },
    python::{equal, is_true, json_dumps_compact, parse},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

macro_rules! ingress {
    ($name:literal) => {
        concat!("gateway.platforms.webhook_ingress:", $name)
    };
}

// The functions with `in_step` run in the task of their caller. `native_write_started` is a value of that task: the
// function that writes sets it, and `admit_producer` reads it.
pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(ingress!("_refuse_parked"), &[], |call| {
        Box::pin(async move { Some(Answer::result(refuse_parked(&call).await)) })
    }),
    Rule::flow(ingress!("parked_profile_refusal"), &[], |call| {
        Box::pin(async move { Some(Answer::result(check_profile(&call).await)) })
    }),
    Rule::flow(ingress!("_prefix_not_served"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_not_served(&call).await)) })
    }),
    Rule::flow(ingress!("_coalesced_route_refusal"), &[], |call| {
        Box::pin(async move { finish(check_routed_profile(&call).await) })
    }),
    Rule::flow(ingress!("_require_idle"), &[], |call| {
        Box::pin(async move { Some(Answer::result(need_idle(&call).await)) })
    }),
    Rule::flow(ingress!("admit_producer"), &[], |call| {
        Box::pin(async move { Some(Answer::result(admit(&call).await)) })
    })
    .in_step(),
    Rule::flow(ingress!("_admit_once"), &[], |call| {
        Box::pin(async move { finish(admit_once(&call).await) })
    })
    .in_step(),
    Rule::flow(ingress!("_check_arrival"), &[], |call| {
        Box::pin(async move { Some(Answer::result(check_arrival(&call).await)) })
    }),
    Rule::flow(ingress!("_answers_live_turn"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_answer(&call).await)) })
    }),
    Rule::flow(ingress!("_admit_native"), &[], |call| {
        Box::pin(async move { Some(Answer::result(save(&call).await)) })
    })
    .in_step(),
    Rule::flow(ingress!("_prepared"), &[], |call| {
        Box::pin(async move { Some(Answer::result(prepare(&call).await)) })
    })
    .in_step(),
    Rule::flow(ingress!("_release_preparation"), &[], |call| {
        Box::pin(async move { Some(Answer::result(forget_files(&call).await)) })
    }),
    Rule::plain(ingress!("_principal"), &SENDER, |call| {
        let sender = SENDER.map(|name| call.need::<Value>(name));
        let sender = sender.into_iter().collect::<Option<Vec<_>>>()?;
        let sender = json_dumps_compact(&json!(sender)).ok()?;
        Some(format!("{SENDER_KIND}{sender}").into())
    }),
    Rule::flow(ingress!("_committed"), &[], |call| {
        Box::pin(async move { Some(Answer::result(saved(&call).await)) })
    }),
    Rule::flow(ingress!("_webhook_retry"), &[], |call| {
        Box::pin(async move { Some(Answer::result(again(&call).await)) })
    }),
    Rule::flow(ingress!("_same_delivery"), &[], |call| {
        Box::pin(async move { finish(is_same_delivery(&call).await) })
    }),
    Rule::flow(ingress!("_duplicate"), &[], |call| {
        Box::pin(async move { Some(Answer::result(answer_again(&call).await)) })
    }),
    Rule::flow(ingress!("_pre_upgrade_retry"), &[], |call| {
        Box::pin(async move { finish(again_under_old_name(&call).await) })
    }),
    Rule::flow(ingress!("_keyed_as"), &[], |call| {
        Box::pin(async move { finish(with_name_of(&call).await) })
    }),
    Rule::plain(ingress!("_received_forms"), &[], |call| {
        let Plain(payload) = call.get("payload")?;
        let (now, old) = (Object::argument("payload"), Plain(old_form(&payload)?));
        Answer::of(&Tuple { items: (now, old) })
    }),
    Rule::flow(
        ingress!("finalize_webhook"),
        &[STATUS, GENERATION],
        |call| Box::pin(async move { finish(close(&call).await) }),
    ),
    Rule::flow(ingress!("recover_webhook_finalizations"), &[], |call| {
        Box::pin(async move { Some(Answer::result(close_old(&call).await)) })
    }),
];

const STATUS: &str = ".receipt.status";
const GENERATION: &str = ".receipt.execution_generation";
const SENDER_KIND: &str = "messaging:";
/// Who sent a message, and where.
const SENDER: [&str; 5] = [
    ".source.profile",
    ".source.platform.value",
    ".source.chat_id",
    ".source.thread_id",
    ".source.user_id",
];
const ENVELOPE: &str = "native_text_v1";
/// Each event that this version saves has this field. An event without it is from an earlier version.
const NEW: &str = "webhook_identity";
const PARKED: &str = "gateway.run_runtime:profile_parked";
const NOT_IDLE: &str = ingress!("_NeedsLiveRouting");
const BEFORE: &str = "pre_gateway_dispatch";
const AFTER: &str = "gateway.run_inbound_consumer:POST_ADMISSION_HOOK";
const IS_WRITING: &str = "gateway.session_authority:native_write_started";

fn given<const N: usize>(names: [&str; N]) -> [Object; N] {
    names.map(Object::argument)
}

async fn is_parked(call: &Call, runner: &Live<'_>, profile: &Value) -> Result<bool, HermesError> {
    let Truth(is_parked) = ask(call, PARKED, json!([runner, profile])).await?;
    Ok(is_parked)
}

/// Refuses the event of a paused profile. The service can try again, because the profile can come back.
async fn refuse_parked(call: &Call) -> Result<Value, HermesError> {
    let profile: Value = call.get("profile").unwrap_or_default();
    if !is_parked(call, &Live::argument(call, "runner"), &profile).await? {
        return Ok(Value::Null);
    }
    let class = "gateway.parked_route_refusal:ParkedProfileRefusal";
    let reason = "runtime_draining";
    Err(HermesError::new(class, reason)
        .with("reason", reason)
        .with("field", "profile")
        .with("detail", "the routed profile is parked")
        .with("profile", profile))
}

/// The answer 503 for an event of a profile that this gateway does not serve now, or nothing. This is before the name
/// of the delivery is kept, so the service can send the event again.
async fn check_profile(call: &Call) -> Result<Value, HermesError> {
    let profile: Option<String> = call.get("profile").flatten();
    let place = json!(given(["runner", "profile"]));
    let Truth(is_away) = ask(call, ingress!("_prefix_not_served"), place).await?;
    let text = if is_away {
        let profile = profile.unwrap_or_else(|| "None".to_owned());
        format!("Profile {profile} is not being served; retry this delivery")
    } else {
        let args = given(["runner", "profile", "route_config", "admission_source"]);
        let refusal = ingress!("_coalesced_route_refusal");
        let refusal: Option<String> = ask(call, refusal, json!(args)).await?;
        match refusal.as_deref() {
            None => return Ok(Value::Null),
            Some("refused") => {
                let body = json!({"error": "Admission unavailable; retry this delivery"});
                return Ok(answer(&body, json!({"status": 503})));
            }
            Some(_) => {
                "The routed profile is not being served right now; retry this delivery".to_owned()
            }
        }
    };
    let field = |name: &str| {
        let class = "gateway.parked_route_refusal:ParkedRouteRefused";
        Object::name(&format!("{class}.{name}"))
    };
    let named = json!({"status": field("status"), "headers": field("headers")});
    Ok(answer(&json!({"error": text}), named))
}

fn answer(body: &Value, named: Value) -> Value {
    json!(Made::by("aiohttp.web:json_response", [body], named))
}

/// Whether nobody serves the profile here now. The address of a request can name each profile on the disk.
async fn is_not_served(call: &Call) -> Result<bool, HermesError> {
    let runner = Live::argument(call, "runner");
    let profile: Value = call.get("profile").unwrap_or_default();
    if is_parked(call, &runner, &profile).await? {
        return Ok(true);
    }
    if !is_true(&profile) || runner.child("session_authorities").await?.is_none() {
        return Ok(false);
    }
    let home = made("hermes_cli.profiles:get_profile_dir", json!([profile]));
    let owner = Live::name(call, "gateway.session_authorities:authority_for_home");
    match owner.make("", json!([runner, home])).await? {
        Some(owner) => {
            let is_ending: Option<Value> = owner.known_field("retiring").await?;
            Ok(is_ending == Some(Value::Bool(true)))
        }
        None => Ok(true),
    }
}

/// Why the gateway would refuse an event that waits for others, if a rule for chats gives it to another profile. The
/// service gets its answer before the gateway uses that rule, so the check must be here.
async fn check_routed_profile(call: &Call) -> Result<Value, Halt> {
    let Plain(settings) = or_python(call.get("route_config"))?;
    let profile: Value = call.get("profile").unwrap_or_default();
    if is_true(&profile) || !settings.get("coalesce").is_some_and(Value::is_object) {
        return Ok(Value::Null);
    }
    let runner = Live::argument(call, "runner");
    let source = Live::argument(call, "admission_source")
        .part_of("", ())
        .await?;
    if is_set(&source, "profile_route_rejected").await? {
        let wanted: Option<Value> = source.known_field("_rejected_route_profile").await?;
        let wanted = wanted.unwrap_or_default();
        let is_paused = is_true(&wanted) && is_parked(call, &runner, &wanted).await?;
        return Ok(if is_paused { "parked" } else { "refused" }.into());
    }
    let routed: Value = source.field("profile").await?;
    if !is_true(&routed) {
        return Ok(Value::Null);
    }
    if is_parked(call, &runner, &routed).await? {
        return Ok("parked".into());
    }
    let place = json!([runner, routed]);
    let Truth(is_away) = ask(call, ingress!("_prefix_not_served"), place).await?;
    Ok(if is_away {
        "refused".into()
    } else {
        Value::Null
    })
}

/// Stops with an error if the agent works in this chat, because the message can be an answer for it.
async fn need_idle(call: &Call) -> Result<Value, HermesError> {
    let args = json!(given(["runner", "event"]));
    let is_answer = "gateway.session_ingress_live_turn:may_answer_live_turn";
    let Truth(is_answer) = ask(call, is_answer, args).await?;
    let runner = Live::argument(call, "runner");
    if is_answer
        || runner
            .call::<Truth>("_mute_drops", given(["event"]))
            .await?
            .0
    {
        return Err(HermesError::new(NOT_IDLE, ""));
    }
    Ok(Value::Null)
}

/// Saves an event of a service in the list of the work. The result is nothing if a plugin took the event.
async fn admit(call: &Call) -> Result<Value, HermesError> {
    let place = json!(given(["adapter", "event"]));
    let scope = Live::name(call, ingress!("producer_scope"));
    let scope = scope.open("", place, json!({})).await?;
    let owner = scope.object()?;
    let done = admit_for(call, &owner).await;
    scope.leave(done).await
}

async fn admit_for(call: &Call, owner: &Live<'_>) -> Result<Value, HermesError> {
    let (adapter, event) = (
        Live::argument(call, "adapter"),
        Live::argument(call, "event"),
    );
    let webhook = Object::name("gateway.config:Platform.WEBHOOK");
    let is_webhook = json!([part_of(&adapter, "platform"), webhook]);
    let Truth(is_webhook) = ask(call, "operator:eq", is_webhook).await?;
    let arrival = json!([owner, event]);
    let check = ingress!("_check_arrival");
    if !is_webhook {
        ask::<Value>(call, check, arrival.clone()).await?;
        let is_taken = "gateway.session_ingress_live_turn:was_consumed";
        let Truth(is_taken) = ask(call, is_taken, json!([event])).await?;
        if is_taken {
            return Ok(Value::Null);
        }
    }
    let after: String = Live::name(call, AFTER).field("").await?;
    let mut hooks = Vec::new();
    for hook in [BEFORE, &after] {
        let Truth(is_there) = ask(call, "hermes_cli.lifecycle:has_hook", json!([hook])).await?;
        if is_there {
            hooks.push(hook);
        }
    }
    if !is_webhook && hooks.is_empty() {
        match save_idle(call, owner, &event).await {
            Err(error) if error.is(NOT_IDLE) => {
                ask::<Value>(call, check, arrival).await?;
            }
            done => return done,
        }
    }
    let prepared = Live::name(call, ingress!("_prepared"));
    let prepared = prepared.part_of("", json!([owner, event])).await?;
    let payload = prepared.item(0).await?;
    let sender: String = prepared.value(1).await?;
    let is_writing = Live::name(call, IS_WRITING);
    let before = is_writing.part_of("set", [false]).await?;
    let work = async {
        // The same event can come again while this one is here. It waits, and then it finds this one in the list.
        let id = part_of(&event, "message_id");
        let turn = json!([Tuple {
            items: (part_of(owner, "profile_id"), &sender, &id),
        }]);
        let rows = made(ingress!("_committed"), json!([owner, sender, id]));
        let committed = Tuple {
            items: (&payload, rows, &sender),
        };
        let args = json!([owner, event, is_webhook, hooks, committed]);
        let one_by_one = Live::name(call, ingress!("_delivery_turn"));
        let done = one_by_one
            .within("", turn, async {
                let save = Live::name(call, ingress!("_admit_once"));
                save.make("", args).await
            })
            .await;
        if let Err(error) = &done {
            let is_end = error.class_name() == "CancelledError";
            // A write that started goes on to its end, and then it needs the files of the event.
            if !error.is_cancel() || (is_end && !is_writing.call::<Truth>("get", ()).await?.0) {
                let forget = made(ingress!("_release_preparation"), json!([owner, payload]));
                ask::<IgnoredAny>(call, "asyncio:shield", json!([forget])).await?;
            }
        }
        Ok(json!(done?))
    };
    let end = async {
        is_writing.call::<Value>("reset", [&before]).await?;
        Ok(())
    };
    and_then_always(work, end).await
}

/// The short way for a message when no plugin wants it and the agent does not work in its chat.
async fn save_idle(call: &Call, owner: &Live<'_>, event: &Live<'_>) -> Result<Value, HermesError> {
    let check = ingress!("_require_idle");
    ask::<Value>(call, check, json!([part_of(owner, "runner"), event])).await?;
    let named = json!({"after_prepare": Object::name(check)});
    let save = Live::name(call, ingress!("_admit_native"));
    let saved = save.make_named("", json!([owner, event]), named).await?;
    Ok(json!(saved))
}

/// The event in the form for the list, and the name of its sender. A sender without a right gets an error here.
async fn prepare(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let media = |name: &str| owner.other(&format!("gateway.session_ingress_media:{name}"));
    let envelope = |name: &str| owner.other(&format!("gateway.session_envelope:{name}"));
    let scope = media("capture_lease").open("", [&owner], json!({})).await?;
    let files = scope.object()?;
    let work = async {
        let args = json!([part_of(&owner, "runner"), Object::argument("event")]);
        let done = envelope("prepare_native").part_of("", args).await;
        if done.is_err() {
            // Nothing in the list needs the files that came with the event.
            media("abandon_capture").call::<Value>("", [&files]).await?;
        }
        done
    };
    let payload = scope.leave(work.await).await?;
    let event = envelope("restore_native").part_of("", [&payload]).await?;
    let sender = made(ingress!("_principal"), json!([part_of(&event, "source")]));
    Ok(json!(Tuple {
        items: (payload, sender),
    }))
}

/// Saves the event, if it is not in the list yet and no plugin takes it.
async fn admit_once(call: &Call) -> Result<Value, Halt> {
    let hooks: Vec<String> = or_python(call.get("hooks"))?;
    let Truth(is_webhook) = or_python(call.get("webhook"))?;
    let committed = Live::argument(call, "committed");
    let (owner, event) = (
        Live::argument(call, "authority"),
        Live::argument(call, "event"),
    );
    let payload = committed.item(0).await?;
    let rows = committed.item(1).await?;
    if is_webhook {
        let find = Live::name(call, ingress!("_webhook_retry"));
        let args = json!([owner, event, payload, rows]);
        let mut known = find.make("", args).await?;
        if known.is_none() {
            let find = find.other(ingress!("_pre_upgrade_retry"));
            let args = json!([owner, event, payload, committed.item(2).await?]);
            known = find.make("", args).await?;
        }
        if known.is_some() {
            return Ok(json!(known));
        }
    }
    let save = Live::name(call, ingress!("_admit_native"));
    if !is_webhook && matches!(&rows, Some(rows) if rows.is_true().await?) {
        return Ok(json!(save.make("", json!([owner, event])).await?));
    }
    let runner = owner.part("runner").await?;
    let check = json!([owner, event]);
    let check = async || ask::<Value>(call, ingress!("_check_arrival"), check.clone()).await;
    let forget = async || {
        let args = json!([owner, payload]);
        ask::<Value>(call, ingress!("_release_preparation"), args).await
    };
    let mut admitted = Live::argument(call, "event");
    if hooks.iter().any(|hook| hook == BEFORE) {
        check().await?;
        let args = json!([event, part_of(&event, "source")]);
        let changed = runner.make("_hm_pre_gateway_dispatch_hook", args).await?;
        let Some(changed) = changed else {
            forget().await?;
            return Ok(Value::Null);
        };
        if !changed.same(&event).await? {
            // The service sends the same event again as it was, not as the plugin changed it.
            let sum = "gateway.session_ingress_media:ingress_fingerprint";
            let sum = made(sum, json!([payload, part_of(&event, "raw_message")]));
            changed.set("_ingress_sha256", sum).await?;
        }
        admitted = changed;
    }
    if !is_webhook {
        check().await?;
        let args = json!([runner, event, admitted]);
        let Truth(is_answer) = ask(call, ingress!("_answers_live_turn"), args).await?;
        if is_answer {
            forget().await?;
            return Ok(Value::Null);
        }
    }
    let after: String = Live::name(call, AFTER).field("").await?;
    if hooks.contains(&after) {
        check().await?;
        let source = part_of(&admitted, "source");
        let chat = json!([source]);
        let chat = later(&runner, "_session_key_for_source", chat, json!({}));
        let run = Live::name(call, "gateway.run_inbound_consumer:run_post_admission_hook");
        let args = json!([runner, admitted, source, chat]);
        let end = run.part_of("", args).await?;
        event.set("_consumer_reply", end.item(1).await?).await?;
        let Truth(is_taken) = end.value(0).await?;
        if is_taken {
            forget().await?;
            return Ok(Value::Null);
        }
    }
    let named = json!({"original": event});
    let args = json!([owner, admitted]);
    Ok(json!(save.make_named("", args, named).await?))
}

/// Checks that a message from a relay is not too late.
async fn check_arrival(call: &Call) -> Result<Value, HermesError> {
    let event = Live::argument(call, "event");
    if let Some(arrival) = event.child("_relay_arrival").await? {
        let owner = Live::argument(call, "authority");
        let chat = json!([part_of(&event, "source")]);
        let chat = later(&owner, "runner._session_key_for_source", chat, json!({}));
        let args = json!([chat, arrival]);
        owner
            .call::<IgnoredAny>("check_relay_arrival", args)
            .await?;
    }
    Ok(Value::Null)
}

/// Whether the agent took the message as an answer, for example to a question.
async fn is_answer(call: &Call) -> Result<bool, HermesError> {
    let admitted = Live::argument(call, "admitted");
    let take = "gateway.session_ingress_live_turn:answers_live_turn";
    let args = json!(given(["runner", "admitted"]));
    let Truth(is_answer) = ask(call, take, args).await?;
    if is_answer {
        let reply = admitted.child("_consumer_reply").await?;
        let event = Live::argument(call, "event");
        event.set("_consumer_reply", reply).await?;
    }
    Ok(is_answer)
}

/// Gives the event to the owner of all chats of the profile.
async fn save(call: &Call) -> Result<Value, HermesError> {
    let (owner, event) = (
        Live::argument(call, "authority"),
        Live::argument(call, "event"),
    );
    event.set("_producer_delivery", true).await?;
    let first = Live::optional(call, "original");
    let first = first.unwrap_or_else(|| Live::argument(call, "event"));
    let has_arrival = json!([first, "_relay_arrival"]);
    let Truth(has_arrival) = ask(call, "builtins:hasattr", has_arrival).await?;
    if !has_arrival {
        return Ok(json!(owner.make("admit_native", [&event]).await?));
    }
    // A plugin can make a new event, and then it needs the time of the first one.
    event
        .set("_relay_arrival", part_of(&first, "_relay_arrival"))
        .await?;
    ask::<Value>(call, ingress!("_check_arrival"), json!([owner, first])).await?;
    let is_message = Live::name(call, "gateway.session_authority:messaging_admission");
    let before = is_message.part_of("set", [true]).await?;
    let work = async {
        let named = json!({"after_prepare": Object::argument("after_prepare")});
        let saved = owner.make_named("admit_native", [&event], named).await?;
        Ok(json!(saved))
    };
    let end = async {
        is_message.call::<Value>("reset", [&before]).await?;
        Ok(())
    };
    and_then_always(work, end).await
}

/// Deletes the files that came with an event that is not saved. A file that another event needs stays.
async fn forget_files(call: &Call) -> Result<Value, HermesError> {
    let payload = Live::argument(call, "payload");
    let envelope = payload.part_of("__getitem__", [ENVELOPE]).await?;
    let Some(files) = envelope.make("get", ["media"]).await? else {
        return Ok(Value::Null);
    };
    if files.is_true().await? {
        let owner = Object::argument("authority");
        let forget = Object::name("gateway.session_ingress_media:release_unheld_media");
        let args = json!([forget, part_of(&owner, "persistence"), files]);
        let named = json!({"retain_history": false});
        let thread = Live::name(call, TO_THREAD);
        thread.call_named::<IgnoredAny>("", args, named).await?;
    }
    Ok(Value::Null)
}

/// The list of the work of the profile.
async fn list(call: &Call) -> Result<Live<'_>, HermesError> {
    let store = "gateway.platforms.api_server_store:authority_store";
    let store = Live::name(call, store)
        .part_of("", given(["authority"]))
        .await?;
    store.part("admissions").await
}

async fn saved(call: &Call) -> Result<Value, HermesError> {
    let [sender, id] = given(["principal", "request_id"]);
    let named = json!({"principal_id": sender, "request_id": id});
    let rows = list(call).await?.make_named("match", (), named).await?;
    Ok(json!(rows))
}

/// The receipt of an event that is in the list already. Another event with the same name is an error.
async fn again(call: &Call) -> Result<Value, HermesError> {
    let rows = Live::argument(call, "rows");
    if !rows.is_true().await? {
        return Ok(Value::Null);
    }
    let first = later(&rows, "__getitem__", json!([0]), json!({}));
    let id = json!({"admission_id": part_of(first, "admission_id")});
    let row = later(list(call).await?, "get", json!([]), id);
    let row = Live::name(call, "dataclasses:asdict")
        .part_of("", [row])
        .await?;
    let [owner, event, payload] = given(["authority", "event", "payload"]);
    let is_same = json!([row, payload, event]);
    if rows.length().await? != 1
        || !ask::<Truth>(call, ingress!("_same_delivery"), is_same)
            .await?
            .0
    {
        return Err(refusal("admission_conflict", None, None));
    }
    let receipt = Live::name(call, ingress!("_duplicate"));
    let receipt = receipt.make("", json!([owner, event, row])).await?;
    Ok(json!(receipt))
}

/// The same event as an earlier version saved it: a command in it was allowed.
fn old_form(payload: &Value) -> Option<Value> {
    let mut old = payload.clone();
    let event = old.get_mut(ENVELOPE)?.get_mut("event")?.as_object_mut()?;
    event.insert("allow_gateway_control".to_owned(), true.into());
    Some(old)
}

/// The part of a row that tells what came from the service.
#[derive(Deserialize)]
struct Saved {
    payload: Plain,
}

/// Whether the saved event is the one that came now. A field that an earlier version did not save does not count.
async fn is_same_delivery(call: &Call) -> Result<bool, Halt> {
    let Saved { payload: saved } = or_python(call.get("row"))?;
    let Plain(mut payload) = or_python(call.get("payload"))?;
    let envelope = or_python(saved.0.get(ENVELOPE).and_then(Value::as_object))?;
    let given = payload.get_mut(ENVELOPE).and_then(Value::as_object_mut);
    let given = or_python(given)?;
    let has = |name: &str| envelope.contains_key(name);
    let mut without = Vec::new();
    if !has(NEW) {
        without.push(NEW);
    }
    let is_changed = has("ingress_sha256");
    if !is_changed && !has("webhook_delivery") && !has("webhook_route") {
        without.extend(["webhook_delivery", "webhook_route"]);
        if !has("provenance") && given.contains_key("provenance") {
            without.push("provenance");
        }
    }
    let there = Object::argument("payload");
    let mut changes = Vec::new();
    for name in without {
        or_python(given.remove(name))?;
        let envelope = later(&there, "__getitem__", json!([ENVELOPE]), json!({}));
        changes.push(later(envelope, "pop", json!([name]), json!({})));
    }
    let old = or_python(old_form(&payload))?;
    // The caller sees the event without these fields too.
    if !changes.is_empty() {
        together(call, changes).await?;
    }
    if !is_changed {
        return Ok([&payload, &old].iter().any(|form| equal(form, &saved.0)));
    }
    // A plugin changed the event before it was saved, and the service sends it as it was.
    let raw = part_of(Object::argument("event"), "raw_message");
    for form in [&payload, &old] {
        let sum = "gateway.session_ingress_media:ingress_fingerprint";
        let sum: Value = ask(call, sum, json!([PlainRef(form), raw])).await?;
        if Some(&sum) == envelope.get("ingress_sha256") {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn answer_again(call: &Call) -> Result<Value, HermesError> {
    let (owner, event) = (
        Live::argument(call, "authority"),
        Live::argument(call, "event"),
    );
    event.set("_webhook_duplicate", true).await?;
    let receipt = owner.part_of("_receipt", given(["row"])).await?;
    let args = json!([owner, receipt]);
    ask::<IgnoredAny>(call, ingress!("finalize_webhook"), args).await?;
    Ok(json!(receipt))
}

/// Finds an event that an earlier version saved under the name in a header. The header has no signature, so the event
/// must be the same in all other things. An event of this version is never found so.
async fn again_under_old_name(call: &Call) -> Result<Value, Halt> {
    let event = Live::argument(call, "event");
    let old: Option<Tuple<(String, String)>> = event.field("_webhook_pre_upgrade_key").await?;
    let Some(Tuple { items: (chat, id) }) = old else {
        return Ok(Value::Null);
    };
    let sender: String = or_python(call.get("principal"))?;
    let sender = sender.strip_prefix(SENDER_KIND).unwrap_or(&sender);
    let mut sender = or_python(parse(sender).ok())?;
    let place = sender.get_mut(2);
    *or_python(place)? = chat.into();
    let sender = or_python(json_dumps_compact(&sender).ok())?;
    let owner = Object::argument("authority");
    let args = json!([owner, format!("{SENDER_KIND}{sender}"), id]);
    let rows = Live::name(call, ingress!("_committed"));
    let rows = rows.part_of("", args).await?;
    if rows.length().await? != 1 {
        return Ok(Value::Null);
    }
    let row = or_python(rows.item(0).await?)?;
    let envelope = later(
        part_of(&row, "payload"),
        "__getitem__",
        json!([ENVELOPE]),
        json!({}),
    );
    let Truth(is_new) = ask(call, "operator:contains", json!([envelope, NEW])).await?;
    if is_new {
        return Ok(Value::Null);
    }
    let row = Live::name(call, "dataclasses:asdict")
        .part_of("", [row])
        .await?;
    let payload = Object::argument("payload");
    let payload = made(ingress!("_keyed_as"), json!([owner, payload, row]));
    let is_same = json!([row, payload, event]);
    let Truth(is_same) = ask(call, ingress!("_same_delivery"), is_same).await?;
    if !is_same {
        return Ok(Value::Null);
    }
    let receipt = Live::name(call, ingress!("_duplicate"));
    let receipt = receipt.make("", json!([owner, event, row])).await?;
    Ok(json!(receipt))
}

/// A copy of the event with the names of a saved one: its chat, its message and the conversation that belongs to them.
async fn with_name_of(call: &Call) -> Result<Value, Halt> {
    let Plain(mut payload) = or_python(call.get("payload"))?;
    let Saved { payload: saved } = or_python(call.get("row"))?;
    let saved = or_python(saved.0.get(ENVELOPE))?;
    let envelope = or_python(payload.get_mut(ENVELOPE))?;
    for (part, name) in [("source", "chat_id"), ("event", "message_id")] {
        let value = saved.get(part).and_then(|part| part.get(name));
        let value = or_python(value)?.clone();
        let part = envelope.get_mut(part).and_then(Value::as_object_mut);
        or_python(part)?.insert(name.to_owned(), value);
    }
    let runner = part_of(Object::argument("authority"), "runner");
    let source = "gateway.session_envelope:restore_native_source";
    let source = made(source, json!([PlainRef(&payload), runner]));
    let chat = later(
        &runner,
        "session_store._generate_session_key",
        json!([source]),
        json!({}),
    );
    let chat: Value = ask(call, "builtins:str", json!([chat])).await?;
    payload[ENVELOPE]["route"] = chat;
    Ok(Plain(payload).into())
}

/// Ends the conversation of an event after the agent did its work. Only the gateway that did the work may end it.
async fn close(call: &Call) -> Result<Value, Halt> {
    let status: Word = or_python(call.need(STATUS))?;
    if status.text() != "terminal" {
        return Ok(false.into());
    }
    let generation: Value = or_python(call.need(GENERATION))?;
    if generation.is_null() {
        return Ok(false.into());
    }
    let [owner, receipt] = given(["authority", "receipt"]);
    let store = "gateway.platforms.api_server_store:authority_store";
    let store = Live::name(call, store).part_of("", [&owner]).await?;
    let named = json!({
        "session_id": part_of(&receipt, "ref.session_id"),
        "admission_id": part_of(&receipt, "admission_id"),
        "generation": generation,
        "admission_epoch": part_of(&receipt, "authority_epoch"),
        "reason": "webhook_complete",
    });
    let end = "runtime.end_after_settlement";
    let args = json!([part_of(&owner, "epoch")]);
    Ok(store.call_named(end, args, named).await?)
}

/// Ends the conversations of events whose work ended before a restart. The rules of today must still allow them.
async fn close_old(call: &Call) -> Result<Value, HermesError> {
    let list = list(call).await?;
    let ids: Vec<Value> = list.call("unfinalized_webhook_admissions", ()).await?;
    let mut results = serde_json::Map::new();
    for id in ids {
        let id = json!({"admission_id": id});
        let Some(row) = list.make_named("get", (), id).await? else {
            continue;
        };
        let session: String = row.field("target_session_id").await?;
        let row = Live::name(call, "dataclasses:asdict")
            .part_of("", [row])
            .await?;
        let result = match close_one(call, &row, &session).await {
            Ok(true) => "finalized",
            Ok(false) => "unchanged",
            Err(error) if error.is("builtins:KeyError") || is_a(call, &error, refused()).await => {
                "unavailable"
            }
            Err(error) => return Err(error),
        };
        results.insert(session, result.into());
    }
    Ok(results.into())
}

fn refused() -> Object {
    Object::name(ingress!("AuthorityRefusal"))
}

async fn close_one(call: &Call, row: &Live<'_>, session: &str) -> Result<bool, HermesError> {
    let owner = Live::argument(call, "authority");
    let runner = owner.part("runner").await?;
    let payload = row.part_of("__getitem__", ["payload"]).await?;
    let envelope = payload.part_of("__getitem__", [ENVELOPE]).await?;
    let chat = later(&envelope, "__getitem__", json!(["route"]), json!({}));
    let entry = runner.make("session_store.lookup_by_session_key", [chat]);
    let conflict = || refusal("admission_conflict", None, None);
    let entry = entry.await?.ok_or_else(conflict)?;
    let place = [part_of(&entry, "session_id")];
    if owner.call::<Value>("logical_owner", place).await? != session {
        return Err(conflict());
    }
    let origin = entry.child("origin").await?;
    let adapter = match &origin {
        Some(origin) => runner.make("_adapter_for_source", [origin]).await?,
        None => None,
    };
    let place = json!([part_of(&owner, "profile_id"), session]);
    let place = made("gateway.session_contract:SessionRef", place);
    let target = later(&owner, "physical_target", json!([place]), json!({}));
    let args = json!([runner, payload, target, origin, adapter]);
    let check = "gateway.session_envelope:check_native_route";
    ask::<IgnoredAny>(call, check, args).await?;
    let receipt = later(&owner, "_receipt", json!([row]), json!({}));
    let args = json!([owner, receipt]);
    let Truth(is_closed) = ask(call, ingress!("finalize_webhook"), args).await?;
    Ok(is_closed)
}
