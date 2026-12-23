//! The work that an event starts: a conversation of the agent, or a timed job. Here is also the list of the deliveries
//! that must not have their effect two times.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::identity::Delivery;
use crate::gateway::{
    profiles::{
        http::{
            Halt, Reply, Word, ask, finish, is_a, later, made, or_python, part_of, text_of,
            together,
        },
        served::{TO_THREAD, is_set, own},
    },
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Record, Truth, Tuple, members},
    },
};

macro_rules! adapter {
    ($name:literal) => {
        concat!("gateway.platforms.webhook:WebhookAdapter.", $name)
    };
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(adapter!("_admission_source"), &[], |call| {
        Box::pin(async move { finish(source(&call).await) })
    }),
    Rule::flow(adapter!("_admit_agent_run"), &[], |call| {
        Box::pin(async move { finish(admit(&call).await) })
    }),
    Rule::flow(adapter!("_finalize_delivery"), &[], |call| {
        Box::pin(async move { Some(Answer::result(close_at_end(&call).await)) })
    }),
    Rule::flow(adapter!("_end_webhook_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(close(&call).await)) })
    }),
    Rule::flow(adapter!("_handle_cron_trigger"), &[], |call| {
        Box::pin(async move { finish(start_job(&call).await) })
    }),
    Rule::flow(adapter!("_fire_cron_job"), &[], |call| {
        Box::pin(async move { finish(run_job(&call).await) })
    }),
    Rule::flow(adapter!("_apply_skills"), &[], |call| {
        Box::pin(async move { finish(add_skill(&call).await) })
    }),
    Rule::flow(adapter!("_claim_non_durable_delivery"), &[], |call| {
        Box::pin(async move { finish(claim(&call).await) })
    }),
    Rule::flow(adapter!("_release_deliveries"), &[], |call| {
        Box::pin(async move { finish(release(&call).await) })
    }),
];

const CLAIMS: &str = "_replay_claim_lock";
const OS_ERROR: &str = "builtins:OSError";

fn text(call: &Call, name: &str) -> Result<String, Halt> {
    or_python(call.get(name))
}

/// The delivery with this name on the route and the profile of the call.
fn delivery(call: &Call, id: &str) -> Result<Delivery, Halt> {
    let profile: Option<String> = or_python(call.get("profile"))?;
    let route = text(call, "route_name")?;
    Ok(Delivery::new(profile.as_deref(), &route, id))
}

/// Starts the work in a task of its own. The adapter keeps the task until its end.
async fn in_background(call: &Call, work: Value) -> Result<(), HermesError> {
    let own = Object::argument("self");
    let task = Live::name(call, "asyncio:create_task");
    let task = task.later("", [work]).await?;
    let end = json!([part_of(&own, "_background_tasks.discard")]);
    let calls = vec![
        later(&own, "_background_tasks.add", json!([task]), json!({})),
        later(&task, "add_done_callback", end, json!({})),
    ];
    together(call, calls).await
}

/// Who sends the event, and in which chat. Each delivery has a chat of its own.
async fn source(call: &Call) -> Result<Value, Halt> {
    let chat = delivery(call, &text(call, "delivery_id")?)?.chat_id();
    let route = text(call, "route_name")?;
    let fields = json!({
        "chat_id": chat,
        "chat_name": format!("webhook/{route}"),
        "chat_type": "webhook",
        "user_id": format!("webhook:{route}"),
        "user_name": route,
    });
    let source = own(call).part_of_named("build_source", (), fields).await?;
    let profile: Option<String> = call.get("profile").flatten();
    if let Some(profile) = profile.filter(|profile| !profile.is_empty()) {
        // The address of the request names the profile, so the rules for chats cannot choose another one.
        let set = |name: &str, value: Value| made("builtins:setattr", json!([source, name, value]));
        let calls = vec![
            set("profile", profile.into()),
            set("profile_route_rejected", false.into()),
            set("_rejected_route_profile", Value::Null),
        ];
        together(call, calls).await?;
    }
    Ok(json!(source))
}

