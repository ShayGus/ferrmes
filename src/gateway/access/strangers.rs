//! What a person gets who may not write to the bot: a code for the owner, a short refusal, or nothing. It is
//! `gateway/run_inbound_unauthorized.py` of Hermes and a part of `gateway/run_inbound.py`.
//!
//! Without a list of allowed people, a stranger gets a code, and the owner lets the person in with it. With a list, an
//! answer would tell the stranger that the bot exists. So Hermes tells only the owner, one time for each stranger.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, text},
    ask::{Done, except, is_a, things},
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true, to_text},
    },
};

/// A stranger chooses this name. So it is short and has no sign that a chat app shows as a link.
const LONGEST_NAME: usize = 64;
const SIGNS: &str = "@<>[]()`*_~#";
const NOTIFIER: &str = "gateway.run_inbound:UnauthorizedOwnerNotifier";

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_offer_pairing_code",
        &[],
        |call| Gateway::of(&call).offer_code().await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_send_unauthorized_decline",
        &[],
        |call| Gateway::of(&call).decline().await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_report_ignored_dm",
        &[],
        |call| Gateway::of(&call).report().await
    ),
    Rule::plain(
        "gateway.run_inbound_unauthorized:pairing_profile_arg",
        &[".pairing_store.profile"],
        |call| {
            let profile = call.need::<Value>(".pairing_store.profile");
            let profile = profile.as_ref().and_then(Value::as_str);
            let profile = profile.filter(|name| !name.is_empty() && *name != "default");
            Some(
                profile
                    .map_or_else(String::new, |name| format!("-p {name} "))
                    .into(),
            )
        },
    ),
    function!(
        "gateway.run_inbound_unauthorized:pairing_code_reply",
        &[":CODE_TTL_SECONDS"],
        |call| {
            let hours = (call.need::<i64>(":CODE_TTL_SECONDS")? / 3600).max(1);
            let near = Live::argument(&call, "code");
            let [app, code]: [Value; 2] = [call.get("platform_name")?, call.get("code")?];
            let profile: Value = call.get("profile_arg")?;
            reply_with_code(&near, hours, [&app, &code, &profile]).await
        }
    ),
    function!(
        "gateway.run_inbound_unauthorized:pairing_rate_limited_reply",
        &[],
        |call| {
            let say = Live::name(&call, "gateway.run_inbound_unauthorized:t");
            say.call::<Value>("", ["gateway.pairing.rate_limited"])
                .await
        }
    ),
    function!(
        "gateway.run_inbound_unauthorized:unauthorized_owner_hint",
        &[],
        |call| {
            let near = Live::argument(&call, "platform_name");
            let names = ["platform_name", "user_id", "user_name", "hermes_home"];
            let [app, id, name, home] = names.map(|name| call.get::<Value>(name));
            hint(&near, [app?, id?, name?, home?]).await
        }
    ),
    function!(
        "gateway.run_inbound_unauthorized:UnauthorizedOwnerNotifier.__init__",
        &[],
        |call| {
            let this = Live::argument(&call, "self");
            let most = this.function::<i64>("builtins:int", [Object::argument("max_seen")]);
            async {
                let seen = this.made_by("collections:OrderedDict", ()).await?;
                this.set("_seen", seen).await?;
                this.set("_max_seen", most.await?.max(1)).await
            }
            .await
        }
    ),
    function!(
        "gateway.run_inbound_unauthorized:UnauthorizedOwnerNotifier.first_time",
        &[],
        |call| {
            let this = Live::argument(&call, "self");
            is_new(&this, &call.get("platform_name")?, &call.get("user_id")?).await
        }
    ),
    function!(
        "gateway.run_inbound_unauthorized:UnauthorizedOwnerNotifier.notify",
        &[],
        |call| {
            let [runner, source] = ["runner", "source"].map(|name| Live::argument(&call, name));
            tell_owner(&runner, &source, &call.get("hint")?).await
        }
    ),
];

/// The name of the app of a message.
async fn app_of(source: &Live<'_>) -> Done<Value> {
    let app = source.known_field("platform.value").await?;
    Ok(app.unwrap_or_else(|| "unknown".into()))
}

