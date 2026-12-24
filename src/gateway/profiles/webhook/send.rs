//! The way of an answer out: into the log, to a comment on GitHub, or to a chat of another app.
//!
//! An answer of a profile goes out only through the bots, the chats and the logins of that profile.

use serde_json::{Map, Value, json};

use super::{
    delivery::is_repository,
    routes::{OLD_PLATFORMS, is_known_platform},
};
use crate::gateway::{
    profiles::{
        http::{Halt, Made, ask, finish, later, made, or_python, text_of},
        served::{TO_THREAD, is_set, own, quiet},
    },
    python::{is_true, quoted, repr, str_of, whole_number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth},
    },
};

macro_rules! adapter {
    ($name:literal) => {
        concat!("gateway.platforms.webhook:WebhookAdapter.", $name)
    };
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(adapter!("send"), &[], |call| {
        Box::pin(async move { finish(send(&call).await) })
    }),
    Rule::flow(adapter!("_deliver_to"), &[OLD_PLATFORMS], |call| {
        Box::pin(async move { finish(deliver(&call).await) })
    }),
    Rule::flow(adapter!("_direct_deliver"), &[], |call| {
        Box::pin(async move { finish(deliver_now(&call).await) })
    }),
    Rule::flow(adapter!("_deliver_github_comment"), &[], |call| {
        Box::pin(async move { finish(comment(&call).await) })
    }),
    Rule::flow(adapter!("_deliver_cross_platform"), &[], |call| {
        Box::pin(async move { finish(deliver_to_app(&call).await) })
    }),
    Rule::flow(adapter!("_mirror_delivery"), &[], |call| {
        Box::pin(async move { finish(mirror(&call).await) })
    }),
];

fn sent() -> Value {
    result(json!({"success": true}))
}

fn failed(why: impl Into<Value>) -> Value {
    result(json!({"success": false, "error": why.into()}))
}

fn result(fields: Value) -> Value {
    json!(Made::by(
        "gateway.platforms.webhook:SendResult",
        json!([]),
        fields
    ))
}

/// The answer of the agent for the sender of an event.
async fn send(call: &Call) -> Result<Value, Halt> {
    let Plain(chat) = or_python(call.get("chat_id"))?;
    let shown = str_of(&chat);
    let content = json!([Object::argument("content")]);
    // Nobody reads this chat, so the agent says with a mark that it has nothing to say.
    let is_silent = "gateway.platforms.webhook:is_autonomous_silence_response";
    let Truth(is_silent) = ask(call, is_silent, content).await?;
    if is_silent {
        tracing::info!("[webhook] Response for {shown} is a silence marker — not delivering");
        return Ok(sent());
    }
    let find = "gateway.platforms.webhook_delivery:retained_destination";
    let place = json!([Object::argument("self"), chat]);
    let delivery = match Live::name(call, find).part_of("", place).await {
        Err(error) if !error.is_cancel() => {
            tracing::warn!("[webhook] Destination unavailable for {shown}: {error}");
            return Ok(failed("Webhook destination unavailable or unauthorized"));
        }
        delivery => delivery?,
    };
    let args = json!([delivery, chat, Object::argument("content")]);
    Ok(own(call).call("_deliver_to", args).await?)
}

/// The target of an answer.
struct Target {
    app: String,
    /// The names of the chat, or of the repository and the pull request.
    place: Map<String, Value>,
    /// The profile of the event. Without one it is the first profile.
    profile: Value,
}

impl Target {
    fn read(call: &Call) -> Result<Self, Halt> {
        let Plain(delivery) = or_python(call.get("delivery"))?;
        let app = match delivery.get("deliver") {
            None => "log".to_owned(),
            Some(app) => or_python(app.as_str())?.to_owned(),
        };
        let place = match delivery.get("deliver_extra") {
            None => Map::new(),
            Some(place) => or_python(place.as_object())?.clone(),
        };
        Ok(Self {
            app,
            place,
            profile: delivery.get("profile").cloned().unwrap_or_default(),
        })
    }

    fn get(&self, name: &str) -> Value {
        self.place.get(name).cloned().unwrap_or_else(|| json!(""))
    }
}

