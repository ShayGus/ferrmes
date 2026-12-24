//! Which bot got a message, who may let it in, and which profile answers it. It is `gateway/session_identity.py` of
//! Hermes.
//!
//! One gateway can serve several profiles, and each one can have its own bots. The gateway answers these questions one
//! time, when the message comes, and keeps the answer with the source of the message. If it cannot say which profile
//! answers, the message is lost: it must never go to another profile.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    ask::is_a,
    source::{App, Certain, Identity, Source, source_needs},
};
use crate::gateway::{
    python::{NoValue, OnlyPython, json_dumps, parse, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Dict, HermesPath, Object, Record, Tuple, is_true, to_text},
    },
};

const PINNED: &str = "_identity";
const RECEIVER_HOME: &str = "_authorization_profile_home";
const ADAPTER: &str = "_transport_adapter_ref";

const REJECTED: &str = "gateway.profile_routing:ProfileRouteRejected";
const UNRESOLVED: &str = "gateway.session_identity:IdentityUnresolved";
const PROCESS_HOME: &str = "hermes_constants:get_process_hermes_home";
const ACTIVE_HOME: &str = "hermes_constants:get_hermes_home";
const PROFILE_HOME: &str = "hermes_cli.profiles:get_profile_dir";
const INTERNAL_PROVIDER: &str = "hermes_cli.dashboard_auth.ws_tickets:INTERNAL_PROVIDER";
const INTERNAL_USER: &str = "hermes_cli.dashboard_auth.ws_tickets:INTERNAL_USER_ID";

const SHARED: &str = ".runner.config.multiplex_profiles";
const OWN_PROFILE: &str = ".runner._primary_profile_name";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.session_identity:RoutingIdentity.namespace",
        &[],
        |call| {
            let identity = this(call)?;
            Some(namespace(identity.key_profile()).into())
        },
    ),
    Rule::plain(
        "gateway.session_identity:RoutingIdentity.store_path",
        &[],
        |call| {
            let path = this(call)?.runtime_home.path.join("state.db");
            Answer::of(&HermesPath { path })
        },
    ),
    Rule::plain(
        "gateway.session_identity:RoutingIdentity.session_key_profile",
        &[],
        |call| Answer::of(&this(call)?.key_profile()),
    ),
    Rule::flow(
        "gateway.session_identity:RoutingIdentity.adapter",
        &[],
        |call| {
            Box::pin(async move {
                let Some(adapter) = this(&call)?.transport else {
                    return Some(Value::Null.into());
                };
                let adapter = call.python::<Value>(&adapter, "", json!([]), json!({}));
                Some(Answer::result(adapter.await))
            })
        },
    ),
    Rule::plain(
        "gateway.session_identity:identity_of",
        &[".source._identity"],
        |call| {
            let pinned: Value = call.maybe(".source._identity").ok()?.unwrap_or_default();
            if pinned.get("$").and_then(Value::as_str) == Some(Identity::CLASS) {
                Answer::of(&Object::need(".source._identity"))
            } else {
                Some(Value::Null.into())
            }
        },
    ),
    Rule::plain(
        "gateway.session_identity:receiving_bridge_home",
        source_needs!(".source"),
        |call| Answer::of(&Source::of(call, ".source")?.receiver_home()),
    ),
    Rule::flow("gateway.session_identity:clear_identity", &[], |call| {
        Box::pin(async move { Some(Answer::result(clear(&call).await)) })
    }),
    Rule::plain(
        "gateway.session_identity:transport_profile_of",
        source_needs!(".source"),
        |call| Answer::of(&known_bot(&Source::of(call, ".source")?)),
    ),
    Rule::plain(
        "gateway.session_identity:replace_source",
        &[
            ".source._transport_adapter_ref",
            ".source._authorization_profile_home",
            ".source._identity",
        ],
        replace,
    ),
    Rule::flow(
        "gateway.session_identity:canonical_identity",
        source_needs!(".source", SHARED, OWN_PROFILE),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                if source.identity.is_some() {
                    return Answer::of(&Object::need(".source._identity"));
                }
                Some(match resolve(&call, source).await {
                    Err(error) if error.is(UNRESOLVED) => {
                        tracing::debug!("identity unresolved: {}", error.text());
                        Value::Null.into()
                    }
                    identity => Answer::result(identity),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.session_identity:restore_identity",
        source_needs!(".source", SHARED, OWN_PROFILE),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                Some(Answer::result(restore(&call, &source).await))
            })
        },
    ),
    Rule::flow(
        "gateway.session_identity:resolve_identity",
        source_needs!(".source", SHARED, OWN_PROFILE),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                Some(Answer::result(resolve(&call, source).await))
            })
        },
    ),
    Rule::plain(
        "gateway.session_identity:parse_authenticated_subject",
        &[],
        |call| {
            let subject: Value = call.get("subject")?;
            let login = subject.as_str().map_or(Ok(None), login_of).ok()?;
            Answer::of(&login.map(|items| Tuple { items }))
        },
    ),
    Rule::plain(
        "gateway.session_identity:authenticated_subject",
        &[],
        |call| {
            let Dict(identity) = call.get("identity")?;
            Some(subject(&identity)?.into())
        },
    ),
    Rule::plain(
        "gateway.session_identity:is_authenticated_identity",
        &[INTERNAL_PROVIDER, INTERNAL_USER],
        |call| {
            let identity: Value = call.get("identity")?;
            let field = |name| identity.get(name).and_then(Value::as_str);
            let (Some(user), Some(provider)) = (field("user_id"), field("provider")) else {
                return Some(false.into());
            };
            let internal: (String, String) =
                (call.need(INTERNAL_USER)?, call.need(INTERNAL_PROVIDER)?);
            let is_named = !strip(user).is_empty() && !strip(provider).is_empty();
            let is_internal = (user, provider) == (&internal.0, &internal.1);
            Some((is_named && !is_internal).into())
        },
    ),
    Rule::plain(
        "gateway.session_identity:authenticated_principal_digest",
        &[],
        |call| {
            let Dict(identity) = call.get("identity")?;
            let sum = Sha256::digest(subject(&identity)?);
            let sum = base16ct::lower::encode_string(&sum);
            Some(format!("principal:dashboard:{}", &sum[..32]).into())
        },
    ),
];