/// Hours in words, and what the person and the owner do with the code.
async fn reply_with_code(near: &Live<'_>, hours: i64, parts: [&Value; 3]) -> Done<Value> {
    let say = near.other("gateway.run_inbound_unauthorized:t");
    let length = if hours == 1 { "hour" } else { "hours" };
    let length = format!("gateway.pairing.validity_{length}");
    let length: Value = say
        .call_named("", [length], json!({"hours": hours}))
        .await?;
    let [app, code, profile] = parts;
    let approve = format!(
        "hermes {}pairing approve {} {}",
        text(near, profile).await?,
        text(near, app).await?,
        text(near, code).await?
    );
    let named = json!({"code": code, "validity": length, "approve_cmd": approve});
    say.call_named("", ["gateway.pairing.code_reply"], named)
        .await
}

/// One line for the owner: who wrote, and how to let the person in.
async fn hint(near: &Live<'_>, parts: [Value; 4]) -> Done<Value> {
    let [app, id, name, home] = parts;
    let clean = near.other("gateway.session:neutralize_untrusted_inline_text");
    let name = if is_true(&name) { name } else { "".into() };
    let named = json!({"max_chars": LONGEST_NAME});
    let name: String = clean.call_named("", [name], named).await?;
    let name = name.replace(|letter| SIGNS.contains(letter), "");
    let id = text(near, &id).await?;
    let who = match strip(&name) {
        "" => id,
        name => format!("{name} ({id})"),
    };
    let list = near.other("gateway.run_inbound_unauthorized:_allowlist_env_for_platform");
    let list: Value = list.call("", [&app]).await?;
    let say = near.other("gateway.run_inbound_unauthorized:t");
    let list: Value = if is_true(&list) {
        let named = json!({"env_var": list, "home": home});
        say.call_named("", ["gateway.unauthorized.owner_hint_env"], named)
            .await?
    } else {
        say.call("", ["gateway.unauthorized.owner_hint_generic"])
            .await?
    };
    let named = json!({"platform": app, "who": who, "allowlist": list, "home": home});
    say.call_named("", ["gateway.unauthorized.owner_notice"], named)
        .await
}

/// Whether the owner does not know this stranger yet.
async fn is_new(this: &Live<'_>, app: &Value, person: &Value) -> Done<bool> {
    let seen = this.part("_seen").await?;
    let key = Tuple {
        items: (app, text(this, person).await?),
    };
    if seen.call("__contains__", [&key]).await? {
        seen.call::<Value>("move_to_end", [&key]).await?;
        return Ok(false);
    }
    seen.call::<Value>("__setitem__", (&key, Value::Null))
        .await?;
    let most: usize = this.field("_max_seen").await?;
    while seen.length().await? > most {
        seen.call_named::<Value>("popitem", (), json!({"last": false}))
            .await?;
    }
    Ok(true)
}

/// Writes to the chat of the owner in the same app. Without such a chat the owner has only the log.
async fn tell_owner(runner: &Live<'_>, source: &Live<'_>, hint: &Value) -> Done<()> {
    let app: Value = source.field("platform").await?;
    let homes = runner.make("_home_channel_transports", ()).await?;
    for home in things(runner, json!(homes)).await? {
        let of: Value = home.value(0).await?;
        if of != app {
            continue;
        }
        let place = home.item(2).await?;
        let chat = match &place {
            Some(place) => place.field::<Value>("chat_id").await?,
            None => Value::Null,
        };
        let stranger: Value = source.field("chat_id").await?;
        // This chat is the one of the stranger, who must not get an answer.
        if text(runner, &chat).await? == text(runner, &stranger).await? {
            return Ok(());
        }
        let send = runner.part("_send_home_channel_message").await?;
        let message = format!("⚠️ {}", text(runner, hint).await?);
        let failed = "unauthorized-sender notice failed for %s:%s: %s";
        let args = (send, &app, place, home.item(3).await?, message, failed);
        let send = runner.made_by("functools:partial", args).await?;
        let show = runner.other("gateway.warning_notifications:present_notification");
        show.call_named::<Value>("", [send], json!({"platform": app}))
            .await?;
        return Ok(());
    }
    Ok(())
}

