//! The `@` references in a message, such as a file. Hermes puts their content into the text for the model, and only the
//! words of the person count. It is `gateway/session_context_refs.py` and a part of `gateway/run_inbound.py` of Hermes.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except, is_a, must},
    dictionary::{field, is_dictionary},
    steps::member,
};
use crate::gateway::{
    python::whole_number,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Truth, Tuple, is_true},
    },
};

const CONFINED: &str = "tools.session_search_tool:_cross_profile_reads_confined";
const LENGTH: &str = "agent.model_metadata:get_model_context_length_async";
const POLICY: &str = "gateway.session_policy:policy_for_source";

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound:GatewayInboundMixin._inbound_model_context_length",
        &[],
        |call| length_for_model(&Gateway::of(&call)).await
    ),
    function!(
        "gateway.session_context_refs:expand_references",
        &[],
        |call| {
            let near = Live::name(&call, LENGTH);
            let given = |name| json!(Object::argument(name));
            let how = json!({
                "cwd": given("cwd"), "context_length": given("context_length"), "allowed_root": given("cwd"),
                "own_home": given("own_home"),
            });
            let Truth(has_plugins) = call.get("plugins")?;
            expand(&near, call.get("text")?, how, has_plugins).await
        }
    ),
    function!("gateway.session_context_refs:_inbound_cwd", &[], |call| {
        folder(&Live::argument(&call, "runner")).await
    }),
    function!(
        "gateway.session_context_refs:inbound_references",
        &[],
        |call| expand_in_chat(&Live::argument(&call, "runner"), call.get("text")?).await
    ),
    function!(
        "gateway.session_context_refs:authored_reference_context",
        &[],
        |call| {
            let runner = Live::argument(&call, "runner");
            expand_words(&runner, call.get("message_text")?).await
        }
    ),
    function!(
        "gateway.session_context_refs:managed_turn_text",
        &[],
        |call| {
            let row: Value = call.get("row")?;
            expand_for_worker(&Live::argument(&call, "authority"), &row).await
        }
    ),
    function!(
        "gateway.session_context_refs:_managed_own_home",
        &[],
        |call| home_of_worker(&Live::argument(&call, "authority")).await
    ),
    Rule::plain(
        "gateway.session_context_refs:refused_turn_result",
        &[],
        |call| {
            let refusal: Value = call.get("refusal")?;
            let is_finite = call.get::<Value>("row")?["payload"]["finite"] == true;
            Some(if is_finite {
                json!({
                    "final_response": "", "messages": [], "failed": true, "completed": false, "error": refusal,
                })
                .into()
            } else {
                json!({"final_response": refusal, "messages": []}).into()
            })
        },
    ),
];

/// What the settings say about the size of the model.
struct Limits<'a> {
    settings: Option<Live<'a>>,
    model: Value,
    pin: Option<i64>,
    providers: Value,
}

impl<'a> Limits<'a> {
    /// The settings can have a mistake. Then the parts before it count.
    async fn read(&mut self, near: &Live<'a>) -> Done<()> {
        let load = "gateway.run:_load_gateway_config";
        self.settings = near.made_by(load, ()).await?;
        let settings = must(self.settings.clone())?;
        self.model = settings.call("get", ("model", json!({}))).await?;
        if let Some(pin) = field(&self.model, "context_length") {
            let error = || HermesError::new("builtins:ValueError", "the size is not a number");
            self.pin = Some(whole_number(pin).ok_or_else(error)?);
        }
        let find = "hermes_cli.config:get_compatible_custom_providers";
        self.providers = if let Ok(found) = except(near.made_by(find, [&settings]).await)? {
            json!(found)
        } else {
            let own = settings.make("get", ["custom_providers"]).await?;
            own.map_or_else(|| json!([]), |own| json!(own))
        };
        Ok(())
    }
}

