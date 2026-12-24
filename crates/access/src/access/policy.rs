//! The own rules of a bot: who may send it a private message, and which groups it answers. It is
//! `gateway/platforms/access_policy_mixin.py` of Hermes.
//!
//! The rule of a bot is `open`, `allowlist`, `disabled` or `pairing`. An open bot still says no until the owner allows
//! everybody in a second setting. The setting of one profile never opens the bot of another profile.

use serde_json::{Value, json};

use super::adapters::text;
use crate::{
    python::strip,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, members},
    },
};

const MIXIN: &str = "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin";
const PRIVATE: &str = "_dm_policy";
const GROUPS: &str = "_group_policy";

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin.__init_subclass__",
        &[],
        |call| async {
            let class = Live::argument(&call, "cls");
            let mixin = class.other(MIXIN);
            let above = class.other("builtins:super").part_of("", (mixin, &class));
            let named: Value = class.given("kwargs").field("").await?;
            above
                .await?
                .run_named("__init_subclass__", (), named)
                .await?;
            let start: Value = class.field("ALLOW_ALL_ENV_PREFIX").await?;
            if is_true(&start) && !strip(&text(&class, &start).await?).is_empty() {
                return Ok(Value::Null);
            }
            let class: String = class.field("__qualname__").await?;
            let text = "mixes in OwnAccessPolicyMixin but sets no ALLOW_ALL_ENV_PREFIX";
            let text = format!("{class} {text}");
            Err(HermesError::new("builtins:TypeError", text))
        }
        .await
    ),
    Rule::plain(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin.enforces_own_access_policy",
        &[],
        |_| Some(true.into()),
    ),
    Rule::plain(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._allow_all_env_names",
        &["ALLOW_ALL_ENV_PREFIX"],
        |call| {
            let prefix: String = call.need("ALLOW_ALL_ENV_PREFIX")?;
            let own = format!("{prefix}_ALLOW_ALL_USERS");
            let items = ["GATEWAY_ALLOW_ALL_USERS", own.as_str()];
            Answer::of(&Tuple { items })
        },
    ),
    Rule::flow(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._open_dm_opted_in",
        &[],
        |call| {
            Box::pin(async move {
                Some(Answer::result(
                    is_open(&Live::argument(&call, "self")).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._entry_matches",
        &[],
        |call| {
            Box::pin(async move {
                let id: Value = call.get("target")?;
                let entries: Value = call.get("entries")?;
                if let Some(entries) = members(&entries) {
                    return Some(entries.contains(&id).into());
                }
                let contains = Live::name(&call, "operator:contains");
                let args = json!(["entries", "target"].map(Object::argument));
                let answer = contains.call::<bool>("", args).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._live_dm_allow_from",
        &["_allow_from"],
        |_| Answer::of(&Object::argument("self._allow_from")),
    ),
    Rule::flow(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._is_dm_allowed",
        &[PRIVATE],
        |call| {
            Box::pin(async move {
                let policy: Value = call.need(PRIVATE)?;
                let bot = Live::argument(&call, "self");
                let sender = json!(Object::argument("sender_id"));
                Some(Answer::result(if policy == "allowlist" {
                    listed(&bot, &sender).await
                } else if policy == "open" {
                    bot.call("_open_dm_opted_in", json!([])).await
                } else {
                    Ok(false.into())
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._is_dm_intake_allowed",
        &[PRIVATE],
        |call| {
            Box::pin(async move {
                let policy: Value = call.need(PRIVATE)?;
                let sender: Value = call.get("sender_id")?;
                let bot = Live::argument(&call, "self");
                Some(Answer::result(may_ask(&bot, &policy, &sender).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.access_policy_mixin:OwnAccessPolicyMixin._is_group_allowed",
        &[GROUPS],
        |call| {
            Box::pin(async move {
                let policy: Value = call.need(GROUPS)?;
                if policy != "allowlist" {
                    return Some((policy == "open").into());
                }
                let bot = Live::argument(&call, "self");
                let args = ["self._group_allow_from", "chat_id"].map(Object::argument);
                let answer = bot.call::<Value>("_entry_matches", json!(args));
                Some(Answer::result(answer.await))
            })
        },
    ),
];

/// Whether the owner allows everybody to write.
async fn is_open(bot: &Live<'_>) -> Result<bool, HermesError> {
    let names = bot.call("_allow_all_env_names", json!([]));
    let Tuple { items: names }: Tuple<Vec<String>> = names.await?;
    let read = bot.other("gateway.platforms.access_policy_mixin:get_scoped_secret");
    for name in names {
        let value: Value = read.call("", json!([name, ""])).await?;
        let value = text(bot, &value).await?.to_lowercase();
        if ["true", "1", "yes"].contains(&strip(&value)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the list for private messages has the person. The bot knows how its app writes an id.
async fn listed(bot: &Live<'_>, sender: &Value) -> Result<Value, HermesError> {
    let list = bot.make("_live_dm_allow_from", json!([])).await?;
    let args = json!([list, sender]);
    bot.call("_entry_matches", args).await
}

/// Whether a private message can come in. With pairing codes everybody can ask for one.
async fn may_ask(bot: &Live<'_>, policy: &Value, sender: &Value) -> Result<Value, HermesError> {
    if !is_true(sender) {
        return Ok(false.into());
    }
    let sender = text(bot, sender).await?;
    let sender = strip(&sender);
    if sender.is_empty() {
        return Ok(false.into());
    }
    if policy == "pairing" {
        return Ok(true.into());
    }
    bot.call("_is_dm_allowed", json!([sender])).await
}