impl Identity {
    /// The profile in the keys of the chats. A gateway for one profile has no profile there.
    fn key_profile(&self) -> Option<&str> {
        self.multiplexed.then_some(&*self.runtime_profile)
    }
}

fn this(call: &Call) -> Option<Identity> {
    call.get::<Record<Identity>>("self")
        .map(|identity| identity.fields)
}

/// The first part of the key of a chat. `~` cannot be in the name of a profile, so `main~` is only the profile with the
/// name `main`, and `main` is the default one.
pub(super) fn namespace(profile: Option<&str>) -> String {
    match profile {
        None | Some("" | "default") => "agent:main".to_owned(),
        Some("main") => "agent:main~".to_owned(),
        Some(profile) => format!("agent:{profile}"),
    }
}

/// Forgets which profile answers. The next message from the same source can go to another profile.
async fn clear(call: &Call) -> Result<Value, HermesError> {
    let source = Live::argument(call, "source");
    for field in [
        PINNED,
        "profile_route_rejected",
        RECEIVER_HOME,
        "_rejected_route_profile",
    ] {
        let gone = source.call::<Value>("__delattr__", json!([field]));
        match gone.await {
            Err(error) if !is_a(&source, &error, &["builtins:AttributeError"]).await? => {
                return Err(error);
            }
            _ => {}
        }
    }
    source.set("profile", Value::Null).await?;
    Ok(Value::Null)
}

/// The profile whose bot got the message, for the database. After a restart, a guess would look like the truth, so
/// only a bot that something named counts. A local chat has no bot, and there the guess is right.
pub(super) fn known_bot(source: &Source) -> Option<String> {
    let identity = source.identity.as_ref()?;
    let is_known = !identity.transport_inferred || source.app() == "local";
    (identity.multiplexed && is_known).then(|| identity.transport_profile.clone())
}

