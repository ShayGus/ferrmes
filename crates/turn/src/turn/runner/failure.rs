//! Why a turn failed, and what the person reads about it.

use serde::Serialize;
use serde_json::{Value, json};

use super::super::tools::{attributes, is_dict, or_nothing, quiet, some};
use crate::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::NONE,
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true, is_word},
    },
};

const CHAIN: &str = "gateway.run_turn_runner:_cause_chain";
const AUTH_ERROR: &str = "hermes_cli.auth:AuthError";

/// Hermes gives a failure of this kind the action "Update API key".
const KEY_IS_WRONG: &str = "auth_permanent";

pub(in crate::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:_persisted_turn",
        |call, compressions: Value| async {
            let result = Live::argument(call, "result");
            if !is_dict(&result).await? {
                return Ok(None);
            }
            let agent = Live::argument(call, "agent");
            let has = async |key| result.says("get", [key]).await;
            let status = if has("interrupted").await? {
                "interrupted"
            } else if has("failed").await? || has("error").await? {
                "error"
            } else {
                "complete"
            };
            let count = agent
                .known_field::<Value>("context_compressor.compression_count")
                .await?;
            let is_whole = compressions.is_i64() || compressions.is_u64();
            let named = json!({
                "compression_unchanged": is_whole && Some(compressions) == count,
                // Hermes looks for the same rows. The agent has copies of ours, with its changes.
                "prefix_row_matches": agent.other("operator:eq"),
            });
            let [row] = attributes(&agent, ["_persist_user_message_idx"]).await?;
            let args = (
                result.make("get", ["messages"]).await?,
                row,
                Object::argument("agent_history"),
                result.make("get", ["final_response"]).await?,
                status,
            );
            let receipt = agent.other("agent.persisted_turn_receipt:persisted_turn_receipt");
            receipt.make_named("", args, named).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:_agent_persisted_flag",
        |call| async {
            let result = Live::argument(call, "result");
            is_saved(&result, Live::optional(call, "agent").as_ref()).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:_settle_api_runtime_lock",
        |call| async {
            let [agent, result, captured] =
                ["agent", "result", "captured"].map(|name| Live::argument(call, name));
            settle_model(&agent, &result, &captured).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:_resolution_failure_identity",
        |call| async {
            let error = Broken::of(Live::argument(call, "exc")).await?;
            let policy = Live::optional(call, "policy");
            error
                .route(policy.as_ref(), Object::argument("runner"))
                .await
        }
    ),
    turn!(
        "gateway.run_turn_runner:_resolution_failure_reply",
        |call, platform: Value| async {
            let error = Broken::of(Live::argument(call, "exc")).await?;
            let (text, reason, can_repeat) = error.reply(is_word(&platform, "local")).await?;
            Ok(Tuple {
                items: (text, reason, can_repeat),
            })
        }
    ),
];

/// Whether the agent wrote the rows of this turn into the database. If it did not, Hermes writes them.
async fn is_saved(result: &Live<'_>, agent: Option<&Live<'_>>) -> Done<bool> {
    let known: Value = result.call("get", ["agent_persisted"]).await?;
    if !known.is_null() {
        return Ok(is_true(&known));
    }
    let Some(agent) = agent else {
        return Ok(false);
    };
    if agent.child("_session_db").await?.is_none() {
        return Ok(false);
    }
    let reason: Value = result.call("get", ["failure_reason"]).await?;
    if !or_nothing(&reason).starts_with("session_persistence_failed:") {
        return Ok(true);
    }
    // The database refused something. The row of the person can still be there, and it must not come twice.
    let [row] = attributes(agent, ["_persist_user_message_idx"]).await?;
    let messages = result.make("get", ["messages"]).await?;
    let (Some(messages), Some(row)) = (messages, row.as_u64()) else {
        return Ok(false);
    };
    let Ok(row) = usize::try_from(row) else {
        return Ok(false);
    };
    if row >= messages.length().await? {
        return Ok(false);
    }
    let Some(message) = messages.item(row).await? else {
        return Ok(false);
    };
    let mark = Object::name("agent.context_compressor:_DB_PERSISTED_MARKER");
    Ok(is_dict(&message).await? && message.says("get", [mark]).await?)
}

/// A caller of the API can fix the model of a chat. If another model answered, the turn failed.
async fn settle_model(agent: &Live<'_>, result: &Live<'_>, captured: &Live<'_>) -> Done<()> {
    let locked = "gateway.session_api_turn:api_runtime_locked";
    let Some(api) = agent.made_by(locked, NONE).await? else {
        return Ok(());
    };
    if !is_dict(result).await? {
        return Ok(());
    }
    let settings = api.part_of("__getitem__", ["settings"]).await?;
    let source: Value = settings.call("get", ["route_source"]).await?;
    let named = json!({
        "route": settings.make("get", ["route"]).await?,
        "requested_runtime": settings.make("get", ["requested_runtime"]).await?,
        "route_source": some(&source).cloned().unwrap_or_else(|| "".into()),
        "confirmed_runtime_lock": true,
        "resolved_runtime": api.make("get", ["resolved_runtime"]).await?,
    });
    let adapter = api.part_of("__getitem__", ["adapter"]).await?;
    let runtime = adapter
        .make_named("_turn_runtime_metadata", [agent], named)
        .await;
    let runtime = match runtime {
        Err(error) if is_a(agent, &error, &["builtins:RuntimeError"]).await? => {
            let failed = json!({
                "final_response": "",
                "failed": true,
                "completed": false,
                "error": error.text(),
            });
            return result.call("update", [failed]).await;
        }
        runtime => runtime?,
    };
    let usage = captured.part_of("__getitem__", ["usage"]).await?;
    usage.put("", "runtime", runtime).await
}

/// An error before the agent started: Hermes found no model, or no key for it.
struct Broken<'a> {
    error: Live<'a>,
    /// The error, and the ones behind it.
    links: Vec<Live<'a>>,
    logins: Vec<Login<'a>>,
}

/// An error that says something about the login of a provider.
struct Login<'a> {
    error: Live<'a>,
    code: Value,
    provider: Value,
    is_logged_out: bool,
    can_repeat: bool,
}

