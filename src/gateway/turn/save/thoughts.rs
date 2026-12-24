//! What the model thought, above its answer, and the small line with facts below it.

use serde_json::{Value, json};

use super::super::tools::{attributes, some};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        steps::member,
    },
    busy::values,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Set, is_true, members},
    },
};

const SAY: &str = "gateway.run_turn_persistence:t";
const SETTINGS: &str = "gateway.run:_load_gateway_config";
const APP: &str = "gateway.run:_platform_config_key";

/// More lines than this do not go into the chat.
const MOST_LINES: usize = 15;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_turn_persistence:_acp_launch", |call| async {
        let source = Live::argument(call, "source");
        let policy = "gateway.session_setting_commands:local_policy";
        let args = (Object::argument("runner"), &source);
        let policy = match source.made_by(policy, args).await {
            Ok(Some(policy)) => policy,
            Ok(None) => return Ok(false),
            Err(error) => {
                let refused = ["persistence.core.errors:AuthorityRefusal"];
                return if is_a(&source, &error, &refused).await? {
                    Ok(false)
                } else {
                    Err(error)
                };
            }
        };
        let [from] = attributes(&policy, ["source"]).await?;
        Ok(from == "acp")
    }),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_prepend_reasoning",
        |call, response: Value| async {
            let run = Live::argument(call, "self");
            let args = ["agent_result", "response", "source", "_intentional_silence"];
            let args = args.map(Object::argument);
            let block: Value = run.call("_hmwa_reasoning_block", args).await?;
            Ok(if is_true(&block) {
                format!("{}\n\n{}", str_of(&block), str_of(&response)).into()
            } else {
                response
            })
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._show_reasoning_for_source",
        |call| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let app = member(&source, "platform").await?;
            if app == "local" {
                let is_editor = run.other("gateway.run_turn_persistence:_acp_launch");
                if !is_editor.says("", (&run, &source)).await? {
                    return Ok(Value::from(false));
                }
            }
            let usual = run.is_on("_show_reasoning").await?;
            if let Ok(shows) = except(shows_thoughts(&run, &source, usual).await)? {
                return Ok(shows);
            }
            tracing::debug!("show_reasoning resolution failed; using the gateway default");
            Ok((app != "mattermost" && usual).into())
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_reasoning_block",
        |call, response: Value, _intentional_silence: Value| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let shows = run.says("_show_reasoning_for_source", [&source]).await?;
            if !shows || !is_true(&response) || is_true(&_intentional_silence) {
                return Ok(String::new());
            }
            let result = Live::argument(call, "agent_result");
            let thoughts: Value = result.call("get", ["last_reasoning"]).await?;
            match some(&thoughts) {
                Some(thoughts) => block(&run, &source, &str_of(thoughts)).await,
                None => Ok(String::new()),
            }
        }
    ),
    turn!(
        "gateway.run_turn_persistence:GatewayTurnPersistenceMixin._hmwa_runtime_footer_line",
        |call| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            let is_finite = "gateway.session_finite:finite_turn_required";
            if run.function::<Value>(is_finite, ()).await? == true {
                return Ok(Value::from(""));
            }
            let may_notify = run.other("gateway.run_turn_persistence:automatic_notices_allowed");
            if !may_notify.says("", [&source]).await? {
                return Ok("".into());
            }
            let result = Live::argument(call, "agent_result");
            match except(footer(&run, &source, &result).await)? {
                Ok(line) => Ok(line),
                Err(error) => {
                    tracing::debug!("runtime_footer build failed: {}", error.text());
                    Ok("".into())
                }
            }
        }
    ),
];

async fn shows_thoughts(run: &Live<'_>, source: &Live<'_>, usual: bool) -> Done<Value> {
    let platform = source.child("platform").await?;
    let settings = run.made_by(SETTINGS, ()).await?;
    let app: Value = run.function(APP, [&platform]).await?;
    let read = run.other("gateway.run:_resolve_gateway_display_bool");
    let strict = Set {
        items: vec![Object::name("gateway.config:Platform.MATTERMOST")],
        is_frozen: false,
    };
    let named = json!({
        "default": usual,
        "platform": platform,
        "require_platform_override_for": strict,
    });
    read.call_named("", (settings, app, "show_reasoning"), named)
        .await
}

/// The thoughts in the style of the app.
async fn block(run: &Live<'_>, source: &Live<'_>, thoughts: &str) -> Done<String> {
    let say = run.other(SAY);
    let mut shown = strip(thoughts).to_owned();
    let lines = python_lines(run, &shown).await?;
    if lines.len() > MOST_LINES {
        let named = json!({"count": lines.len() - MOST_LINES});
        let more: String = say
            .call_named("", ["gateway.reasoning.more_lines"], named)
            .await?;
        shown = lines[..MOST_LINES].join("\n") + &more;
    }
    let style = if let Ok(style) = except(style_of(run, source).await)? {
        style
    } else {
        tracing::debug!("reasoning_style resolution failed; using code");
        "code".into()
    };
    let quote: Value = run.call("_REASONING_QUOTE_STYLES.get", [style]).await?;
    if let Some([title, mark, empty]) = members(&quote).map(Vec::as_slice) {
        let title: String = say.call("", [title]).await?;
        let lines = python_lines(run, &shown).await?;
        let lines = lines.iter().map(|line| match line.as_str() {
            "" => str_of(empty),
            line => str_of(mark) + line,
        });
        let lines = lines.collect::<Vec<_>>().join("\n");
        return Ok(format!("{title}\n{lines}"));
    }
    let escape = "gateway.stream_consumer_fences:escape_code_fences_for_display";
    let shown: String = run.function(escape, [shown]).await?;
    let named = json!({"reasoning": shown, "response": ""});
    let block: String = say
        .call_named("", ["gateway.reasoning.block"], named)
        .await?;
    let end = block.trim_end_matches(crate::gateway::python::is_space);
    Ok(end.to_owned())
}

/// `text.splitlines()`. Python ends a line at more letters than Rust does.
async fn python_lines(near: &Live<'_>, text: &str) -> Done<Vec<String>> {
    near.function("builtins:str.splitlines", [text]).await
}

async fn style_of(run: &Live<'_>, source: &Live<'_>) -> Done<Value> {
    let settings = run.made_by(SETTINGS, ()).await?;
    let platform = source.child("platform").await?;
    let app: Value = run.function(APP, [platform]).await?;
    let read = "gateway.display_config:resolve_display_setting";
    run.function(read, (settings, app, "reasoning_style", "code"))
        .await
}

async fn footer(run: &Live<'_>, source: &Live<'_>, result: &Live<'_>) -> Done<Value> {
    let keys = [
        "model",
        "last_prompt_tokens",
        "context_length",
        "requested_model",
        "served_model",
    ];
    let [model, tokens, length, wanted, served]: [Value; 5] = values(result, &keys).await?;
    let platform = source.child("platform").await?;
    let named = json!({
        "user_config": run.made_by(SETTINGS, ()).await?,
        "platform_key": run.function::<Value>(APP, [platform]).await?,
        "model": model,
        "context_tokens": some(&tokens).cloned().unwrap_or_else(|| 0.into()),
        "context_length": some(&length),
        "cwd": run.function::<Value>("gateway.run:_terminal_scope_cwd", [""]).await?,
        "turn_seconds": Object::argument("_turn_seconds"),
        "requested_model": wanted,
        "served_model": served,
    });
    let build = run.other("gateway.runtime_footer:build_footer_line");
    build.call_named("", (), named).await
}