/// Gives the event to the agent. The result is `accepted` or `duplicate`, and nothing when the gateway could not save
/// the event.
async fn admit(call: &Call) -> Result<Value, Halt> {
    let (id, route) = (text(call, "delivery_id")?, text(call, "route_name")?);
    let chat = delivery(call, &id)?.chat_id();
    let Plain(settings) = or_python(call.get("route_config"))?;
    let old_id: Option<String> = or_python(call.get("pre_upgrade_id"))?;
    let old_chat = old_id.filter(|id| !id.is_empty()).map(|id| {
        let old = delivery(call, &id)?.chat_id();
        Ok::<_, Halt>(Tuple { items: (old, id) })
    });
    let old_chat = old_chat.transpose()?;
    let own = own(call);
    let [payload, now, profile] = ["payload", "now", "profile"].map(Object::argument);
    let target = settings.get("deliver").cloned();
    let target = target.unwrap_or_else(|| json!("log"));
    let extra = settings.get("deliver_extra").cloned();
    let extra = Plain(extra.unwrap_or_else(|| json!({})));
    // The answer goes out for this profile, so its bot, its chats and its logins are the ones that count.
    let info = json!({
        "deliver": target,
        "profile": profile,
        "deliver_extra": later(&own, "_render_delivery_extra", json!([extra, payload]), json!({})),
        "route": route,
        "mirror": settings.get("mirror_to_session") == Some(&Value::Bool(true)),
    });
    let step = |method, args| later(&own, method, args, json!({}));
    let since = Tuple {
        items: (now.clone(), &chat),
    };
    let calls = vec![
        step("_delivery_info.__setitem__", json!([chat, info])),
        step("_delivery_info_created.__setitem__", json!([chat, now])),
        step("_delivery_info_order.append", json!([since])),
        step("_prune_delivery_info", json!([now])),
    ];
    together(call, calls).await?;
    let time = json!([0, Object::name("gateway.platforms.webhook:UTC")]);
    let event = json!({
        // The text comes from another service. A `/` at its start is no command.
        "text": Object::argument("prompt"),
        "allow_gateway_control": false,
        "message_type": Object::name("gateway.platforms.webhook:MessageType.TEXT"),
        "source": step("_admission_source", json!([route, profile, id])),
        "raw_message": payload,
        "message_id": id,
        "timestamp": made("gateway.platforms.webhook:datetime.fromtimestamp", time),
    });
    let event = Live::name(call, "gateway.platforms.webhook:MessageEvent")
        .part_of_named("", (), event)
        .await?;
    event
        .call::<Value>("set_webhook_delivery_platforms", [target])
        .await?;
    if let Some(old) = old_chat {
        event.set("_webhook_pre_upgrade_key", old).await?;
    }
    let save = Live::name(call, "gateway.platforms.webhook_ingress:admit_producer");
    let receipt = match save.make("", json!([own, event])).await {
        Err(error) if !error.is_cancel() => {
            let refused = Object::name("gateway.platforms.webhook:AuthorityRefusal");
            if is_a(call, &error, refused).await {
                let detail = error.field("detail");
                let detail = is_true(detail).then(|| format!(": {}", str_of(detail)));
                tracing::error!(
                    "[webhook] Delivery {id} on route {route} refused ({}){}",
                    str_of(error.field("reason")),
                    detail.unwrap_or_default()
                );
            } else {
                tracing::error!("[webhook] Durable admission failed for {id}: {error}");
            }
            return Ok(Value::Null);
        }
        receipt => receipt?,
    };
    if is_set(&event, "_webhook_duplicate").await? {
        return Ok("duplicate".into());
    }
    if let Some(receipt) = receipt {
        finish_later(call, &own, &event, &receipt).await?;
        return Ok("accepted".into());
    }
    // A plugin took the event, so there is nothing saved. Its answer goes to the target of this request.
    let reply: Option<Value> = event.known_field("_consumer_reply").await?;
    if let Some(reply) = reply.filter(is_true) {
        let target = step("_delivery_info.get", json!([chat]));
        let check = "gateway.platforms.webhook_delivery:snapshot_destination";
        let target = made(check, json!([own, target]));
        own.call::<IgnoredAny>("_deliver_to", json!([target, chat, reply]))
            .await?;
    }
    Ok("accepted".into())
}

/// Ends the conversation when the agent is ready.
async fn finish_later(
    call: &Call,
    own: &Live<'_>,
    event: &Live<'_>,
    receipt: &Live<'_>,
) -> Result<(), HermesError> {
    let runner = own.part("_message_handler.__self__").await?;
    let find = Live::name(call, "gateway.session_authorities:authority_for_profile_id");
    let place = json!([runner, part_of(receipt, "ref.profile_id")]);
    let owner = match find.make("", place).await? {
        Some(owner) => Some(owner),
        None => {
            find.other("gateway.session_authorities:active_authority")
                .make("", [&runner])
                .await?
        }
    };
    let args = json!([event, owner, receipt]);
    in_background(call, later(own, "_finalize_delivery", args, json!({}))).await
}