/// Sends an answer of the agent to its target.
async fn deliver(call: &Call) -> Result<Value, Halt> {
    let Target { app, .. } = Target::read(call)?;
    let content: String = or_python(call.get("content"))?;
    let args = ["content", "delivery"].map(Object::argument);
    let own = own(call);
    match app.as_str() {
        "log" => {
            let Plain(chat) = or_python(call.get("chat_id"))?;
            let (chat, count) = (str_of(&chat), content.chars().count());
            tracing::info!("[webhook] Response for {chat} ({count} chars)");
            tracing::debug!("[webhook] Response text for {chat}: {content}");
            Ok(sent())
        }
        "github_comment" => Ok(own.call("_deliver_github_comment", args).await?),
        app => {
            let is_known = or_python(is_known_platform(call, app).await)?;
            if is_known && is_set(&own, "gateway_runner").await? {
                let [content, delivery] = args;
                let args = json!([app, content, delivery]);
                return Ok(own.call("_deliver_cross_platform", args).await?);
            }
            tracing::warn!("[webhook] Unknown deliver type: {app}");
            Ok(failed(format!("Unknown deliver type: {app}")))
        }
    }
}

/// Sends the text of an event to its target, without the agent.
async fn deliver_now(call: &Call) -> Result<Value, Halt> {
    let Target { app, .. } = Target::read(call)?;
    let content: String = or_python(call.get("content"))?;
    let args = ["content", "delivery"].map(Object::argument);
    Ok(match app.as_str() {
        "log" => {
            let count = content.chars().count();
            tracing::info!("[webhook] direct-deliver log-only ({count} chars)");
            tracing::debug!("[webhook] direct-deliver log-only text: {content}");
            sent()
        }
        "github_comment" => own(call).call("_deliver_github_comment", args).await?,
        app => {
            let [content, delivery] = args;
            let args = json!([app, content, delivery]);
            own(call).call("_deliver_cross_platform", args).await?
        }
    })
}

/// Writes the answer as a comment on a pull request, with the program `gh`.
async fn comment(call: &Call) -> Result<Value, Halt> {
    let target = Target::read(call)?;
    let (repository, number) = (target.get("repo"), target.get("pr_number"));
    if !is_true(&repository) || !is_true(&number) {
        tracing::error!("[webhook] github_comment delivery missing repo or pr_number");
        return Ok(failed("Missing repo or pr_number"));
    }
    // The two become arguments of a program, so nothing else than a number and a name may pass.
    let is_large = number
        .as_str()
        .is_some_and(|number| number.len() > 18 || !number.is_ascii());
    if is_large {
        return Err(Halt::ForPython);
    }
    let real = whole_number(&number).filter(|number| *number > 0);
    let Some(real) = real else {
        tracing::error!("[webhook] invalid pr_number: {}", repr(&number));
        return Ok(failed("Invalid pr_number"));
    };
    let repository = or_python(repository.as_str())?;
    if !is_repository(repository) {
        let repository = quoted(repository);
        tracing::error!("[webhook] invalid repo format: {repository}");
        return Ok(failed("Invalid repo format"));
    }
    let own = own(call);
    let command = json!([
        "gh",
        "pr",
        "comment",
        real.to_string(),
        "--repo",
        repository,
        "--body",
        Object::argument("content"),
    ]);
    // The login of the profile stays in Python.
    let environment = later(&own, "_github_env", json!([target.profile]), json!({}));
    let named = json!({
        "capture_output": true,
        "text": true,
        "encoding": "utf-8",
        "errors": "replace",
        "timeout": 30,
        "env": environment,
    });
    let run = Live::name(call, TO_THREAD);
    let run = async {
        let args = json!([Object::name("subprocess:run"), command]);
        let end = run.part_of_named("", args, named).await?;
        let code: Value = end.field("returncode").await?;
        if code == json!(0) {
            return Ok(None);
        }
        end.field("stderr").await.map(Some)
    };
    let end: Result<Option<Value>, HermesError> = run.await;
    match end {
        Ok(None) => {
            let number = str_of(&number);
            tracing::info!("[webhook] Posted comment on {repository}#{number}");
            Ok(sent())
        }
        Ok(Some(why)) => {
            tracing::error!("[webhook] gh pr comment failed: {}", str_of(&why));
            Ok(failed(why))
        }
        Err(error) if error.is("builtins:FileNotFoundError") => {
            tracing::error!(
                "[webhook] 'gh' CLI not found — install GitHub CLI for github_comment delivery"
            );
            Ok(failed("gh CLI not installed"))
        }
        Err(error) if !error.is_cancel() => {
            let why = text_of(call, &error).await;
            tracing::error!("[webhook] github_comment delivery error: {why}");
            Ok(failed(why))
        }
        Err(error) => Err(error.into()),
    }
}