/// A copy of the source with some other fields. It keeps what the gateway noted about the bot.
fn replace(call: &Call) -> Option<Answer> {
    let mut source: Record<Map<String, Value>> = call.get("source")?;
    let changes: Map<String, Value> = call.get("changes")?;
    for (name, value) in changes {
        if name == ADAPTER || !source.fields.contains_key(&name) {
            return None;
        }
        source.fields.insert(name, value);
    }
    // `guild_id` is the old name of `scope_id`.
    let scope = source.fields.get("scope_id").cloned().unwrap_or_default();
    if scope.is_null() {
        let guild = source.fields.get("guild_id").cloned();
        source
            .fields
            .insert("scope_id".to_owned(), guild.unwrap_or_default());
    } else {
        source.fields.insert("guild_id".to_owned(), scope);
    }
    for (name, need) in [
        (ADAPTER, ".source._transport_adapter_ref"),
        (RECEIVER_HOME, ".source._authorization_profile_home"),
        (PINNED, ".source._identity"),
    ] {
        let note: Option<Value> = call.maybe(need).ok()?;
        if note.is_some_and(|note| !note.is_null()) {
            let note = serde_json::to_value(Object::need(need)).ok()?;
            source.fields.insert(name.to_owned(), note);
        }
    }
    Answer::of(&source)
}

/// A name without space around it. An empty one is no name.
/// It is `gateway.session_identity:_name` of Hermes.
fn name(value: &Value) -> Option<String> {
    let name = strip(value.as_str()?);
    (!name.is_empty()).then(|| name.to_owned())
}

fn is_shared(call: &Call) -> bool {
    let is_shared = call.need::<Value>(SHARED);
    is_shared.is_some_and(|is_shared| is_true(&is_shared))
}

async fn path(call: &Call, function: &str, args: Value) -> Result<HermesPath, HermesError> {
    let function = Object::name(function);
    call.python(&function, "", args, json!({})).await
}

/// The home of a profile that runs somewhere else than its bot. The gateway refuses a profile that it does not serve.
async fn runtime_home(call: &Call) -> Result<HermesPath, HermesError> {
    let runner = Live::argument(call, "runner");
    let args = json!([Object::argument("source")]);
    runner.call("_resolve_profile_home_for_source", args).await
}

/// Notes on the source that no profile may answer it.
async fn reject(call: &Call, error: &HermesError) -> Result<(), HermesError> {
    let source = Live::argument(call, "source");
    source.set("profile_route_rejected", true).await?;
    source.set("_rejected_route_profile", error.arg(1)).await
}

/// Keeps the identity with the source, and returns the same object.
async fn pin(call: &Call, identity: Identity) -> Result<Value, HermesError> {
    let class = Identity::CLASS.to_owned();
    let identity = Record {
        class,
        fields: identity,
    };
    let source = Live::argument(call, "source");
    source.set(PINNED, identity).await?;
    Ok(json!(Object::argument("source._identity")))
}

/// The identity of a source that comes from the database. The database knows the profile of the bot, but the adapter of
/// the bot can be another one now.
async fn restore(call: &Call, source: &Source) -> Result<Value, HermesError> {
    let bot = call.get::<Value>("transport_profile");
    let Some(bot) = bot.as_ref().and_then(name).filter(|_| is_shared(call)) else {
        return Ok(Value::Null);
    };
    if source.identity.is_some() {
        return Ok(json!(Object::need(".source._identity")));
    }
    let own = call.need(OWN_PROFILE).as_ref().and_then(name);
    let own = own.unwrap_or_else(|| "default".to_owned());
    let profile = source.profile.clone().map(Value::String);
    let profile = profile
        .as_ref()
        .and_then(name)
        .unwrap_or_else(|| own.clone());
    let home = if bot == own {
        path(call, PROCESS_HOME, json!([])).await?
    } else {
        path(call, PROFILE_HOME, json!([bot])).await?
    };
    let runtime_home = if profile == bot {
        home.clone()
    } else {
        match runtime_home(call).await {
            Err(error) if error.is(REJECTED) => {
                reject(call, &error).await?;
                return Ok(Value::Null);
            }
            home => home?,
        }
    };
    Live::argument(call, "source")
        .set(RECEIVER_HOME, &home)
        .await?;
    let identity = Identity {
        transport_profile: bot,
        runtime_profile: profile,
        authorization_home: home,
        runtime_home,
        multiplexed: true,
        transport: None,
        transport_inferred: false,
    };
    pin(call, identity).await
}

