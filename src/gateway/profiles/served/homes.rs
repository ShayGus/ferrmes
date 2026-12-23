//! Which profile a message belongs to, by its home.

use serde_json::{Value, json};

use super::{Homes, is_set};
use crate::gateway::{
    profiles::http::{ask, made, part_of},
    python::quoted,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const REJECTED: &str = "gateway.profile_routing:ProfileRouteRejected";
const USUAL_HOME: &str = "hermes_constants:get_hermes_home";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.run_profile_home:resolve_profile_home_for_source",
        &[],
        |call| Box::pin(async move { Some(Answer::result(home_of(&call).await)) }),
    ),
    Rule::flow(
        "gateway.run_profile_home:completion_event_scope_or_refuse",
        &[],
        |call| Box::pin(async move { Some(Answer::result(enter(&call).await)) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.run_profile_scope:prepare_profile_runtime_scope",
        &[],
        |call| Box::pin(async move { Some(Answer::result(prepare(&call).await)) }),
    ),
    Rule::flow("gateway.run_profile_home:_served_names", &[], |call| {
        Box::pin(async move {
            let names = served_names(&call, &Live::argument(&call, "config")).await;
            Some(Answer::result(
                names.map(|names| json!({"$set": names, "frozen": false})),
            ))
        })
    }),
];

async fn served_names(call: &Call, config: &Live<'_>) -> Result<Vec<String>, HermesError> {
    let homes = made("gateway.run:_multiplex_profile_homes", json!([config]));
    let homes: Vec<Tuple<(String, Value)>> = ask(call, "builtins:list", json!([homes])).await?;
    let homes: Homes = homes.into_iter().map(|home| home.items).collect();
    Ok(homes.into_iter().map(|(name, _)| name).collect())
}

fn rejected(profile: &str) -> Result<HermesError, HermesError> {
    let error = json!({"$": REJECTED, "args": [profile, profile]});
    serde_json::from_value(error)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

/// A message for a profile that this gateway does not serve is refused. The first profile never gets it, because it has
/// its own settings, memory and secrets.
async fn home_of(call: &Call) -> Result<Value, HermesError> {
    let (runner, source) = (
        Live::argument(call, "runner"),
        Live::argument(call, "source"),
    );
    let known = "gateway.session_identity:identity_of";
    if let Some(identity) = runner.made_by(known, [&source]).await? {
        return identity.field("runtime_home").await;
    }
    let config = runner.child("config").await?;
    let has_more = match &config {
        Some(config) => is_set(config, "multiplex_profiles").await?,
        None => false,
    };
    let mut asked = None;
    let search = Search {
        call,
        runner: &runner,
        source: &source,
        config: json!(config),
        has_more,
    };
    let error = match search.home(&mut asked).await {
        Err(error) if !error.is_cancel() && error.class() != REJECTED => error,
        found => return found,
    };
    let (place, kind) = (search.place().await?, error.class_name());
    if let Some(profile) = asked.as_deref().filter(|_| has_more) {
        tracing::warn!(
            "Refusing source {place}: profile {} could not be resolved ({kind})",
            quoted(profile)
        );
        return Err(rejected(profile)?.because(&error));
    }
    let server = search.server().await?;
    let profile = asked.as_deref().unwrap_or("(no profile)");
    tracing::warn!(
        "Failed to resolve profile directory for source {place} (guild_id={server}), falling back to global \
         HERMES_HOME: {profile} ({kind})"
    );
    ask(call, USUAL_HOME, json!([])).await
}

struct Search<'a> {
    call: &'a Call,
    runner: &'a Live<'a>,
    source: &'a Live<'a>,
    config: Value,
    has_more: bool,
}

impl Search<'_> {
    /// The chat app of the message and its chat, for the log.
    async fn place(&self) -> Result<String, HermesError> {
        let app = part_of(self.source, "platform");
        let app: String = ask(
            self.call,
            "builtins:str",
            json!([made("builtins:getattr", json!([app, "value", app]))]),
        )
        .await?;
        let chat = json!([part_of(self.source, "chat_id")]);
        let chat: String = ask(self.call, "builtins:str", chat).await?;
        Ok(format!("{app}/{chat}"))
    }

    /// The Discord server of the message, for the log.
    async fn server(&self) -> Result<String, HermesError> {
        let server = made("builtins:getattr", json!([self.source, "guild_id", null]));
        ask(self.call, "builtins:str", json!([server])).await
    }

    /// `asked` is the profile that the message or a rule names. The profile of the gateway is only a guess.
    async fn home(&self, asked: &mut Option<String>) -> Result<Value, HermesError> {
        let call = self.call;
        let name: Option<String> = self.source.field("profile").await?;
        let mut name = name.unwrap_or_default().trim().to_owned();
        if name.is_empty() {
            let find = self
                .runner
                .call::<Option<String>>("_profile_name_for_source", [self.source]);
            name = find.await?.unwrap_or_default();
        }
        *asked = Some(name.clone()).filter(|name| !name.is_empty());
        if name.is_empty() {
            let active = "hermes_cli.profiles:get_active_profile_name";
            let active: Option<String> = ask(call, active, json!([])).await?;
            let active = active.filter(|name| !name.is_empty());
            name = active.unwrap_or_else(|| "default".to_owned());
        }
        let home: Value = ask(call, "hermes_cli.profiles:get_profile_dir", json!([name])).await?;
        let Some(asked) = asked else {
            return Ok(home);
        };
        let Truth(exists) = ask(call, "hermes_cli.profiles:profile_exists", json!([name])).await?;
        if self.has_more && !(exists && self.is_served(&name).await?) {
            let place = self.place().await?;
            tracing::warn!(
                "Refusing source {place}: profile {} is not served by this gateway",
                quoted(asked)
            );
            return Err(rejected(asked)?);
        }
        if !exists {
            let (place, server) = (self.place().await?, self.server().await?);
            tracing::warn!(
                "Profile {} does not exist for source {place} (guild_id={server}), falling back to global HERMES_HOME",
                quoted(asked)
            );
            return ask(call, USUAL_HOME, json!([])).await;
        }
        Ok(home)
    }

    async fn is_served(&self, name: &str) -> Result<bool, HermesError> {
        let real = "hermes_cli.profiles:normalize_profile_name";
        let real: String = ask(self.call, real, json!([name])).await?;
        let served = made(
            "gateway.run_profile_home:_served_names",
            json!([self.config]),
        );
        ask(self.call, "operator:contains", json!([served, real])).await
    }
}

