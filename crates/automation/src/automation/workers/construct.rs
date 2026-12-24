//! What the gateway knows about a turn and a worker does not: the backup models, the prompt and the examples.

use serde_json::{Value, json};

use super::KEPT;
use crate::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::kept,
    busy::made,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
    turn::tools::{fields, given, inside, is_dict},
};

const FALLBACK: &str = "gateway.session_worker_construct:_fallback_chain";
const PROMPT: &str = "gateway.session_worker_construct:_ephemeral_prompt";
const EXAMPLES: &str = "gateway.session_worker_construct:session_prefill";
const HELD: &str = "gateway.session_worker_construct:_held_prefill";
const READ: &str = "gateway.session_worker_construct:_read_prefill";

macro_rules! publication {
    ($name:literal) => {
        concat!(
            "gateway.session_worker_construct:_PrefillPublication.",
            $name
        )
    };
}

const KEYS: [&str; 3] = [
    "fallback_model",
    "ephemeral_system_prompt",
    "prefill_messages",
];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_worker_construct:construct_inputs",
        |call, chat_id: Value| async {
            let owner = Live::argument(call, "authority");
            let policy = Object::argument("policy");
            let read = async {
                let models: Value = owner.function(FALLBACK, (&owner, &policy)).await?;
                let args = (&owner, &policy, &chat_id, Object::argument("source"));
                let prompt: Value = owner.function(PROMPT, args).await?;
                let args = (&owner, &policy, &chat_id);
                let examples = owner.made_by(EXAMPLES, args).await?;
                Ok(json!({
                    "fallback_model": models,
                    "ephemeral_system_prompt": prompt,
                    "prefill_messages": examples,
                }))
            };
            let scope = owner.other("gateway.session_authorities:owner_scope");
            scope.within("", [&owner], read).await
        }
    )
    .keeps(KEPT),
    flow!(FALLBACK, |call| async {
        let owner = Live::argument(call, "authority");
        let policy = Live::argument(call, "policy");
        if policy.is_on("safe_mode").await? {
            return Ok(None);
        }
        if policy.is_on("ignore_user_config").await? {
            // This chat never reads the settings of the profile.
            let config = policy.part_of("config", [&owner]).await?;
            let find = "hermes_cli.fallback_config:get_fallback_chain";
            let models = owner.made_by(find, [config]).await?;
            return match models {
                Some(models) if models.is_true().await? => Ok(Some(models)),
                _ => Ok(None),
            };
        }
        match owner.child("runner._refresh_fallback_model").await? {
            Some(read) => read.make("", ()).await,
            None => Ok(None),
        }
    })
    .keeps(KEPT),
    flow!(PROMPT, |call, chat_id: Value| async {
        let owner = Live::argument(call, "authority");
        let policy = Live::argument(call, "policy");
        let find = owner.child("runner._get_system_prompt_for_channel").await?;
        let mut parts: Vec<Value> = Vec::new();
        if let Some(find) = find
            && !policy.is_on("ignore_user_config").await?
        {
            let chat = if is_true(&chat_id) {
                chat_id
            } else {
                "".into()
            };
            let args = (Object::name("gateway.config:Platform.LOCAL"), chat);
            let named = json!({"source": Object::argument("source")});
            let find = find.call_named("", args, named);
            parts.push(policy.within("client_env_scope", (), find).await?);
        }
        parts.push(policy.field("skills_prompt").await?);
        let parts = parts.iter().filter(|part| is_true(part));
        let parts: Vec<&str> = parts.filter_map(Value::as_str).collect();
        Ok(Some(parts.join("\n\n")).filter(|prompt| !prompt.is_empty()))
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_construct:session_routing",
        |call| async {
            let policy = Live::argument(call, "policy");
            let args = [Object::argument("authority")];
            let named = json!({"secrets": false});
            let config = policy.part_of_named("config", args, named).await?;
            let routing = config.make("get", ["provider_routing"]).await?;
            Ok(match routing {
                Some(routing) if is_dict(&routing).await? => json!(routing),
                _ => json!({}),
            })
        }
    )
    .keeps(KEPT),
    flow!(EXAMPLES, |call, session_id: Value| async {
        let owner = Live::argument(call, "authority");
        let policy = Live::argument(call, "policy");
        if policy.is_on("ignore_user_config").await? {
            return Ok(None);
        }
        let held = owner.other(HELD).part_of("", [&owner]).await?;
        if !held.says("__contains__", [&session_id]).await? {
            let read = owner.made_by(READ, (&owner, &policy)).await?;
            let read = Tuple { items: [read] };
            held.make("setdefault", (&session_id, read)).await?;
        }
        // The examples of the start stay the same as long as the chat lives.
        let read = held.part_of("__getitem__", [&session_id]).await?;
        read.item(0).await
    })
    .keeps(KEPT),
    flow!(READ, |call| async {
        let owner = Live::argument(call, "authority");
        let policy = Live::argument(call, "policy");
        let home = made("builtins:str", &[inside(&owner, "profile_id")]);
        let mut home = owner.other("pathlib:Path").part_of("", [home]).await?;
        if !home.says("is_absolute", ()).await? {
            home = owner
                .other("hermes_constants:get_hermes_home")
                .part_of("", ())
                .await?;
        }
        let find = async {
            let args = [&owner];
            let config = policy
                .part_of_named("config", args, json!({"secrets": false}))
                .await?;
            let find = "hermes_cli.cli_config_load:_resolve_prefill_messages_file";
            owner.function::<Value>(find, [config]).await
        };
        // The person can name the file in a variable of the terminal.
        let path = policy.within("client_env_scope", (), find).await?;
        let read = "hermes_cli.cli_config_load:_load_prefill_messages";
        match owner.made_by(read, (path, home)).await? {
            Some(read) if read.is_true().await? => Ok(Some(read)),
            _ => Ok(None),
        }
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_construct:construct_kwargs",
        |_call, frame: Value| async { inputs_of(&frame) }
    ),
    flow!(
        "gateway.session_worker_construct:_dict_list",
        |_call, value: Value| async { Ok(is_list(&value)) }
    ),
    flow!(
        "gateway.session_worker_construct:checkpoint_agent_kwargs",
        |call, config: Value| async {
            let usual = Live::name(call, "hermes_cli.config:DEFAULT_CONFIG");
            let usual: Value = usual.call("__getitem__", ["checkpoints"]).await?;
            Ok(checkpoints(&config, &usual))
        }
    ),
    flow!(
        "gateway.session_worker_construct:routing_agent_kwargs",
        |call, config: Value, model: Value, provider: Value, base_url: Value| async {
            let near = Live::name(call, "hermes_cli.models:resolve_fast_mode_overrides");
            let config = Dictionary::or_empty(Some(&config));
            let agent = Dictionary::or_empty(config.some("agent"));
            let tier = agent
                .named("service_tier")
                .cloned()
                .unwrap_or_else(|| "".into());
            let parse = "agent.fast_mode:parse_service_tier";
            let tier: Value = near.function(parse, [tier]).await?;
            let is_fast = near.other("agent.fast_mode:STATIC_TIERS");
            let mut more = Value::Null;
            if is_fast.says("__contains__", [&tier]).await? {
                let named = json!({"provider": provider, "base_url": base_url, "tier": tier});
                more = near.call_named("", [model], named).await?;
            }
            Ok(routing(&config, &tier, &more))
        }
    ),
    Rule::plain(publication!("__init__"), &[], |_| {
        fields(&[
            ("authority", given("authority")),
            ("policy", given("policy")),
            ("session_id", given("session_id")),
            ("box", Value::Null),
        ])
    }),
    flow!(publication!("read"), |call| async {
        let this = Live::argument(call, "self");
        let args = (inside(&this, "authority"), inside(&this, "policy"));
        // One box for each try: two tries are not the same, also when they read the same examples.
        let items = (this.made_by(READ, args).await?,);
        this.set("box", Tuple { items }).await
    }),
    flow!(publication!("hold"), |call| async {
        let this = Live::argument(call, "self");
        let row = (inside(&this, "session_id"), inside(&this, "box"));
        held(&this).await?.make("setdefault", row).await.map(drop)
    }),
    flow!(publication!("publish"), |call| async {
        let this = Live::argument(call, "self");
        let [chat, box_] = ["session_id", "box"].map(|name| inside(&this, name));
        held(&this).await?.put("", chat, box_).await
    }),
    flow!(publication!("withdraw"), |call| async {
        let this = Live::argument(call, "self");
        let held = held(&this).await?;
        let chat = inside(&this, "session_id");
        let is_own = match (held.make("get", [&chat]).await?, this.child("box").await?) {
            (Some(now), Some(own)) => now.same(&own).await?,
            (now, own) => now.is_none() && own.is_none(),
        };
        if is_own {
            held.make("pop", (chat, Value::Null)).await?;
        }
        Ok(())
    }),
    flow!(
        "gateway.session_worker_construct:stage_session_prefill",
        |call| async {
            let policy = Live::argument(call, "policy");
            let receipt = given("receipt");
            let staged = policy.other("gateway.session_worker_construct:StagedReceipt");
            let staged = staged.part_of("", [&receipt]).await?;
            if !policy.is_on("ignore_user_config").await? {
                let chat = made("operator:getitem", &(receipt, "session_id"));
                let args = (Object::argument("authority"), &policy, chat);
                let new = "gateway.session_worker_construct:_PrefillPublication";
                staged
                    .set("on_create", policy.other(new).part_of("", args).await?)
                    .await?;
            }
            Ok(staged)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_construct:release_session_prefill",
        |call| async {
            let owner = Live::argument(call, "authority");
            if let Some(held) = owner.child("_local_prefill").await? {
                let chats = owner.function::<Vec<Value>>("builtins:list", [given("session_ids")]);
                for chat in chats.await? {
                    held.make("pop", (str_of(&chat), Value::Null)).await?;
                }
            }
            Ok(())
        }
    )
    .keeps(&["authority", "session_ids"]),
    flow!(HELD, |call| async {
        kept(
            &Live::argument(call, "authority"),
            "_local_prefill",
            json!({}),
        )
        .await
    })
    .keeps(KEPT),
];

/// The examples that the authority has for its chats.
async fn held<'a>(this: &Live<'a>) -> Done<Live<'a>> {
    this.other(HELD)
        .part_of("", [inside(this, "authority")])
        .await
}