impl Gateway<'_> {
    /// Sends a code to a stranger in a private chat. Someone who writes many messages gets one answer.
    async fn offer_code(&self) -> Done<()> {
        let source = Live::argument(self.call, "source");
        let app = app_of(&source).await?;
        let Some(store) = self.this.make("_pairing_store_for", [&source]).await? else {
            let app = to_text(&app).unwrap_or_default();
            tracing::error!("Cannot offer pairing code on {app}: no pairing store");
            return Ok(());
        };
        let person: Value = source.field("user_id").await?;
        if is_true(&store.call("_is_rate_limited", (&app, &person)).await?) {
            return Ok(());
        }
        let name: Value = source.field("user_name").await?;
        let name = if is_true(&name) { name } else { "".into() };
        // Another program can hold the lock of the file, so a thread waits for it.
        let make = store.part("generate_code").await?;
        let code = self.name("asyncio:to_thread");
        let code: Value = match code.call("", (make, &app, &person, name)).await {
            Err(error) if is_a(&source, &error, &["builtins:OSError"]).await? => {
                let app = to_text(&app).unwrap_or_default();
                tracing::warn!("Could not record a pairing code on {app}");
                return Ok(());
            }
            code => code?,
        };
        let adapter = self.this.make("_delivery_adapter_for", [&source]).await?;
        let reply: Value = if is_true(&code) {
            let profile = self.name("gateway.run_inbound:pairing_profile_arg");
            let profile: Value = profile.call("", [&store]).await?;
            let write = self.name("gateway.run_inbound:pairing_code_reply");
            write.call("", (&app, &code, profile)).await?
        } else {
            let write = self.name("gateway.run_inbound:pairing_rate_limited_reply");
            write.call("", ()).await?
        };
        if let Some(adapter) = adapter {
            let chat: Value = source.field("chat_id").await?;
            adapter.call::<Value>("send", (chat, reply)).await?;
        }
        if !is_true(&code) {
            store
                .call::<Value>("_record_rate_limit", (&app, &person))
                .await?;
        }
        Ok(())
    }

    /// Sends one short refusal, and then nothing for some time. When Hermes cannot write that down, it sends nothing.
    async fn decline(&self) -> Done<()> {
        let source = Live::argument(self.call, "source");
        let app = app_of(&source).await?;
        let person: Value = source.field("user_id").await?;
        let Some(store) = self.this.make("_pairing_store_for", [&source]).await? else {
            return Ok(());
        };
        if is_true(&store.call("has_recent_decline", (&app, &person)).await?) {
            return Ok(());
        }
        let name = to_text(&app).unwrap_or_default();
        let record = store.part("record_decline").await?;
        let done = self.name("asyncio:to_thread");
        match done.call::<Value>("", (record, &app, &person)).await {
            Err(error) if is_a(&source, &error, &["builtins:OSError"]).await? => {
                tracing::warn!("Could not record an unauthorized-DM decline on {name}");
                return Ok(());
            }
            done => done?,
        };
        let Some(adapter) = self.this.make("_delivery_adapter_for", [&source]).await? else {
            return Ok(());
        };
        let own: Option<Value> = self
            .this
            .known_field("config.unauthorized_dm_decline_message")
            .await?;
        let own = match own.filter(is_true) {
            Some(own) => text(&source, &own).await?,
            None => String::new(),
        };
        let message = match strip(&own) {
            "" => json!(Object::name(
                "gateway.config:DEFAULT_UNAUTHORIZED_DM_DECLINE_MESSAGE"
            )),
            own => own.into(),
        };
        let chat: Value = source.field("chat_id").await?;
        if except(adapter.call::<Value>("send", (chat, message)).await)?.is_err() {
            tracing::warn!("Failed to deliver unauthorized-DM decline on {name}");
        }
        Ok(())
    }

    /// Tells the owner about a stranger. The stranger gets nothing.
    async fn report(&self) -> Done<()> {
        let source = Live::argument(self.call, "source");
        let app = app_of(&source).await?;
        let person: Value = source.field("user_id").await?;
        let name: Value = source.field("user_name").await?;
        let name = if is_true(&name) { name } else { "".into() };
        let home: Value = source
            .function("hermes_constants:display_hermes_home", ())
            .await?;
        let hint = self.name("gateway.run_inbound:unauthorized_owner_hint");
        let args = (&app, &person, name);
        let hint: Value = hint
            .call_named("", args, json!({"hermes_home": home}))
            .await?;
        let line = text(&source, &hint).await?;
        tracing::warn!("Unauthorized user (ignored): {line}");
        let field = "_unauthorized_owner_notifier";
        let mut notifier = self.this.child(field).await?;
        if notifier.is_none() {
            notifier = self.name(NOTIFIER).make("", ()).await?;
            self.this.set(field, &notifier).await?;
        }
        let Some(notifier) = notifier else {
            return Ok(());
        };
        if is_true(&notifier.call("first_time", (&app, &person)).await?)
            && self.this.child("config").await?.is_some()
        {
            notifier
                .call::<Value>("notify", (&self.this, &source, hint))
                .await?;
        }
        Ok(())
    }
}