/// The adapter that got the message, and the profile that owns it.
struct Receiver {
    adapter: Option<Value>,
    profile: Option<String>,
}

async fn receiver(call: &Call, app: Option<&App>) -> Result<Receiver, HermesError> {
    let (source, runner) = (
        Live::argument(call, "source"),
        Live::argument(call, "runner"),
    );
    if call
        .get::<Value>("adapter")
        .is_none_or(|adapter| adapter.is_null())
    {
        let args = json!([Object::argument("source")]);
        let owner = runner.call("_transport_owner", args);
        let owner: Option<Tuple<(Value, Value)>> = owner.await?;
        return Ok(match owner {
            Some(Tuple {
                items: (adapter, profile),
            }) => Receiver {
                adapter: Some(adapter),
                profile: name(&profile),
            },
            None => Receiver {
                adapter: None,
                profile: None,
            },
        });
    }
    let adapter = Object::argument("adapter");
    if source.child(ADAPTER).await?.is_none() {
        source
            .set(ADAPTER, weak(call, &json!(adapter)).await?)
            .await?;
    }
    let owner = runner.call("_owning_profile", json!([adapter, app]));
    let Tuple {
        items: (_, profile),
    }: Tuple<(Value, Value)> = owner.await?;
    Ok(Receiver {
        adapter: Some(json!(adapter)),
        profile: name(&profile),
    })
}

/// A reference that does not keep the adapter alive.
async fn weak(call: &Call, adapter: &Value) -> Result<Object, HermesError> {
    let class = Object::name("weakref:ref");
    call.python(&class, "", json!([adapter]), json!({})).await
}

async fn own_profile(call: &Call) -> Result<String, HermesError> {
    if let Some(own) = call.need(OWN_PROFILE).as_ref().and_then(name) {
        return Ok(own);
    }
    let runner = Live::argument(call, "runner");
    let active = match runner.child("_active_profile_name").await? {
        // Hermes asks only a function.
        Some(active) => match active.call::<Value>("", json!([])).await {
            Err(error) if error.is("builtins:TypeError") => None,
            active => name(&active?),
        },
        None => None,
    };
    Ok(active.unwrap_or_else(|| "default".to_owned()))
}

/// Finds the identity of a new message, and keeps it with the source.
async fn resolve(call: &Call, source: Source) -> Result<Value, HermesError> {
    let place = Live::argument(call, "source");
    let own = own_profile(call).await?;
    let receiver = receiver(call, source.platform.as_ref()).await?;
    let hint = call
        .get::<Value>("transport_profile")
        .as_ref()
        .and_then(name);
    let is_guess = receiver.adapter.is_none() && hint.is_none() && receiver.profile.is_none();
    let bot = hint.or(receiver.profile).unwrap_or_else(|| own.clone());
    let transport = match &receiver.adapter {
        Some(adapter) => Some(weak(call, adapter).await?),
        None => None,
    };
    if !is_shared(call) {
        let home = path(call, ACTIVE_HOME, json!([])).await?;
        let identity = Identity {
            transport_profile: own.clone(),
            runtime_profile: own,
            authorization_home: home.clone(),
            runtime_home: home,
            multiplexed: false,
            transport,
            transport_inferred: false,
        };
        return pin(call, identity).await;
    }
    let home = if bot != own {
        path(call, PROFILE_HOME, json!([bot])).await?
    } else if let Some(home) = call.get::<Option<HermesPath>>("primary_home").flatten() {
        home
    } else {
        path(call, PROCESS_HOME, json!([])).await?
    };
    place.set(RECEIVER_HOME, &home).await?;

    let chat = source.chat_id.as_deref().unwrap_or("None");
    let place_text = format!(
        "{}/{chat}",
        source.platform.as_ref().map_or("None", |App(app)| app)
    );
    let unresolved = |why: &str| HermesError::new(UNRESOLVED, format!("{place_text}: {why}"));
    if source.profile_route_rejected == Certain(true) {
        return Err(unresolved("profile route rejected"));
    }
    let known = source.profile.map(Value::String);
    let profile = if let Some(profile) = known.as_ref().and_then(name) {
        Some(profile)
    } else {
        let runner = Live::argument(call, "runner");
        let of_bot = (bot != own).then(|| bot.clone());
        let named = of_bot
            .as_ref()
            .map_or(json!({}), |bot| json!({"adapter_profile": bot}));
        let args = json!([Object::argument("source")]);
        let routed = runner.call_named::<Option<String>>("_profile_name_for_source", args, named);
        let routed = match routed.await {
            Err(error) if error.is(REJECTED) => {
                reject(call, &error).await?;
                return Err(unresolved(&reason(&error)).because(&error));
            }
            routed => routed?.filter(|profile| !profile.is_empty()).or(of_bot),
        };
        place.set("profile", &routed).await?;
        routed.map(Value::String).as_ref().and_then(name)
    };
    let profile = profile.unwrap_or(own);
    let runtime_home = if profile == bot {
        home.clone()
    } else {
        match runtime_home(call).await {
            Err(error) if error.is(REJECTED) => {
                reject(call, &error).await?;
                return Err(unresolved(&reason(&error)).because(&error));
            }
            home => home?,
        }
    };
    let identity = Identity {
        transport_profile: bot,
        runtime_profile: profile,
        authorization_home: home,
        runtime_home,
        multiplexed: true,
        transport,
        transport_inferred: is_guess,
    };
    pin(call, identity).await
}

