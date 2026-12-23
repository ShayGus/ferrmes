//! Which bot got a message, and which bot answers it. It is a part of `gateway/authz_mixin.py` of Hermes.
//!
//! An adapter is the part of Hermes that talks to one chat app, with one bot. Each profile can have its own bots, and a
//! profile without a bot can answer the chats that the default bot sends to it. An answer must not leave through
//! another bot, so no adapter is better than the wrong one.

use serde_json::{Value, json};

use super::{
    routes::{Place, Route},
    source::{App, Identity, Source, source_needs},
    whatsapp,
};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Record, Truth, Tuple, is_true, to_text},
    },
};

type Found<'a> = Result<Option<Live<'a>>, HermesError>;

/// The profile without a name.
const DEFAULT: &str = "default";

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._primary_adapters",
        &[],
        |call| Box::pin(async move { Some(or_empty(Gateway::of(&call).own_adapters().await)) }),
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._profile_adapters_map",
        &[],
        |call| Box::pin(async move { Some(or_empty(Gateway::of(&call).other_adapters().await)) }),
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._authorization_adapter",
        &[],
        |call| {
            Box::pin(async move {
                let profile: Option<String> = call.get("profile")?;
                let app: Value = call.get("platform")?;
                let gateway = Gateway::of(&call);
                Some(object(gateway.adapter(&app, profile.as_deref()).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapters_for_profile",
        &[],
        |call| {
            Box::pin(async move {
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                Some(or_empty(gateway.adapters_of(profile.as_deref()).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._shared_bot_target_allowed",
        ROUTE_NEEDS,
        |call| {
            Box::pin(async move {
                let profile: Option<String> = call.get("profile")?;
                let target = Target::of(&call)?;
                let gateway = Gateway::of(&call);
                let answer = gateway.may_send(&target, profile.as_deref()).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._is_routed_turn_origin",
        ROUTE_NEEDS,
        |call| {
            Box::pin(async move {
                let profile: String = call.get("profile")?;
                let target = Target::of(&call)?;
                let answer = Gateway::of(&call).is_own_chat(&target, &profile).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::plain(
        "gateway.authz_mixin:_space_has_thread_of_another_profile",
        &[],
        |call| {
            let routes: Vec<Record<Route>> = call.get("routes")?;
            let (space, profile): (String, String) = (call.get("space")?, call.get("profile")?);
            let routes: Vec<_> = routes.into_iter().map(|route| route.fields).collect();
            Some(has_thread_of_another(&routes, &space, &profile).into())
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._routed_primary_adapter",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                Some(object(Gateway::of(&call).lent_adapter(&source).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._default_bot_routes_to",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let profile: String = call.get("profile")?;
                let source = Source::of(&call, ".source")?;
                let place = place(&call, &source);
                let answer = Gateway::of(&call).goes_to(&place, &profile).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._restored_transport_trusted",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let Record { fields, .. } = call.get("identity")?;
                let source = Source::of(&call, ".source")?;
                let answer = Gateway::of(&call).is_real_bot(&source, &fields).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._names_receiving_bot",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let identity: Option<Record<Identity>> = call.get("identity")?;
                let identity = identity.map(|identity| identity.fields);
                let source = Source::of(&call, ".source")?;
                let known = Gateway::of(&call)
                    .receiver(&source, identity.as_ref())
                    .await;
                Some(Answer::result(known.map(|known| known.is_some())))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._is_shared_bot_satellite",
        &[],
        |call| {
            Box::pin(async move {
                let profile: String = call.get("profile_name")?;
                let app: Option<App> = call.get("platform")?;
                let answer = Gateway::of(&call).is_guest(&profile, app.as_ref()).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._intake_adapter_for",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                Some(object(Gateway::of(&call).intake(&source).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._delivery_adapter_for",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                Some(object(Gateway::of(&call).delivery(&source).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._fronting_relay",
        &[],
        |call| {
            Box::pin(async move {
                let app: Option<App> = call.get("platform")?;
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                Some(object(
                    gateway.relay(app.as_ref(), profile.as_deref()).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._owning_profile",
        &[],
        |call| {
            Box::pin(async move {
                let (adapter, app) = (Object::argument("adapter"), call.get("platform")?);
                let owner = Gateway::of(&call).owner(&json!(adapter), &app).await;
                Some(Answer::result(owner.map(|owner| match owner {
                    Some(Owner { profile }) => json!(Tuple {
                        items: (true, profile)
                    }),
                    None => json!(Tuple {
                        items: (false, Value::Null)
                    }),
                })))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._transport_owner",
        &[".source.platform"],
        |call| {
            Box::pin(async move {
                let app: Option<Value> = call.maybe(".source.platform").ok()?;
                let app = app.unwrap_or_default();
                Some(Answer::result(Gateway::of(&call).live_owner(&app).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._authorize_source_prepared",
        &[],
        |call| {
            Box::pin(async move {
                let check = Live::name(&call, "gateway.profile_scope_prefetch:authorize_prepared");
                let args = ["self", "source", "check"].map(Object::argument);
                Some(object(check.make("", json!(args), json!({})).await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._unready_authorization_homes",
        &[],
        |call| {
            Box::pin(async move {
                let homes = Gateway::of(&call).homes_to_load().await;
                Some(Answer::result(homes.map(|homes| json!(homes))))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._authorization_home_for_source",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let home = Gateway::of(&call).home_of_rights(&source).await;
                Some(Answer::result(home))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_profile_for_source",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let profile = Gateway::of(&call).profile_of_bot(&source).await;
                Some(Answer::result(profile))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._restored_source",
        source_needs!(
            ".entry.origin",
            ".entry.transport_profile",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME,
        ),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".entry.origin")?;
                Some(object(Gateway::of(&call).restored(source).await))
            })
        },
    ),
];

/// What [`Place`] needs for the names of a person in `WhatsApp`.
const ROUTE_NEEDS: &[&str] = &[whatsapp::FOLDERS, whatsapp::HOME, whatsapp::LAUNCH_HOME];

/// The object as it is in Python.
pub(super) fn object(found: Found<'_>) -> Answer {
    Answer::result(found.map(|found| json!(found)))
}

/// `found or {}`.
pub(super) fn or_empty(found: Found<'_>) -> Answer {
    Answer::result(found.map(|found| found.map_or_else(|| json!({}), |found| json!(found))))
}

/// The value of a key, as an object.
pub(super) async fn get<'a>(dictionary: Option<&Live<'a>>, key: &Value) -> Found<'a> {
    match dictionary {
        Some(dictionary) => dictionary.make("get", json!([key]), json!({})).await,
        None => Ok(None),
    }
}

async fn contains(
    collection: &Live<'_>,
    thing: impl serde::Serialize,
) -> Result<bool, HermesError> {
    let args = json!([thing]);
    collection.call("__contains__", args, json!({})).await
}

/// Whether Python takes a field for true. A field that is not there is false.
pub(super) async fn flag(object: &Live<'_>, path: &str) -> Result<bool, HermesError> {
    let Truth(flag) = object.known_field(path).await?.unwrap_or_default();
    Ok(flag)
}

/// The method of an object, if it has one with this name.
pub(super) async fn method<'a>(object: Option<&Live<'a>>, name: &str) -> Found<'a> {
    let Some(object) = object else {
        return Ok(None);
    };
    let Some(method) = object.child(name).await? else {
        return Ok(None);
    };
    let can_call = object.other("builtins:callable");
    let can_call: bool = can_call.call("", json!([method]), json!({})).await?;
    Ok(can_call.then_some(method))
}

/// `str(value)`.
pub(super) async fn text(near: &Live<'_>, value: &Value) -> Result<String, HermesError> {
    if let Some(text) = to_text(value) {
        return Ok(text);
    }
    let write = near.other("builtins:str");
    write.call("", json!([value]), json!({})).await
}

/// The bot with the message, for the routes to the profiles.
fn place<'a>(call: &'a Call, source: &Source) -> Place<'a> {
    Place {
        app: source.app().to_owned(),
        guild: source.scope_id.clone(),
        chat: source.chat_id.clone(),
        thread: source.thread_id.clone(),
        parent: source.parent_chat_id.clone(),
        bot: None,
        person: source.user_id.clone(),
        call: Some(call),
    }
}

/// A thread of a Google Chat space that a route gives to another profile. An answer without a thread goes to the last
/// thread of the space, and nobody knows which one that is.
fn has_thread_of_another(routes: &[Route], space: &str, profile: &str) -> bool {
    routes.iter().any(|route| {
        let thread = route.thread_id.as_deref().unwrap_or_default();
        route.platform == "google_chat"
            && !thread.is_empty()
            && route.profile != profile
            && (route.chat_id.as_deref() == Some(space)
                || thread.starts_with(&format!("{space}/threads/")))
    })
}

/// A chat that a profile itself wants to write to.
struct Target {
    app: App,
    chat: String,
    thread: Option<String>,
}

impl Target {
    fn of(call: &Call) -> Option<Self> {
        let id = |name| {
            let id: Value = call.get(name)?;
            Some(if is_true(&id) {
                to_text(&id)?
            } else {
                String::new()
            })
        };
        Some(Self {
            app: call.get("platform")?,
            chat: id("chat_id")?,
            thread: id("thread_id").map(|thread| Some(thread).filter(|id| !id.is_empty()))?,
        })
    }
}

/// The profile with the bot. `None` is the profile of the gateway itself.
struct Owner {
    profile: Option<String>,
}

/// The running gateway of Hermes, with its adapters and its settings. In a test it can have only a part of them.
pub(super) struct Gateway<'a> {
    pub(super) call: &'a Call,
    pub(super) this: Live<'a>,
}

impl<'a> Gateway<'a> {
    pub(super) fn of(call: &'a Call) -> Self {
        let this = Live::argument(call, "self");
        Self { call, this }
    }

    pub(super) fn name(&self, name: &str) -> Live<'a> {
        Live::name(self.call, name)
    }

    /// The adapters of the profile that started the gateway, by the name of the app.
    async fn own_adapters(&self) -> Found<'a> {
        self.this.child("adapters").await
    }

    /// The adapters of the other profiles, by the name of the profile.
    async fn other_adapters(&self) -> Found<'a> {
        self.this.child("_profile_adapters").await
    }

    async fn own_adapter(&self, app: &Value) -> Found<'a> {
        get(self.own_adapters().await?.as_ref(), app).await
    }

    /// The adapters of a profile. A test of Hermes can replace this function.
    async fn known_adapters(&self, profile: Option<&str>) -> Found<'a> {
        let args = json!([profile]);
        self.this
            .make("_adapters_for_profile", args, json!({}))
            .await
    }

    /// The adapter that knows who may write to this bot.
    async fn adapter(&self, app: &Value, profile: Option<&str>) -> Found<'a> {
        if !is_true(app) {
            return Ok(None);
        }
        get(self.known_adapters(profile).await?.as_ref(), app).await
    }

    /// The adapters that a profile can use. A profile with a name never gets the bots of the default profile, for
    /// example when its own bot has no connection. Only a guest gets them, see [`Self::is_guest`].
    async fn adapters_of(&self, profile: Option<&str>) -> Found<'a> {
        let profile = strip(profile.unwrap_or_default());
        if profile.is_empty() || profile == DEFAULT {
            return self.own_adapters().await;
        }
        // During an answer, Hermes thinks that the active profile is the one that answers. So look here first.
        if let Some(others) = self.other_adapters().await?
            && contains(&others, profile).await?
        {
            let adapters = others
                .make("__getitem__", json!([profile]), json!({}))
                .await?;
            let has_bot = self.name("cron.scheduler_preflight:has_credential_platform");
            let Truth(has_bot) = has_bot.call("", json!([adapters]), json!({})).await?;
            if has_bot || !self.is_guest(profile, None).await? {
                return Ok(adapters);
            }
            let own = self.own_adapters().await?;
            let own = own.map_or_else(|| json!({}), |own| json!(own));
            let all = self
                .name("builtins:dict")
                .make("", json!([own]), json!({}))
                .await?;
            if let Some(all) = &all {
                all.call::<Value>("update", json!([adapters]), json!({}))
                    .await?;
            }
            return Ok(all);
        }
        let mut own: Option<Value> = self.this.known_field("_primary_profile_name").await?;
        if !own.as_ref().is_some_and(is_true) {
            let active = self.this.call("_active_profile_name", json!([]), json!({}));
            own = active.await.ok();
        }
        if own.as_ref().and_then(Value::as_str) == Some(profile) {
            self.own_adapters().await
        } else {
            Ok(None)
        }
    }

    /// The routes of the settings.
    async fn routes(&self) -> Result<Vec<Route>, HermesError> {
        let routes: Option<Value> = self.this.known_field("config.profile_routes").await?;
        let Some(routes) = routes.filter(is_true) else {
            return Ok(Vec::new());
        };
        let list = self.name("builtins:list");
        let routes: Vec<Record<Route>> = list.call("", json!([routes]), json!({})).await?;
        Ok(routes.into_iter().map(|route| route.fields).collect())
    }

    /// Several profiles share this gateway.
    pub(super) async fn has_profiles(&self) -> Result<bool, HermesError> {
        flag(&self.this, "config.multiplex_profiles").await
    }

    /// A guest is a profile without a bot. It answers the chats that the routes give to it, through the default bot.
    /// With `app`, only a bot for this app counts. A bot without a connection counts too.
    async fn is_guest(&self, profile: &str, app: Option<&App>) -> Result<bool, HermesError> {
        if !self.has_profiles().await? {
            return Ok(false);
        }
        let bots = self.this.child("_profile_bot_platforms").await?;
        if let Some(bots) = get(bots.as_ref(), &profile.into()).await?
            && bots.length().await? > 0
            && match app {
                None => true,
                Some(app) => contains(&bots, app).await?,
            }
        {
            return Ok(false);
        }
        let routes = self.routes().await?;
        if !routes
            .iter()
            .any(|route| route.is_for_default_bot() && route.profile == profile)
        {
            return Ok(false);
        }
        let served = self.name("gateway.run:_multiplex_profile_homes");
        let config = Object::argument("self.config");
        let served: Result<Vec<Tuple<(Value, Value)>>, _> =
            served.call("", json!([config]), json!({})).await;
        Ok(served.is_ok_and(|served| served.iter().any(|home| home.items.0 == profile)))
    }

    /// Whether a profile can write to a chat that it chose itself. A guest can only use the chats that it answers.
    async fn may_send(&self, target: &Target, profile: Option<&str>) -> Result<bool, HermesError> {
        let profile = strip(profile.unwrap_or_default());
        if profile.is_empty() || profile == DEFAULT || !self.is_guest(profile, None).await? {
            return Ok(true);
        }
        let others = self.other_adapters().await?;
        if let Some(adapters) = get(others.as_ref(), &profile.into()).await?
            && contains(&adapters, &target.app).await?
        {
            return Ok(true);
        }
        let mut routes = self.routes().await?;
        routes.retain(Route::is_for_default_bot);
        let App(app) = &target.app;
        if app == "google_chat"
            && target.thread.is_none()
            && has_thread_of_another(&routes, &target.chat, profile)
        {
            return Ok(false);
        }
        if self.is_own_chat(target, profile).await? {
            return Ok(true);
        }
        // The timed jobs have the same rule for a chat, and Python has it.
        let all: Vec<_> = routes.iter().map(Route::record).collect();
        let own = routes.iter().filter(|route| route.profile == profile);
        let own: Vec<_> = own.map(Route::record).collect();
        let adapters = json!({"$map": [[target.app, true]]});
        let shared = self.name("cron.scheduler_preflight:SharedRouteAdapters");
        let shared = shared
            .make("", json!([adapters, own]), json!({"dispatch_routes": all}))
            .await?;
        let chat = json!({"chat_id": target.chat, "thread_id": target.thread});
        let adapter = match &shared {
            Some(shared) => {
                shared
                    .call("get", json!([target.app, chat]), json!({}))
                    .await?
            }
            None => Value::Null,
        };
        Ok(adapter == true)
    }

    /// Whether the target is the chat that the profile answers now. A guest can also write there.
    async fn is_own_chat(&self, target: &Target, profile: &str) -> Result<bool, HermesError> {
        let read = self.name("gateway.session_context:get_session_env");
        let now = async |name: &str| {
            let name = format!("HERMES_SESSION_{name}");
            let value: Option<String> = read.call("", json!([name]), json!({})).await?;
            Ok::<_, HermesError>(value.filter(|value| !value.is_empty()))
        };
        let Some(chat) = now("CHAT_ID").await? else {
            return Ok(false);
        };
        let App(app) = &target.app;
        if now("PLATFORM").await?.unwrap_or_default() != *app || target.chat != chat {
            return Ok(false);
        }
        let thread = now("THREAD_ID").await?;
        let mut to = target.thread.clone();
        // In some apps, the id of a thread says nothing about its chat. There only the same thread is sure.
        let apps = self.name("cron.scheduler_preflight:_CHAT_SCOPED_THREAD_PLATFORMS");
        if !contains(&apps, app).await? && to.is_some() && to != thread {
            return Ok(false);
        }
        // In Discord a thread is a chat with its own id.
        if to.is_none() && thread.as_ref() == Some(&chat) {
            to = thread;
        }
        let guild = now("SCOPE_ID").await?;
        let parent = now("PARENT_CHAT_ID").await?;
        let person = match now("USER_ID").await? {
            None => now("ACTOR_ID").await?,
            person => person,
        };
        let place = Place {
            app: app.clone(),
            guild,
            chat: Some(chat),
            thread: to,
            parent,
            bot: None,
            person,
            call: Some(self.call),
        };
        self.goes_to(&place, profile).await
    }

    /// Whether the default bot sends this chat to the profile.
    async fn goes_to(&self, place: &Place<'_>, profile: &str) -> Result<bool, HermesError> {
        let routes: Vec<Record<Route>> = self.this.field("config.profile_routes").await?;
        let route = routes.iter().find(|route| place.fits(&route.fields));
        Ok(route.is_some_and(|route| route.fields.profile == profile))
    }

    /// The adapter of the default bot, for a chat that it sends to a guest.
    async fn lent_adapter(&self, source: &Source) -> Found<'a> {
        let profile = strip(source.profile.as_deref().unwrap_or_default());
        let Some(app) = source.platform.as_ref().filter(|_| !profile.is_empty()) else {
            return Ok(None);
        };
        if !self.is_guest(profile, Some(app)).await? {
            return Ok(None);
        }
        let others = self.other_adapters().await?;
        if let Some(adapters) = get(others.as_ref(), &profile.into()).await?
            && contains(&adapters, app).await?
        {
            return Ok(None);
        }
        if !self.goes_to(&place(self.call, source), profile).await? {
            return Ok(None);
        }
        self.transport(app, self.own_adapters().await?).await
    }

    /// The bot for this app, or the relay in its place.
    async fn transport(&self, app: &App, adapters: Option<Live<'a>>) -> Found<'a> {
        let find = self.name("gateway.delivery:resolve_delivery_transport");
        let adapters = adapters.map_or_else(|| json!({}), |adapters| json!(adapters));
        let args = json!([app, Object::argument("self.config"), adapters]);
        match find.make("", args, json!({})).await? {
            Some(transport) => transport.child("adapter").await,
            None => Ok(None),
        }
    }

    /// Whether the saved name of the bot is a fact. Older releases also saved a guess, which was always the bot of the
    /// gateway itself. It is a fact when a route really sends the chat of this bot to the profile.
    async fn is_real_bot(&self, source: &Source, bot: &Identity) -> Result<bool, HermesError> {
        if bot.transport.is_some() {
            return Ok(true);
        }
        let own: Option<Value> = self.this.known_field("_primary_profile_name").await?;
        let own = own.filter(is_true).unwrap_or_else(|| DEFAULT.into());
        if own != bot.transport_profile.as_str() || own == bot.runtime_profile.as_str() {
            return Ok(true);
        }
        let place = place(self.call, source);
        self.goes_to(&place, &bot.runtime_profile).await
    }

    /// The profile with the bot that got the message. `None` means that nobody knows it.
    async fn receiver<'b>(
        &self,
        source: &Source,
        bot: Option<&'b Identity>,
    ) -> Result<Option<&'b str>, HermesError> {
        let Some(bot) = bot.filter(|bot| bot.multiplexed && !bot.transport_inferred) else {
            return Ok(None);
        };
        // All profiles share the listener of these two.
        let is_shared = ["api_server", "webhook"].contains(&source.app());
        let is_known = is_shared || self.is_real_bot(source, bot).await?;
        Ok(is_known.then_some(bot.transport_profile.as_str()))
    }

    /// The adapter that got the message. Only its rules about the intake count. With several profiles, a message that
    /// does not name its bot has none, because a guess could be the wrong bot.
    async fn intake(&self, source: &Source) -> Found<'a> {
        let message = json!([Object::argument("source")]);
        if let Some(owner) = self
            .this
            .make("_transport_owner", message, json!({}))
            .await?
        {
            return owner.item(0).await;
        }
        if source.delivered_via_upstream_relay.0 {
            return self.own_adapter(&json!(App("relay".to_owned()))).await;
        }
        let app = json!(source.platform);
        if let Some(profile) = self.receiver(source, source.identity.as_ref()).await? {
            return match source.platform {
                Some(_) => get(self.known_adapters(Some(profile)).await?.as_ref(), &app).await,
                None => Ok(None),
            };
        }
        if source.platform.is_none() || self.has_profiles().await? {
            return Ok(None);
        }
        self.own_adapter(&app).await
    }

    /// The adapter that answers. It is the bot that got the message. If nobody knows it, it is the bot of the profile.
    async fn delivery(&self, source: &Source) -> Found<'a> {
        let message = json!([Object::argument("source")]);
        let profile = source.profile.as_deref();
        if source
            .detached_route
            .as_ref()
            .is_some_and(|route| !route.is_empty())
        {
            // The chat left this conversation, so only the people in the app of Hermes get the answer.
            let bot = source.identity.as_ref();
            let profile = bot.map_or(profile, |bot| Some(&bot.runtime_profile));
            let adapters = self.known_adapters(profile).await?;
            return get(adapters.as_ref(), &json!(App("local".to_owned()))).await;
        }
        let intake = self.this.make("_intake_adapter_for", message, json!({}));
        if let Some(adapter) = intake.await? {
            return Ok(Some(adapter));
        }
        let app = source.platform.as_ref();
        if let Some(profile) = self.receiver(source, source.identity.as_ref()).await? {
            // The bot has no connection now. The answer must not go out through another one.
            return self.relay(app, Some(profile)).await;
        }
        let own = self
            .this
            .make("_authorization_adapter", json!([app, profile]), json!({}));
        if let Some(adapter) = own.await? {
            return Ok(Some(adapter));
        }
        match self.lent_adapter(source).await? {
            None => self.relay(app, profile).await,
            adapter => Ok(adapter),
        }
    }

    /// The relay, if the profile has it and it stands for this app.
    async fn relay(&self, app: Option<&App>, profile: Option<&str>) -> Found<'a> {
        let adapters = self.known_adapters(profile).await?;
        let has_config = self.this.child("config").await?.is_some();
        let (Some(app), true, Some(adapters)) = (app, has_config, adapters) else {
            return Ok(None);
        };
        if !contains(&adapters, App("relay".to_owned())).await? {
            return Ok(None);
        }
        self.transport(app, Some(adapters)).await
    }

    /// The profile with this adapter, if the gateway still uses the adapter.
    async fn owner(&self, adapter: &Value, app: &Value) -> Result<Option<Owner>, HermesError> {
        let is = self.name("operator:is_");
        let is_it = async |other: Option<Live<'a>>| {
            is.call::<bool>("", json!([adapter, other]), json!({}))
                .await
        };
        if is_it(self.own_adapter(app).await?).await? {
            return Ok(Some(Owner { profile: None }));
        }
        let Some(others) = self.other_adapters().await? else {
            return Ok(None);
        };
        let list = self.name("builtins:list");
        let profiles: Vec<String> = list.call("", json!([others]), json!({})).await?;
        for profile in profiles {
            let adapters = get(Some(&others), &json!(profile)).await?;
            if is_it(get(adapters.as_ref(), app).await?).await? {
                let profile = Some(profile);
                return Ok(Some(Owner { profile }));
            }
        }
        Ok(None)
    }

    /// The adapter that made the source, and its profile, as a tuple. It is `None` after a restart.
    async fn live_owner(&self, app: &Value) -> Result<Value, HermesError> {
        let source = Live::argument(self.call, "source");
        let adapter = match method(Some(&source), "_transport_adapter_ref").await? {
            Some(adapter) => adapter.make("", json!([]), json!({})).await?,
            None => None,
        };
        let (Some(adapter), false) = (adapter, app.is_null()) else {
            return Ok(Value::Null);
        };
        let owner = self.owner(&json!(adapter), app).await?;
        let answer = owner.map(|Owner { profile }| {
            json!(Tuple {
                items: (adapter, profile)
            })
        });
        Ok(answer.unwrap_or_default())
    }

    /// The homes that Hermes must read first, before it can check these messages.
    async fn homes_to_load(&self) -> Result<Vec<Value>, HermesError> {
        let list = self.name("builtins:list");
        let sources = json!([Object::argument("sources")]);
        let Some(sources) = list.make("", sources, json!({})).await? else {
            return Ok(Vec::new());
        };
        let is_ready = self.name("gateway.profile_scope_prefetch:authorization_scope_ready");
        let mut homes: Vec<Value> = Vec::new();
        for index in 0..sources.length().await? {
            let source = sources.item(index).await?;
            let home = self
                .this
                .call("_authorization_home_for_source", json!([source]), json!({}));
            let home = home.await?;
            if !homes.contains(&home) {
                homes.push(home);
            }
        }
        let mut answer = Vec::new();
        for home in homes {
            let Truth(is_ready) = is_ready.call("", json!([home]), json!({})).await?;
            if !is_ready {
                answer.push(home);
            }
        }
        Ok(answer)
    }

    /// The home with the list of the people who may write to the bot. `None` is the home of the current profile.
    async fn home_of_rights(&self, source: &Source) -> Result<Value, HermesError> {
        if source.identity.is_some() || source.has_receiver_home() {
            return Ok(json!(source.receiver_home()));
        }
        if !self.has_profiles().await? {
            return Ok(Value::Null);
        }
        // Nothing names the bot that got the message, so it is the bot that will answer.
        let message = json!([Object::argument("source")]);
        let Some(adapter) = self
            .this
            .make("_delivery_adapter_for", message, json!({}))
            .await?
        else {
            return Ok(Value::Null);
        };
        let owner = self.owner(&json!(adapter), &json!(source.platform)).await?;
        let home = match owner.and_then(|owner| owner.profile) {
            // The home of the gateway itself, and not the one of the profile that answers now.
            None => {
                let home = self.name("hermes_constants:get_process_hermes_home");
                home.call::<Value>("", json!([]), json!({})).await?
            }
            Some(profile) => {
                let home = self.name("hermes_cli.profiles:get_profile_dir");
                home.call("", json!([profile]), json!({})).await?
            }
        };
        Ok(home)
    }

    /// The profile whose bot got the message, for the rules of this bot.
    async fn profile_of_bot(&self, source: &Source) -> Result<Option<String>, HermesError> {
        let message = json!([Object::argument("source")]);
        if let Some(owner) = self
            .this
            .make("_transport_owner", message, json!({}))
            .await?
        {
            return owner.value(1).await;
        }
        Ok(match &source.identity {
            Some(bot) if bot.multiplexed => {
                Some(bot.transport_profile.clone()).filter(|profile| profile != DEFAULT)
            }
            _ => source.profile.clone(),
        })
    }

    /// The source of a saved conversation, with the bot that got its messages.
    async fn restored(&self, mut source: Source) -> Found<'a> {
        let Some(origin) = Live::argument(self.call, "entry").child("origin").await? else {
            return Ok(None);
        };
        let restore = self.name("gateway.session_identity:restore_identity");
        let bot: Value = self
            .call
            .need(".entry.transport_profile")
            .unwrap_or_default();
        let named = json!({"runner": self.this, "transport_profile": bot});
        restore.call::<Value>("", json!([origin]), named).await?;
        let bot = self.name("gateway.session_identity:identity_of");
        let bot: Option<Record<Identity>> = bot.call("", json!([origin]), json!({})).await?;
        source.identity = bot.map(|bot| bot.fields);
        let bot = source.identity.as_ref();
        if self.has_profiles().await?
            && self.receiver(&source, bot).await?.is_none()
            && self.relay(source.platform.as_ref(), None).await?.is_some()
        {
            let find = "gateway.session_native_recovery_routes:verified_restored_relay_source";
            let args = json!([self.this, Object::argument("entry")]);
            let relayed = self.name(find).make("", args, json!({})).await?;
            if relayed.is_some() {
                return Ok(relayed);
            }
        }
        Ok(Some(origin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_of_another_profile_closes_the_space() {
        let route = |chat: Option<&str>, thread: &str, profile: &str| -> Route {
            serde_json::from_value(json!({
                "name": "", "platform": "google_chat", "profile": profile, "enabled": true, "guild_id": null,
                "chat_id": chat, "thread_id": thread, "bot_profile": null, "user_id": null,
            }))
            .unwrap()
        };
        let closes = |route| has_thread_of_another(&[route], "spaces/A", "work");
        assert!(closes(route(
            Some("spaces/A"),
            "spaces/A/threads/1",
            "home"
        )));
        assert!(closes(route(None, "spaces/A/threads/1", "home")));
        assert!(!closes(route(None, "spaces/A/threads/1", "work")));
        assert!(!closes(route(None, "spaces/AB/threads/1", "home")));
        assert!(!closes(route(Some("spaces/A"), "", "home")));
    }
}