/// Sends the text to a chat of another app.
async fn deliver_to_app(call: &Call) -> Result<Value, Halt> {
    let target = Target::read(call)?;
    let app: String = or_python(call.get("platform_name"))?;
    let own = own(call);
    if !is_set(&own, "gateway_runner").await? {
        return Ok(failed("No gateway runner for cross-platform delivery"));
    }
    let profile = &target.profile;
    let platform = json!([app]);
    let platform: Value = match ask(call, "gateway.platforms.webhook:Platform", platform).await {
        Err(error) if error.is("builtins:ValueError") => {
            // The home is enough to find the name of a plugin. The settings of the profile have its secrets.
            let home = "hermes_cli.profiles:get_profile_dir";
            let home = is_true(profile).then(|| made(home, json!([profile])));
            let hint = "hermes_cli.left_core_migration:platform_install_hint";
            let hint: Value = ask(call, hint, json!([app, home])).await?;
            let hint = str_of(&hint);
            return Ok(failed(format!("Unknown platform: {app}{hint}")));
        }
        platform => platform?,
    };
    let find = json!([platform, profile]);
    let Some(bot) = own.make("_find_adapter", find).await? else {
        return Ok(failed(format!("Platform {app} not connected")));
    };
    // The chat, the bot and its login are all the ones of the profile.
    let work = to_chat(&own, &bot, &target, &app, &platform);
    Ok(own.within("_profile_scope", [profile], work).await?)
}

async fn to_chat(
    own: &Live<'_>,
    bot: &Live<'_>,
    target: &Target,
    app: &str,
    platform: &Value,
) -> Result<Value, HermesError> {
    let profile = &target.profile;
    let mut chat = target.get("chat_id");
    if !is_true(&chat) {
        let config = own.part_of("_delivery_config", [profile]).await?;
        let Some(home) = config.make("get_home_channel", [platform]).await? else {
            return Ok(failed(format!("No chat_id or home channel for {app}")));
        };
        chat = home.field("chat_id").await?;
    }
    let topic = target.place.get("message_thread_id");
    let topic = topic.filter(|topic| is_true(topic));
    let topic = topic.or_else(|| target.place.get("thread_id"));
    // A bot that two profiles share takes an answer only for the chats of this profile.
    let place = json!([platform, profile, chat, topic]);
    let is_allowed = own.call("gateway_runner._shared_bot_target_allowed", place);
    let Truth(is_allowed) = is_allowed.await?;
    let shown = str_of(&chat);
    if !is_allowed {
        let profile = str_of(profile);
        return Ok(failed(format!(
            "{app}:{shown} is not routed to profile {profile}"
        )));
    }
    let content = Object::argument("content");
    let metadata = topic
        .filter(|topic| is_true(topic))
        .map(|topic| json!({"thread_id": topic}));
    let metadata = json!({"metadata": metadata});
    let result = bot
        .part_of_named("send", json!([chat, content]), metadata)
        .await?;
    let Truth(is_sent) = result.field("success").await?;
    if is_sent {
        let args = json!([app, shown, content, Object::argument("delivery"), topic]);
        own.call::<Value>("_mirror_delivery", args).await?;
    }
    Ok(json!(result))
}

/// Writes the text also into the conversation of the chat that got it, so that the agent there knows it. A route has
/// to ask for that. A problem here changes nothing for the message that is there already.
async fn mirror(call: &Call) -> Result<Value, Halt> {
    let Plain(delivery) = or_python(call.get("delivery"))?;
    if delivery.get("mirror") != Some(&Value::Bool(true)) {
        return Ok(Value::Null);
    }
    let get = |name: &str| or_python(call.get::<String>(name));
    let (app, chat, content) = (get("platform_name")?, get("chat_id")?, get("content")?);
    let route = delivery.get("route").filter(|route| is_true(route));
    let route = route.map_or_else(|| "webhook".to_owned(), str_of);
    let text = format!("[Webhook delivery: {route}]\n{content}");
    let named = json!({
        "source_label": "webhook",
        "thread_id": Object::argument("thread_id"),
        "role": "user",
    });
    let write = Live::name(call, "gateway.mirror:mirror_to_session");
    let work = async {
        let args = json!([app, chat, text]);
        let Truth(is_there) = write.call_named("", args, named).await?;
        if is_there {
            tracing::info!("[webhook] Route '{route}' delivery mirrored into {app}:{chat} session");
        } else {
            tracing::debug!(
                "[webhook] Route '{route}' delivery not mirrored into {app}:{chat} session"
            );
        }
        Ok(())
    };
    quiet(work, |error| {
        tracing::debug!(
            "[webhook] Route '{route}' delivery mirror into {app}:{chat} failed: {error}"
        );
    })
    .await?;
    Ok(Value::Null)
}