/// The text for the person, the reason, and whether the same message can work later.
type Reply = (Value, Value, Value);

fn reply(text: impl Into<Value>, reason: impl Into<Value>, can_repeat: bool) -> Reply {
    (text.into(), reason.into(), can_repeat.into())
}

async fn shown(error: &Live<'_>) -> Done<String> {
    let text: String = error.function("builtins:str", [error]).await?;
    Ok(format!("⚠️ {text}"))
}

impl<'a> Broken<'a> {
    async fn of(error: Live<'a>) -> Done<Self> {
        let links = must(error.made_by(CHAIN, [&error]).await?)?.items().await?;
        let mut logins = Vec::new();
        for error in &links {
            if !error.is_one_of(&[AUTH_ERROR]).await? {
                continue;
            }
            let [code, provider, is_logged_out, can_repeat] =
                attributes(error, ["code", "provider", "relogin_required", "retryable"]).await?;
            logins.push(Login {
                error: error.clone(),
                code,
                provider,
                is_logged_out: is_true(&is_logged_out),
                can_repeat: can_repeat == true,
            });
        }
        Ok(Self {
            error,
            links,
            logins,
        })
    }

    /// The provider and the model of the turn, as far as Hermes knows them. The app shows the right button with it.
    async fn route(&self, policy: Option<&Live<'_>>, runner: impl Serialize) -> Done<Dictionary> {
        let mut route = Dictionary::default();
        let is_unset = |login: &Login<'_>| {
            login.code == "no_provider_configured" || login.code == "invalid_provider"
        };
        if self.logins.iter().any(is_unset) {
            return Ok(route);
        }
        let plain = |value: &Value| strip(&or_nothing(value)).to_lowercase();
        let mut providers = self.logins.iter().map(|login| plain(&login.provider));
        let provider = providers.find(|provider| !matches!(provider.as_str(), "" | "auto"));
        let own = match policy {
            Some(policy) => quiet(Self::own_route(policy, runner).await)?,
            None => None,
        };
        let (own_provider, model) = own.unwrap_or_default();
        let provider = provider.unwrap_or(own_provider);
        let provider = Some(provider).filter(|provider| provider != "auto");
        for (key, value) in [("provider", provider.unwrap_or_default()), ("model", model)] {
            if !value.is_empty() {
                route.put(key, value);
            }
        }
        Ok(route)
    }

    /// The provider and the model that the chat itself has.
    async fn own_route(policy: &Live<'_>, runner: impl Serialize) -> Done<(String, String)> {
        let active = policy.other("gateway.session_authorities:active_authority");
        let owner = active.make("", [json!(runner)]).await?;
        let found: Tuple<(Value, Value)> = policy.call("effective", [owner]).await?;
        let (settings, model) = found.items;
        let settings = Dictionary::or_empty(Some(&settings));
        let text = |value: &Value| strip(&or_nothing(value)).to_owned();
        let Some(own) = settings.named("model").and_then(Dictionary::of) else {
            return Ok((String::new(), text(&model)));
        };
        let model = match some(&model) {
            Some(model) => text(model),
            None => text(&own.value("default")),
        };
        Ok((text(&own.value("provider")).to_lowercase(), model))
    }

    async fn reply(&self, is_local: bool) -> Done<Reply> {
        let error = &self.error;
        let no_server = "hermes_cli.runtime_provider_custom:LocalRuntimeUnavailableError";
        if error.is_one_of(&[no_server]).await? {
            // The model is right, but the program on this computer that serves it does not run.
            let [code, can_repeat] = attributes(error, ["error_code", "retryable"]).await?;
            return Ok((shown(error).await?.into(), code, can_repeat));
        }
        let with_code = |code: &str| self.logins.iter().find(|login| login.code == code);
        if with_code("invalid_provider").is_some() {
            return Ok(reply(shown(error).await?, "invalid_provider", false));
        }
        if let Some(login) = with_code("no_provider_configured") {
            return Ok(reply(shown(&login.error).await?, KEY_IS_WRONG, false));
        }
        let codes = error.other("hermes_cli.auth_constants:CLI_LOGIN_REFUSAL_CODES");
        for login in &self.logins {
            if codes.says("__contains__", [&login.code]).await? {
                return Ok(reply(shown(&login.error).await?, KEY_IS_WRONG, false));
            }
        }
        if error
            .is_one_of(&["persistence.core.errors:AuthorityRefusal"])
            .await?
        {
            return self.refused().await;
        }
        let is_full = "hermes_cli.auth:is_rate_limited_auth_error";
        for link in &self.links {
            if link.function(is_full, [link]).await? {
                return Ok(reply(self.provider_text().await?, "rate_limit", true));
            }
        }
        let is_short = |login: &&Login<'_>| {
            !login.is_logged_out && (login.code == "temporarily_unavailable" || login.can_repeat)
        };
        if let Some(login) = self.logins.iter().find(is_short) {
            let code = or_nothing(&login.code);
            let code = match code.as_str() {
                "" | "temporarily_unavailable" | "upstream_blocked" => "overloaded".to_owned(),
                _ => code,
            };
            let text = if is_local {
                shown(error).await?.into()
            } else {
                self.provider_text().await?
            };
            return Ok(reply(text, code, true));
        }
        if is_local {
            return Ok(reply(shown(error).await?, KEY_IS_WRONG, false));
        }
        let say = error.other("gateway.run_turn_runner:t");
        if self.logins.is_empty() {
            for link in &self.links {
                if link.is_one_of(&["builtins:OSError"]).await? {
                    // A file of this computer is missing. A new login does not help.
                    let text: Value = say.call("", ["gateway.errors.generic_failed"]).await?;
                    return Ok(reply(text, "host_error", false));
                }
            }
        }
        let text: Value = say.call("", ["gateway.errors.no_credentials"]).await?;
        Ok(reply(text, KEY_IS_WRONG, false))
    }

    /// The chat has its own key, and that one is gone, for example after a restart.
    async fn refused(&self) -> Done<Reply> {
        const GONE: &str = "launch_credentials_unavailable";
        let error = &self.error;
        let reason: Value = error.field("reason").await?;
        if reason == GONE {
            let copy = "agent.turn_failure_copy:launch_credentials_copy";
            let text: Value = error.function(copy, [error]).await?;
            return Ok(reply(text, GONE, false));
        }
        let reason = crate::python::str_of(&reason);
        let text = format!(
            "⚠️ This session's launch credentials are no longer available ({reason}), so this message wasn't \
             processed. Start a new session from the CLI to bind them again."
        );
        Ok(reply(text, KEY_IS_WRONG, false))
    }

    async fn provider_text(&self) -> Done<Value> {
        let text: String = self.error.function("builtins:str", [&self.error]).await?;
        let say = "gateway.run:_gateway_provider_error_reply";
        self.error.function(say, [text]).await
    }
}

/// The result of a turn that ended before the agent started.
pub(super) async fn no_model<'a>(
    error: &crate::rules::HermesError,
    near: &Live<'a>,
    platform: impl Serialize,
    policy: Option<&Live<'a>>,
) -> Done<Option<Live<'a>>> {
    let names = near.other("gateway.run_turn_runner:_resolution_failure_reply");
    let said = names.part_of("", (error, platform)).await?;
    let mut failed = Dictionary::or_empty(Some(&json!({
        "final_response": said.item(0).await?,
        "messages": [],
        "api_calls": 0,
        "tools": [],
        "failed": true,
        "completed": false,
        "error": error.text(),
    })));
    let runner = Object::argument("self._runner");
    let route = "gateway.run_turn_runner:_resolution_failure_identity";
    let route: Dictionary = near.function(route, (error, policy, runner)).await?;
    failed.update(route);
    let args = (failed, said.item(1).await?, said.item(2).await?);
    let stamp = "agent.turn_failure_copy:stamp_failure";
    except(near.made_by(stamp, args).await)?
}