async fn close_at_end(call: &Call) -> Result<Value, HermesError> {
    let receipt = Live::argument(call, "receipt");
    let id: Value = receipt.field("admission_id").await?;
    let work = async {
        let (event, owner) = (
            Live::argument(call, "event"),
            Live::argument(call, "authority"),
        );
        let store = "gateway.platforms.api_server_store:authority_store";
        let store = Live::name(call, store).part_of("", [&owner]).await?;
        let find = async || {
            let id = json!({"admission_id": id});
            store.part_of_named("admissions.get", (), id).await
        };
        let mut row = find().await?;
        let state = row.field::<Word>("status").await?.text();
        if state == "queued" || state == "started" {
            let now = made("asyncio:get_running_loop", json!([]));
            let end = later(now, "create_future", json!([]), json!({}));
            let end = owner.later("waiters.setdefault", json!([id, end])).await?;
            // An end of this task must not end the wait of the others.
            ask::<IgnoredAny>(call, "asyncio:shield", json!([end])).await?;
            row = find().await?;
        }
        let row = made("dataclasses:asdict", json!([row]));
        let receipt = later(&owner, "_receipt", json!([row]), json!({}));
        let receipt = Tuple {
            items: (&owner, receipt),
        };
        event.set("_webhook_receipt", receipt).await?;
        let args = json!([event, part_of(&event, "source.chat_id")]);
        own(call).call::<Value>("_end_webhook_session", args).await
    };
    match work.await {
        Err(error) if !error.is_cancel() => {
            let id = str_of(&id);
            tracing::error!("[webhook] Could not finalize admitted delivery {id}: {error}");
        }
        done => {
            done?;
        }
    }
    Ok(Value::Null)
}

async fn close(call: &Call) -> Result<Value, HermesError> {
    let event = Live::argument(call, "event");
    if let Some(receipt) = event.child("_webhook_receipt").await? {
        let args = json!([receipt.item(0).await?, receipt.item(1).await?]);
        let close = "gateway.platforms.webhook_ingress:finalize_webhook";
        ask::<IgnoredAny>(call, close, args).await?;
    }
    Ok(Value::Null)
}

/// Starts a timed job now. The text of the event is only for this run of the job.
async fn start_job(call: &Call) -> Result<Reply, Halt> {
    let Plain(settings) = or_python(call.get("route_config"))?;
    let job = str_of(or_python(settings.get("cron_job"))?);
    let [prompt, route, kind, id] = ["prompt", "route_name", "event_type", "delivery_id"];
    let (prompt, route) = (text(call, prompt)?, text(call, route)?);
    let (kind, id) = (text(call, kind)?, text(call, id)?);
    let context = format!(
        "This run was triggered by webhook event '{kind}' on route '{route}' (not the schedule).\n\n{prompt}"
    );
    tracing::info!("[webhook] cron-trigger event={kind} route={route} job={job} delivery={id}");
    let args = json!([job, context, route, Object::argument("profile")]);
    let own = own(call);
    in_background(call, later(&own, "_fire_cron_job", args, json!({}))).await?;
    let body = json!({
        "status": "accepted", "route": route, "cron_job": job, "event": kind, "delivery_id": id,
    });
    Ok(Reply::new(202, body))
}

/// Runs a timed job in a worker thread, because it can take minutes. The job is one of the profile of the event.
async fn run_job(call: &Call) -> Result<Value, Halt> {
    let (job, route) = (text(call, "job_ref")?, text(call, "route_name")?);
    let run = Object::name("tools.cronjob_tools:execute_job_for_event");
    let args = json!([
        run,
        Object::argument("job_ref"),
        Object::argument("event_context")
    ]);
    let (own, thread) = (own(call), Live::name(call, TO_THREAD));
    let work = async {
        let profile = [Object::argument("profile")];
        let result = own.within("_profile_scope", profile, thread.part_of("", args));
        let result = result.await?;
        let Truth(is_good) = result.call("get", ["success"]).await?;
        if !is_good {
            let why: Value = result.call("get", ["error"]).await?;
            let why = str_of(&why);
            tracing::warn!(
                "[webhook] cron-trigger job={job} route={route} did not complete cleanly: {why}"
            );
        }
        Ok(json!(result))
    };
    let done: Result<Value, HermesError> = work.await;
    match done {
        Err(error) if !error.is_cancel() => {
            tracing::error!("[webhook] cron-trigger failed job={job} route={route}: {error}");
            Ok(Value::Null)
        }
        done => Ok(done?),
    }
}