/// Whether it is a list of dictionaries, or nothing.
fn is_list(value: &Value) -> bool {
    let is_dictionary = crate::access::dictionary::is_dictionary;
    value.is_null()
        || value
            .as_array()
            .is_some_and(|all| all.iter().all(is_dictionary))
}

fn wrong_start() -> HermesError {
    HermesError::new("builtins:ValueError", "invalid_managed_worker_bootstrap")
}

/// What the worker gives its agent. A gateway of an older version does not send it.
fn inputs_of(frame: &Value) -> Done<Value> {
    let frame = Dictionary::or_empty(Some(frame));
    let policy = Dictionary::or_empty(frame.named("policy"));
    let request = policy.some("request_json").and_then(Value::as_str);
    let request = crate::python::parse(request.unwrap_or("{}"));
    let request = request.map_err(|_| wrong_start())?;
    let Some(inputs) = request
        .get("construct_v1")
        .filter(|inputs| !inputs.is_null())
    else {
        return Ok(json!({}));
    };
    let Some(row) = inputs.as_object() else {
        return Err(wrong_start());
    };
    let is_right = row.len() == KEYS.len()
        && KEYS.iter().all(|key| row.contains_key(*key))
        && is_list(&row["fallback_model"])
        && is_list(&row["prefill_messages"])
        && (row["ephemeral_system_prompt"].is_null() || row["ephemeral_system_prompt"].is_string());
    if is_right {
        Ok(inputs.clone())
    } else {
        Err(wrong_start())
    }
}