/// The size of the model of this turn. A size in the settings belongs to the model in the settings, so it does not
/// count for another model.
async fn length_for_model(gateway: &Gateway<'_>) -> Done<Value> {
    let this = &gateway.this;
    let mut limits = Limits {
        settings: None,
        model: json!({}),
        pin: None,
        providers: json!([]),
    };
    except(limits.read(this).await)?.ok();
    let named = json!({
        "source": Object::argument("source"), "session_key": Object::argument("session_key"),
        "user_config": limits.settings,
    });
    let find = this.part_of_named("_resolve_session_agent_runtime", (), named);
    let found = find.await?;
    let model: Value = found.value(0).await?;
    let provider = must(found.item(1).await?)?;
    let get = async |name: &str| provider.call::<Value>("get", [name]).await;
    let or_empty = |value: Value| Some(value).filter(is_true).unwrap_or_else(|| "".into());
    let address = or_empty(get("base_url").await?);
    let own = |name| field(&limits.model, name).cloned().unwrap_or_default();
    let normal = if is_dictionary(&limits.model) {
        Some(own("default"))
            .filter(is_true)
            .unwrap_or_else(|| own("model"))
    } else {
        limits.model.clone()
    };
    if model != normal {
        limits.pin = None;
    }
    if limits.pin.is_some() {
        let ask = gateway.name("hermes_cli.route_identity:should_clear_context_pin_async");
        let work = async {
            let addresses = (own("base_url"), &address);
            let providers = (own("provider"), get("provider").await?);
            let args = json!([
                null,
                null,
                addresses.0,
                addresses.1,
                providers.0,
                providers.1
            ]);
            ask.call("", args).await
        };
        if !matches!(except(work.await)?, Ok(Truth(false))) {
            limits.pin = None;
        }
    }
    let has_providers = match &limits.providers {
        Value::Array(providers) => !providers.is_empty(),
        providers => {
            let args = [providers];
            this.function("builtins:bool", args).await?
        }
    };
    if has_providers && is_true(&address) {
        let find = gateway.name("hermes_cli.config:get_custom_provider_context_length");
        let named = json!({
            "model": model, "base_url": address, "custom_providers": limits.providers,
        });
        if let Ok(own) = except(find.call_named::<Value>("", (), named).await)?
            && is_true(&own)
        {
            limits.pin = whole_number(&own);
        }
    }
    let named = json!({
        "base_url": address, "api_key": or_empty(get("api_key").await?), "config_context_length": limits.pin,
        "provider": or_empty(get("provider").await?), "custom_providers": limits.providers,
    });
    gateway.name(LENGTH).call_named("", [model], named).await
}

/// A text with its refusal, which is `None` when the text can go to the model.
fn with_refusal(text: impl Into<Value>, refusal: Option<String>) -> Value {
    let items = (text.into(), refusal);
    json!(Tuple { items })
}

fn warn(error: &HermesError) {
    let error = error.text();
    tracing::warn!("@ context reference expansion failed: {error}");
}

/// Puts the content of each reference into the text. After a mistake the text stays as the person wrote it.
async fn expand(near: &Live<'_>, given: Value, mut how: Value, has_plugins: bool) -> Done<Value> {
    if !has_plugins {
        how["plugins"] = false.into();
    }
    let find = near.other("agent.context_references:preprocess_context_references_async");
    let work = find.part_of_named("", [&given], how);
    let result = match except(work.await)? {
        Ok(result) => result,
        Err(error) => {
            warn(&error);
            return Ok(with_refusal(given, None));
        }
    };
    if flag(&result, "blocked").await? {
        let reasons: Vec<String> = result.field("warnings").await?;
        let mut reasons = reasons.join("\n");
        if reasons.is_empty() {
            let key = "gateway.notify.context_injection_refused";
            reasons = near.function("agent.i18n:t", [key]).await?;
        }
        return Ok(with_refusal(given, Some(reasons)));
    }
    if !flag(&result, "expanded").await? {
        return Ok(with_refusal(given, None));
    }
    Ok(with_refusal(result.field::<Value>("message").await?, None))
}

/// The folder for the references. A conversation on this computer has its own one.
async fn folder(runner: &Live<'_>) -> Done<Value> {
    let source = runner.given("source");
    if let Some(policy) = runner.made_by(POLICY, (runner, source)).await? {
        return policy.field("cwd").await;
    }
    let home: String = runner.function("os.path:expanduser", ["~"]).await?;
    let args = ("TERMINAL_CWD", home);
    let read = "terminal_backends.terminal_scope:terminal_env";
    match runner.function(read, &args).await {
        Err(error) if is_a(runner, &error, &["builtins:ImportError"]).await? => {
            runner.function("os:environ.get", &args).await
        }
        folder => folder,
    }
}

/// The references of a message in a chat. A turn that must stay in its own profile gets no file of another one.
async fn expand_in_chat(runner: &Live<'_>, given: Value) -> Done<Value> {
    let source = runner.given("source");
    let shared = |name| runner.other(&format!("gateway.session_context_refs:{name}"));
    let work = async {
        let cwd: Value = shared("_inbound_cwd").call("", (runner, &source)).await?;
        let policy = runner.made_by(POLICY, (runner, &source)).await?;
        let Truth(is_confined) = runner.function(CONFINED, [policy]).await?;
        let own_home = if is_confined {
            runner
                .function("hermes_constants:get_hermes_home", ())
                .await?
        } else {
            Value::Null
        };
        let length = (&source, runner.given("session_key"));
        let length: Value = runner.call("_inbound_model_context_length", length).await?;
        Ok(json!({"cwd": cwd, "context_length": length, "own_home": own_home}))
    };
    match except(work.await)? {
        Ok(named) => {
            let expand = shared("expand_references");
            expand.call_named("", [given], named).await
        }
        Err(error) => {
            warn(&error);
            Ok(with_refusal(given, None))
        }
    }
}