/// Puts the event into the text of the first skill that is there. A `/name` in the text would be a command.
async fn add_skill(call: &Call) -> Result<Value, Halt> {
    let Plain(skills) = or_python(call.get("skills"))?;
    let skills = or_python(members(&skills))?;
    let prompt = Object::argument("prompt");
    let work = async {
        let known = Live::name(call, "agent.skill_commands:get_skill_commands");
        let known = known.part_of("", ()).await?;
        for skill in skills {
            let skill = str_of(skill);
            let command = format!("/{skill}");
            let Truth(is_there) = known.call("__contains__", [&command]).await?;
            if !is_there {
                tracing::warn!("[webhook] Skill '{skill}' not found");
                continue;
            }
            let text = known.other("agent.skill_commands:build_skill_invocation_message");
            let named = json!({"user_instruction": prompt});
            let text: Value = text.call_named("", [command], named).await?;
            if is_true(&text) {
                return Ok(Some(text));
            }
        }
        Ok(None)
    };
    let done: Result<_, HermesError> = work.await;
    match done {
        Err(error) if !error.is_cancel() => {
            let why = text_of(call, &error).await;
            tracing::warn!("[webhook] Skill loading failed: {why}");
            Ok(json!(prompt))
        }
        text => Ok(text?.unwrap_or_else(|| json!(prompt))),
    }
}

/// What the list of the deliveries says about one.
enum Claim {
    New,
    Known,
    /// The gateway could not save it, so the event must come again.
    NotSaved,
}

/// Notes a delivery before its effect. The result is the answer for a delivery that is known already.
///
/// The delivery comes into the memory only after it is on the disk. The lock makes a second request wait for the first
/// one, so that it never gets `duplicate` for a delivery that had no effect.
async fn claim(call: &Call) -> Result<Answer, Halt> {
    let Record::<Delivery> { fields, .. } = or_python(call.get("identity"))?;
    let Delivery { route, id, .. } = &fields;
    let own = own(call);
    let [identity, home, now] = ["identity", "home", "now"].map(Object::argument);
    let work = async {
        let seen = own.call("_delivery_seen", json!([identity, now])).await?;
        if let Truth(true) = seen {
            tracing::info!("[webhook] Skipping duplicate delivery {id} on route {route}");
            return Ok(Claim::Known);
        }
        let save = Object::name("gateway.platforms.webhook_replay:claim");
        let args = json!([
            save,
            home,
            route,
            id,
            now,
            part_of(&own, "_idempotency_ttl")
        ]);
        let receipt = match Live::name(call, TO_THREAD).part_of("", args).await {
            Err(error) if is_a(call, &error, Object::name(OS_ERROR)).await => {
                tracing::error!(
                    "[webhook] Could not persist the replay receipt for route {route}: {error}"
                );
                return Ok(Claim::NotSaved);
            }
            receipt => receipt?,
        };
        let args = json!([identity, part_of(&receipt, "at"), now]);
        own.call::<Value>("_remember_delivery", args).await?;
        let Truth(is_new) = receipt.field("fresh").await?;
        if !is_new {
            tracing::info!(
                "[webhook] Skipping delivery {id} on route {route}: receipt from before a restart"
            );
            return Ok(Claim::Known);
        }
        Ok(Claim::New)
    };
    Ok(match own.hold(CLAIMS, work).await? {
        Claim::New => Value::Null.into(),
        Claim::Known => Reply::new(200, json!({"status": "duplicate", "delivery_id": id})).into(),
        Claim::NotSaved => {
            Reply::error(503, "Replay receipt unavailable; retry this delivery").into()
        }
    })
}

/// Forgets deliveries that had no effect, on the disk and in the memory, so that the service can send them again.
async fn release(call: &Call) -> Result<Value, Halt> {
    let route = text(call, "route_name")?;
    let ids: Value = or_python(call.get("delivery_ids"))?;
    let known = or_python(members(&ids))?.iter().map(|id| {
        let fields = delivery(call, or_python(id.as_str())?)?;
        Ok::<_, Halt>(Record {
            class: "gateway.platforms.webhook:_WebhookDeliveryIdentity".to_owned(),
            fields,
        })
    });
    let known = known.collect::<Result<Vec<_>, _>>()?;
    let own = own(call);
    let home = Live::name(call, "gateway.platforms.webhook:get_hermes_home");
    let profile = [Object::argument("profile")];
    let home = own.within("_profile_scope", profile, home.part_of("", ()));
    let home = home.await?;
    let work = async {
        let forget = Object::name("gateway.platforms.webhook_replay:release");
        let all = made("builtins:tuple", json!([Object::argument("delivery_ids")]));
        let forget = json!([forget, home, route, all]);
        match ask::<Value>(call, TO_THREAD, forget).await {
            Err(error) if is_a(call, &error, Object::name(OS_ERROR)).await => tracing::error!(
                "[webhook] Could not release replay receipts on route {route}: {error}"
            ),
            done => drop(done?),
        }
        let forget = |known| {
            let args = json!([known, null]);
            later(&own, "_seen_deliveries.pop", args, json!({}))
        };
        together(call, known.iter().map(forget).collect()).await
    };
    own.hold(CLAIMS, work).await?;
    Ok(Value::Null)
}
