//! Which profile a message belongs to, and the name of its session. One gateway can serve more than one profile.

use serde_json::{Map, Value, json};

use super::{Result, caught, class_name, is_true, objects::said, shown, tag};
use crate::gateway::{
    delivery::python_text::is_blank,
    python::strip,
    rules::{Answer, Call, Rule, live::Live},
};

const OWNER: &str = "_owner_profile";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._apply_topic_recovery",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            find_topic(&this, &this.given("event")).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._is_sender_authorized",
        &[],
        |call,
         user_id: Value,
         chat_type: Value,
         chat_id: Value,
         is_bot: Value,
         thread_id: Value| async {
            let this = Live::argument(call, "self");
            let Some(check) = this.child("_authorization_check").await? else {
                return Ok(None);
            };
            if !is_true(&user_id) {
                return Ok(None);
            }
            let mut more = Map::new();
            if is_true(&is_bot) {
                more.insert("is_bot".to_owned(), true.into());
            }
            if !thread_id.is_null() {
                more.insert("thread_id".to_owned(), thread_id);
            }
            let sender = (&user_id, chat_type, chat_id);
            let result = check
                .call_named::<Value>("", sender, Value::Object(more))
                .await;
            let problem = match caught(result)? {
                Ok(Value::Bool(is_allowed)) => return Ok(Some(is_allowed)),
                Ok(other) => format!("returned {}", class_name(&this, &other).await?),
                Err(_) => "raised".to_owned(),
            };
            let (tag, user) = (tag(&this).await?, shown(&user_id));
            tracing::warn!(
                "{tag} Authorization check {problem} for user {user}; treating as unknown"
            );
            Ok(None)
        }
    ),
    Rule::plain(
        "gateway.platforms.base:BasePlatformAdapter.set_owner_profile",
        &[],
        |call| {
            let name: Option<String> = call.get("profile_name")?;
            let name = name.as_deref().map(strip);
            let name = name.filter(|name| !name.is_empty() && *name != "default");
            Some(Answer::of(&Value::Null)?.changes("self._owner_profile", name))
        },
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._owner_transport_profile",
        &[OWNER],
        |call| {
            let owner: Option<Value> = call.maybe(OWNER).ok()?;
            named(&owner.unwrap_or_default()).map(str::to_owned)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._canonicalize",
        &[],
        |call| async {
            match Live::optional(call, "source") {
                Some(source) => identity(&Live::argument(call, "self"), &source).await,
                None => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._drop_unresolved",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let source = this.given("event").child("source").await?;
            if this.make("_canonicalize", [&source]).await?.is_some() {
                return Ok(false);
            }
            let Some(source) = source else {
                return Ok(false);
            };
            let is_rejected: Option<Value> = source.known_field("profile_route_rejected").await?;
            if is_rejected != Some(true.into()) {
                return Ok(false);
            }
            let refuse = "gateway.parked_route_refusal:drop_rejected_route";
            this.function::<Value>(refuse, (&this, source)).await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._session_key_profile",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            profile(&this, Live::optional(call, "source").as_ref()).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._event_session_key",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let source = this.given("event").child("source").await?;
            this.call::<Value>("_source_session_key", [source]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._source_session_key",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            session_key(&this, &this.given("source")).await
        }
    ),
    inner!(
        "gateway.platforms.base:BasePlatformAdapter._source_session_key.<locals>.<lambda>",
        &[],
        |call| async {
            let store = Live::argument(call, "store");
            let database = "gateway.platforms.base:session_db_for_source";
            store
                .made_by(database, (&store, store.given("source")))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._text_batch_key",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let event = this.given("event");
            let key: String = this.call("_event_session_key", [&event]).await?;
            let topic = "gateway.platforms.base:dm_thread_batch_suffix";
            let source = event.child("source").await?;
            let topic: String = this
                .function(topic, (source, this.child("config.extra").await?))
                .await?;
            let sender = "gateway.platforms.base:shared_sender_suffix";
            let sender: String = this.function(sender, [event]).await?;
            Ok(key + &topic + &sender)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.build_source",
        &[],
        |call| async { source(&Live::argument(call, "self"), &call_fields(call)).await }
    ),
];

/// A profile has a name with letters. An object of a test is no name.
fn named(value: &Value) -> Option<&str> {
    value.as_str().filter(|name| !is_blank(name))
}

/// Telegram does not always say the topic of a private chat. The gateway can know it.
async fn find_topic(this: &Live<'_>, event: &Live<'_>) -> Result<()> {
    let find = this.child("_topic_recovery_fn").await?;
    let (Some(find), Some(source)) = (find, event.child("source").await?) else {
        return Ok(());
    };
    let work = async {
        let found: Value = find.call("", [&source]).await?;
        if found.is_null() {
            return Ok(None);
        }
        let now: Value = source.field("thread_id").await?;
        let (found, now) = (shown(&found), is_true(&now).then(|| shown(&now)));
        Ok((found != now.unwrap_or_default()).then_some(found))
    };
    let topic = match caught(work.await)? {
        Ok(Some(topic)) => topic,
        Ok(None) => return Ok(()),
        Err(_) => {
            tracing::debug!("topic recovery hook failed");
            return Ok(());
        }
    };
    let work = async {
        // This one keeps the profile that Hermes already found for the message.
        let copy = this.other("gateway.session_identity:replace_source");
        let copy = copy
            .make_named("", [source], json!({"thread_id": topic}))
            .await?;
        event.set("source", copy).await
    };
    if caught(work.await)?.is_err() {
        tracing::debug!("topic recovery rewrite failed");
    }
    Ok(())
}

/// The profile of a message, with the bot that got it. All names of sessions come from it.
async fn identity<'a>(this: &Live<'a>, source: &Live<'a>) -> Result<Option<Live<'a>>> {
    let known = "gateway.session_identity:identity_of";
    if let Some(known) = this.made_by(known, [source]).await? {
        return Ok(Some(known));
    }
    let Some(gateway) = this.child("gateway_runner").await? else {
        return Ok(None);
    };
    if gateway.method("_transport_owner").await?.is_none() {
        return Ok(None);
    }
    let work = async {
        let owner: Value = this.call("_owner_transport_profile", ()).await?;
        let from = json!({"runner": gateway, "adapter": this, "transport_profile": owner});
        let find = this.other("gateway.session_identity:canonical_identity");
        find.make_named("", [source], from).await
    };
    let found = caught(work.await)?;
    if found.is_err() {
        let tag = tag(this).await?;
        tracing::debug!("{tag} identity resolution failed; using legacy key readers");
    }
    Ok(found.unwrap_or_default())
}

/// The profile in the name of a session. Without it, all bots of a gateway would share the same chats.
async fn profile(this: &Live<'_>, source: Option<&Live<'_>>) -> Result<Option<String>> {
    let known = "gateway.session_identity:identity_of";
    if let Some(known) = this.made_by(known, [source]).await? {
        return known.field("session_key_profile").await;
    }
    let stamped: Option<Value> = match source {
        Some(source) => source.known_field("profile").await?,
        None => None,
    };
    let stamped = stamped.unwrap_or_default();
    if let Some(name) = named(&stamped) {
        return Ok(Some(name.to_owned()));
    }
    let owner: Value = this.known_field(OWNER).await?.unwrap_or_default();
    if let Some(name) = named(&owner) {
        return Ok(Some(name.to_owned()));
    }
    let Some(store) = this.child("_session_store").await? else {
        return Ok(None);
    };
    if !store.is_true().await? {
        return Ok(None);
    }
    let Some(find) = store.method("_resolve_profile_for_key").await? else {
        return Ok(None);
    };
    let found: Value = caught(find.call("", [source]).await)?.unwrap_or_default();
    Ok(named(&found).map(str::to_owned))
}

async fn session_key(this: &Live<'_>, source: &Live<'_>) -> Result<Value> {
    // The profile comes first, because the name of the session has it.
    this.call::<Value>("_canonicalize", [source]).await?;
    let settings = this.part("config.extra").await?;
    let store = this.child("_session_store").await?;
    let database = store.as_ref().unwrap_or(source);
    let database = database
        .callback(
            "gateway.platforms.base:BasePlatformAdapter._source_session_key.<locals>.<lambda>",
            json!({"store": store, "source": source}),
            &[],
        )
        .await?;
    let topic = "gateway.platforms.base:dm_thread_key_source";
    let topic = this.made_by(topic, (source, &settings, database)).await?;
    let is_per_user = |name, default: bool| settings.call::<Value>("get", (name, default));
    let about = json!({
        "group_sessions_per_user": is_per_user("group_sessions_per_user", true).await?,
        "thread_sessions_per_user": is_per_user("thread_sessions_per_user", false).await?,
        "profile": this.call::<Value>("_session_key_profile", [source]).await?,
    });
    let name = this.other("gateway.platforms.base:build_session_key");
    name.call_named("", [topic], about).await
}

/// The arguments of `build_source`.
fn call_fields(call: &Call) -> Map<String, Value> {
    const NAMES: [&str; 17] = [
        "chat_id",
        "chat_name",
        "chat_type",
        "user_id",
        "user_name",
        "thread_id",
        "chat_topic",
        "user_id_alt",
        "chat_id_alt",
        "is_bot",
        "scope_id",
        "guild_id",
        "parent_chat_id",
        "message_id",
        "role_authorized",
        "auto_thread_created",
        "auto_thread_initial_name",
    ];
    let names = NAMES.into_iter();
    names
        .filter_map(|name| Some((name.to_owned(), call.get(name)?)))
        .collect()
}

/// The place of a message: the app, the chat, the person, and the profile that answers.
async fn source<'a>(this: &Live<'a>, given: &Map<String, Value>) -> Result<Live<'a>> {
    let field = |name: &str| given.get(name).cloned().unwrap_or_default();
    let or_nothing = |name: &str| {
        let value = field(name);
        is_true(&value).then(|| shown(&value))
    };
    let user = field("user_id");
    let mut is_bot = field("is_bot");
    if !is_true(&is_bot) {
        let known = "gateway.bot_loop_guard:configured_bot_user";
        let settings = this.child("config").await?;
        is_bot = this.function(known, (settings, &user)).await?;
    }
    let topic = said(given, "chat_topic");
    let topic = strip(&topic);
    let chat = field("chat_id");
    let mut fields = Map::from_iter([
        ("platform".to_owned(), json!(this.child("platform").await?)),
        ("chat_id".to_owned(), shown(&chat).into()),
        (
            "user_id".to_owned(),
            json!((!user.is_null() && user != "").then(|| shown(&user))),
        ),
        (
            "chat_topic".to_owned(),
            json!((!topic.is_empty()).then_some(topic)),
        ),
        ("is_bot".to_owned(), is_bot),
    ]);
    for name in [
        "chat_name",
        "chat_type",
        "user_name",
        "user_id_alt",
        "chat_id_alt",
    ] {
        fields.insert(name.to_owned(), field(name));
    }
    for name in [
        "thread_id",
        "scope_id",
        "guild_id",
        "parent_chat_id",
        "message_id",
    ] {
        fields.insert(name.to_owned(), json!(or_nothing(name)));
    }
    let class = this.other("gateway.platforms.base:SessionSource");
    let owner: Value = this.known_field(OWNER).await?.unwrap_or_default();
    let (mut profile, mut is_rejected, mut rejected) = (owner.clone(), false, Value::Null);
    if let Some(gateway) = this.child("gateway_runner").await? {
        let work = async {
            let place = class
                .make_named("", (), Value::Object(fields.clone()))
                .await?;
            let about = json!({"adapter_profile": owner});
            gateway
                .call_named::<Value>("_profile_name_for_source", [place], about)
                .await
        };
        match caught(work.await)? {
            Ok(found) if is_true(&found) => profile = found,
            Ok(_) => {}
            Err(error) if error.is("gateway.profile_routing:ProfileRouteRejected") => {
                // The profile is the second argument of this error.
                (is_rejected, rejected) = (true, error.arg(1).cloned().unwrap_or_default());
            }
            Err(_) => {
                let platform = this.other("builtins:str");
                let platform: String = platform.call("", [this.part("platform").await?]).await?;
                let chat = shown(&chat);
                tracing::warn!(
                    "Profile resolution failed for {platform}/{chat}, defaulting to active profile"
                );
            }
        }
    }
    fields.insert("profile".to_owned(), profile);
    for name in [
        "role_authorized",
        "auto_thread_created",
        "auto_thread_initial_name",
    ] {
        fields.insert(name.to_owned(), field(name));
    }
    let source = class.part_of_named("", (), Value::Object(fields)).await?;
    // Only for this program: the adapter that got the message, and a profile that this gateway does not serve.
    let adapter = this.made_by("weakref:ref", [this]).await?;
    source.set("_transport_adapter_ref", adapter).await?;
    source.set("profile_route_rejected", is_rejected).await?;
    source.set("_rejected_route_profile", rejected).await?;
    Ok(source)
}