/// The text of a refused route. Its second value is only the name of the profile.
fn reason(error: &HermesError) -> String {
    error.arg(0).and_then(to_text).unwrap_or_default()
}

const LOGIN: &str = "auth:v1:";

/// The provider, the issuer and the user in the text of a login. `None` is another text.
pub(in crate::gateway) fn login_of(
    subject: &str,
) -> Result<Option<(String, String, String)>, OnlyPython> {
    let Some(login) = subject.strip_prefix(LOGIN) else {
        return Ok(None);
    };
    match parse(login) {
        Ok(login) => Ok(serde_json::from_value(login).ok()),
        Err(NoValue::Broken) => Ok(None),
        Err(NoValue::OnlyPython) => Err(OnlyPython),
    }
}

/// The name of a login. A program of this computer keeps its own name, and only the private way in can prove that. A
/// login of a web page gets the names of the provider and of the issuer too, so it can never look like a local one.
pub(super) fn subject(identity: &Map<String, Value>) -> Option<String> {
    let field = |name| identity.get(name).filter(|value| is_true(value));
    let user = field("user_id").map_or(Some("unbound".to_owned()), to_text)?;
    if identity.get("provider").is_some_and(|name| name == "local")
        && field("profile_id").is_some()
        && field("instance_id").is_some()
        && identity.contains_key("capabilities")
    {
        return Some(user);
    }
    let part = |name| json_dumps(field(name).unwrap_or(&Value::String(String::new()))).ok();
    let (provider, issuer) = (part("provider")?, part("issuer")?);
    Some(format!(
        "{LOGIN}[{provider},{issuer},{}]",
        json_dumps(&user).ok()?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_can_never_look_like_a_program_of_this_computer() {
        let identity = |value: Value| subject(value.as_object().unwrap()).unwrap();
        let local = json!({"user_id": "uid:0", "provider": "local", "profile_id": "p", "instance_id": "i", "capabilities": []});
        assert_eq!(identity(local.clone()), "uid:0");
        let mut login = local;
        login.as_object_mut().unwrap().shift_remove("capabilities");
        assert_eq!(identity(login), r#"auth:v1:["local","","uid:0"]"#);
        let login = json!({"user_id": "é", "provider": "nous", "issuer": null});
        let text = identity(login);
        assert_eq!(text, r#"auth:v1:["nous","","\u00e9"]"#);
        let parts = ["nous", "", "é"].map(str::to_owned);
        assert_eq!(login_of(&text), Ok(Some(parts.into())));
        assert_eq!(login_of("auth:v1:[1,2,3]"), Ok(None));
        assert_eq!(login_of(r#"auth:v1:["\ud800"]"#), Err(OnlyPython));
    }
}