/// The scope of the profile of a finished work. A result for a profile that this gateway does not serve is dropped here
/// for good. The storage of that profile still has it.
async fn enter(call: &Call) -> Result<Value, HermesError> {
    let event = Object::argument("evt");
    let stack = Live::name(call, "contextlib:AsyncExitStack")
        .part_of("", ())
        .await?;
    let scope = Live::argument(call, "runner")
        .part_of("_completion_event_scope", [&event])
        .await;
    let entered = match scope {
        Ok(scope) => stack.call::<Value>("enter_async_context", [scope]).await,
        Err(error) => Err(error),
    };
    match entered {
        Ok(_) => Ok(json!(stack)),
        Err(error) if error.class() == REJECTED => {
            let what: String = call.get("what").unwrap_or_default();
            let event = Live::argument(call, "evt");
            let name = async |field: &str| {
                let name = event.call::<Option<String>>("get", [field]).await?;
                Ok::<_, HermesError>(name.filter(|name| !name.is_empty()))
            };
            let chat = match name("session_key").await? {
                None => name("session_id").await?,
                key => key,
            };
            let chat = chat.unwrap_or_else(|| "<unknown>".to_owned());
            let profile = error.arg(1).cloned().unwrap_or_default();
            tracing::warn!(
                "Dropping {what} for {chat}: profile {profile} is not served by this gateway"
            );
            Ok(Value::Null)
        }
        Err(error) => Err(error),
    }
}

/// Reads the secrets and the terminal rules of a profile in a worker thread.
async fn prepare(call: &Call) -> Result<Value, HermesError> {
    let home = Object::argument("profile_home");
    let load = Live::argument(call, "load_secrets");
    let secrets = json!(load.make("", [&home]).await?);
    let rules = Live::name(call, "gateway.run_profile_scope:get_terminal_scope");
    let read = rules.make("", ());
    let rules = Live::argument(call, "enter_scope")
        .within("", json!([home, secrets]), read)
        .await?;
    Ok(json!(Tuple {
        items: (secrets, rules)
    }))
}