/// How the agent keeps copies of the files that it changes. An old settings file can have only yes or no.
fn checkpoints(config: &Value, usual: &Value) -> Value {
    let config = Dictionary::or_empty(Some(config));
    let row = match config.named("checkpoints") {
        Some(Value::Bool(is_on)) => {
            let mut row = Dictionary::default();
            row.put("enabled", *is_on);
            row
        }
        row => Dictionary::or_empty(row),
    };
    let of = |key: &str| row.named(key).unwrap_or(&usual[key]);
    json!({
        "checkpoints_enabled": of("enabled"),
        "checkpoint_max_snapshots": of("max_snapshots"),
        "checkpoint_max_total_size_mb": of("max_total_size_mb"),
        "checkpoint_max_file_size_mb": of("max_file_size_mb"),
    })
}

/// Which companies can run the model, and how fast.
fn routing(config: &Dictionary, tier: &Value, more: &Value) -> Value {
    let rules = Dictionary::or_empty(config.some("provider_routing"));
    let score = Dictionary::or_empty(config.some("openrouter")).value("min_coding_score");
    let is_score = crate::python::number(&score)
        .is_some_and(|number| !score.is_string() && (0.0..=1.0).contains(&number));
    json!({
        "providers_allowed": rules.value("only"),
        "providers_ignored": rules.value("ignore"),
        "providers_order": rules.value("order"),
        "provider_sort": rules.value("sort"),
        "provider_require_parameters":
            rules.named("require_parameters").unwrap_or(&Value::Bool(false)),
        "provider_data_collection": rules.value("data_collection"),
        "service_tier": tier,
        "request_overrides": more,
        "openrouter_min_coding_score": is_score.then_some(score),
    })
}