/// The text of a message, and apart from it the content behind its references. `None` is a refused message.
async fn expand_words(runner: &Live<'_>, message: String) -> Done<Value> {
    let (event, source) = (runner.given("event"), runner.given("source"));
    let key = runner.given("session_key");
    let id: Value = event.field("message_id").await?;
    let turn = runner.other("gateway.session_cli_turn:cli_turn");
    let turn = turn.part_of("", [&id]).await?;
    let for_model: Option<String> = turn.call("get", ["api_text"]).await?;
    let written: Option<String> = event.field("text").await?;
    let written = written.unwrap_or_default();
    let target = for_model.as_ref().unwrap_or(&written);
    let both = |message: String, more: &str| {
        json!(Tuple {
            items: (message, more)
        })
    };
    if !target.contains('@') {
        return Ok(both(message, ""));
    }
    let expanded: Value = if member(&source, "platform").await? == "local" {
        let expand = runner.other("gateway.session_context_refs:inbound_references");
        let found = expand.part_of("", (runner, &source, &key, target)).await?;
        let refusal: Value = found.value(1).await?;
        if !refusal.is_null() {
            event.set("_gateway_turn_refusal", refusal).await?;
            return Ok(Value::Null);
        }
        found.value(0).await?
    } else {
        let expand = "_expand_inbound_context_references";
        runner.call(expand, (&source, &key, target)).await?
    };
    let Some(expanded) = expanded.as_str() else {
        return Ok(Value::Null);
    };
    if for_model.is_some() {
        let keep = runner.other("gateway.session_cli_turn:rebind_api_text");
        keep.call::<Value>("", (&id, expanded)).await?;
    }
    if expanded == target {
        return Ok(both(message, ""));
    }
    let show = async |words: &str| {
        let find = "agent.context_references:parse_context_references";
        let found = runner.made_by(find, [words]).await?;
        let show = "agent.context_references:render_reference_chips";
        runner.function::<String>(show, (words, found)).await
    };
    let shown = show(target).await?;
    let mut message = message;
    // The saved conversation has only the words of the person.
    if let Some(start) = message
        .strip_suffix(&written)
        .filter(|_| !written.is_empty())
    {
        let words = if for_model.is_some() {
            show(&written).await?
        } else {
            shown.clone()
        };
        message = format!("{start}{words}");
    }
    let shown = shown.trim_start_matches(crate::gateway::python::is_space);
    Ok(both(
        message,
        expanded.strip_prefix(shown).unwrap_or(expanded),
    ))
}

/// The references in the text of a worker. A `None` for the text means that the text stays as it is.
async fn expand_for_worker(owner: &Live<'_>, row: &Value) -> Done<Value> {
    let given = field(row, "payload").and_then(|payload| field(payload, "text"));
    let Some(given) = given.filter(|given| given.as_str().is_some_and(|given| given.contains('@')))
    else {
        return Ok(with_refusal(Value::Null, None));
    };
    let policy = owner.given("policy");
    let or_empty = |value: Option<Value>| value.filter(is_true).unwrap_or_else(|| "".into());
    let work = async {
        let find = owner.other("gateway.session_context_refs:_managed_own_home");
        let own_home: Value = find.call("", (owner, &policy)).await?;
        let settings = policy.part_of("config", [owner]).await?;
        let model: Value = settings.call("get", ["model"]).await?;
        let pin = field(&model, "context_length");
        let model: Option<Value> = policy.call("current_model", [owner]).await?;
        let named = json!({
            "base_url": or_empty(policy.field("base_url").await?), "api_key": "",
            "provider": or_empty(policy.field("provider").await?),
            "config_context_length": pin.and_then(whole_number),
        });
        let find = owner.other(LENGTH);
        let length: Value = find.call_named("", [or_empty(model)], named).await?;
        Ok((own_home, length))
    };
    let (own_home, length) = match except(work.await)? {
        Ok(found) => found,
        Err(error) => {
            warn(&error);
            return Ok(with_refusal(given.clone(), None));
        }
    };
    let Truth(is_bare) = policy.field("ignore_user_config").await?;
    let named = json!({
        "cwd": policy.child("cwd").await?, "context_length": length, "plugins": !is_bare, "own_home": own_home,
    });
    let expand = owner.other("gateway.session_context_refs:expand_references");
    expand.call_named("", [given], named).await
}

/// The home of a worker that must stay in its own profile. Nothing else says so early which profile it is.
async fn home_of_worker(owner: &Live<'_>) -> Done<Value> {
    let path: Value = owner.field("profile_id").await?;
    let path = HermesPath {
        path: text(owner, &path).await?.into(),
    };
    let scope = "agent.runtime_scope:scope_for_profile";
    let scope = owner.made_by(scope, [&path]).await?;
    let bind = owner.other("agent.runtime_scope:bind_state");
    let named = json!({"secrets": {}, "terminal": false});
    let ask = owner.function(CONFINED, [owner.given("policy")]);
    let Truth(is_confined) = bind.within_named("", [scope], named, ask).await?;
    Ok(if is_confined {
        json!(path)
    } else {
        Value::Null
    })
}
