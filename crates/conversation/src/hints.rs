//! Notes that Hermes shows one time: `agent.onboarding`. A notice about old settings:
//! `hermes_cli.session_reset_retirement`.

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    loose::{dict, text},
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Tuple, is_true},
    },
    step::{Step, except},
};

pub(super) const RULES: &[Rule] = &[
    function!("agent.onboarding:busy_input_hint_gateway", |call| {
        let mode: String = call.get("mode")?;
        busy_hint(&near(&call), &mode).await
    }),
    plain!("agent.onboarding:tool_progress_hint_gateway", &[], || {
        PROGRESS_HINT
    }),
    plain!(
        "agent.onboarding:profile_build_mode",
        &[],
        |call, config: Value| {
            if offers_profile(&config) {
                "ask"
            } else {
                "off"
            }
        }
    ),
    function!("agent.onboarding:first_contact_turn_note", |call| {
        let is_first = is_true(&call.get("session_history_empty")?)
            && !is_true(&call.get("install_has_prior_sessions")?)
            && !is_true(&call.get("onboarding_run_active")?);
        let config: Value = call.get("config")?;
        first_note(&near(&call), is_first, &config).await
    }),
    function!("agent.onboarding:profile_build_directive", |call| {
        directive(&near(&call)).await
    }),
    plain!(
        "agent.onboarding:is_seen",
        &[],
        |call, config: Value, flag: String| { is_seen(&config, &flag) }
    ),
    function!("agent.onboarding:mark_seen", |call| {
        let flag: String = call.get("flag")?;
        mark_seen(&near(&call), &flag).await
    }),
    plain!(
        "hermes_cli.session_reset_retirement:retired_reset_policy",
        &[],
        |call, config: Value| { timed_reset(&config).map(|items| Tuple { items }) }
    ),
    function!(
        "hermes_cli.session_reset_retirement:reset_plugin_enabled",
        |call| { has_reset_plugin(&near(&call)).await }
    ),
    plain!(
        "hermes_cli.session_reset_retirement:format_notice",
        &[],
        |call, path: String, mode: String| {
            let more = if path == "session_reset" {
                ""
            } else {
                " (move the block to top-level session_reset first)"
            };
            format!(
                "{path}.mode: {mode} is no longer applied: gateway conversations reset only on /new or /reset. To keep \
             idle/daily resets, run `hermes plugins install {RESET_PLUGIN}`{more}."
            )
        }
    ),
];

const PROGRESS_HINT: &str = "💡 First-time tip — that tool took a while and I'm streaming every step. If the progress \
                             messages feel noisy, send `/verbose` to cycle modes (all → new → off). This notice won't \
                             appear again.";
const PROFILE_FLAG: &str = "profile_build_offered";
const RESET_PLUGIN: &str = "hermes-session-reset-policy";

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.onboarding:logger")
}

/// The hint for the first message that comes while the agent works.
async fn busy_hint(near: &Live<'_>, mode: &str) -> Step<String> {
    let hints: Map<String, Value> = near
        .other("agent.onboarding:_BUSY_INPUT_HINTS_GATEWAY")
        .field("")
        .await?;
    match hints.get(mode).and_then(Value::as_str) {
        Some(hint) => Ok(hint.to_owned()),
        None => {
            near.other("agent.onboarding:_BUSY_INPUT_HINT_GATEWAY_DEFAULT")
                .field("")
                .await
        }
    }
}

/// The part `onboarding` of the settings.
fn section<'a>(config: &'a Value, name: &str) -> &'a Value {
    &config["onboarding"][name]
}

fn offers_profile(config: &Value) -> bool {
    let mode = section(config, "profile_build").as_str();
    !mode.is_some_and(|mode| strip(mode).to_lowercase() == "off")
}

fn is_seen(config: &Value, flag: &str) -> bool {
    is_true(&section(config, "seen")[flag])
}

/// The note for the model before the very first message of a new installation.
async fn first_note(near: &Live<'_>, is_first: bool, config: &Value) -> Step<Option<String>> {
    if !is_first {
        return Ok(None);
    }
    if offers_profile(config) && !is_seen(config, PROFILE_FLAG) {
        let offer = async {
            let file = near.given("config_path");
            near.function::<bool>("agent.onboarding:mark_seen", (file, PROFILE_FLAG))
                .await?;
            near.function::<String>("agent.onboarding:profile_build_directive", ())
                .await
        };
        match except(offer.await)? {
            Ok(note) => return Ok(Some(strip(&note).to_owned())),
            Err(error) => {
                log(
                    near,
                    "first_contact_turn_note failed, using plain intro: %s",
                    &[],
                    &error,
                )
                .await?
            }
        }
    }
    near.other("agent.onboarding:PLAIN_INTRO_NOTE")
        .field("")
        .await
        .map(Some)
}

async fn directive(near: &Live<'_>) -> Step<String> {
    let first: String = near
        .other("agent.onboarding:TASK_FIRST_CLAUSE")
        .field("")
        .await?;
    Ok(format!(
        "\n\n[System note: This is the user's very first message ever. {first}What this note asks: after a \
         one-sentence introduction (mention /help shows commands), OFFER — do not assume — to build a short profile of \
         them so you can be more useful, and explain they can decline or do it later. If and ONLY IF they accept:\n  \
         1. Ask for whatever they're comfortable sharing (name, what they do, how they like you to work). Volunteered \
         facts come first.\n  2. Before ANY external lookup, say what you intend to look up and get explicit consent \
         for that step. Never read their connected accounts (email, calendar, etc.) silently — ask each time.\n  3. \
         With consent, you may use web_search to confirm public details (e.g. employer, public profiles) from the \
         data points they gave.\n  4. Save each confirmed, durable fact with the memory tool using target=\"user\" — \
         keep entries compact and high-signal.\nIf they decline at any point, stop immediately and continue normally. \
         Keep the whole exchange light and conversational, not an interrogation.]"
    ))
}

async fn log(near: &Live<'_>, text: &str, args: &[&str], error: &HermesError) -> Step<()> {
    let mut line = vec![text.to_owned()];
    line.extend(args.iter().map(|arg| (*arg).to_owned()));
    line.push(error.text());
    near.call("debug", line).await
}

/// Writes into the settings that a person has seen a hint. `false` is for each error.
async fn mark_seen(near: &Live<'_>, flag: &str) -> Step<bool> {
    let file = near.given("config_path");
    let work = async {
        let config: Value = near
            .function("hermes_cli.config:read_user_config_raw", [&file])
            .await?;
        let mut config = dict(&config).cloned().unwrap_or_default();
        let part = |value: Option<&Value>| value.and_then(dict).cloned().unwrap_or_default();
        let mut hints = part(config.get("onboarding"));
        let mut seen = part(hints.get("seen"));
        if seen.get(flag) == Some(&json!(true)) {
            return Ok(());
        }
        seen.insert(flag.to_owned(), true.into());
        hints.insert("seen".to_owned(), seen.into());
        config.insert("onboarding".to_owned(), hints.into());
        near.function::<Value>("hermes_cli.config:atomic_config_write", (&file, config))
            .await
            .map(drop)
    };
    match except(work.await)? {
        Ok(()) => Ok(true),
        Err(error) => {
            log(
                near,
                "onboarding: failed to mark flag %s: %s",
                &[flag],
                &error,
            )
            .await?;
            Ok(false)
        }
    }
}

/// The place and the word of a setting that ends a chat after some time. The gateway no longer does this.
fn timed_reset(config: &Value) -> Option<(&'static str, String)> {
    let places = [
        ("session_reset", &config["session_reset"]),
        ("gateway.session_reset", &config["gateway"]["session_reset"]),
    ];
    places.into_iter().find_map(|(path, block)| {
        let mode = strip(&text(&block["mode"])).to_lowercase();
        matches!(mode.as_str(), "idle" | "daily" | "both").then_some((path, mode))
    })
}

async fn has_reset_plugin(near: &Live<'_>) -> Step<bool> {
    near.function::<Value>("hermes_cli.plugins:discover_plugins", ())
        .await?;
    let plugins = near
        .other("hermes_cli.plugins:get_plugin_manager")
        .part_of("", ())
        .await?;
    let plugins: Vec<Value> = plugins.call("list_plugins", ()).await?;
    Ok(plugins
        .iter()
        .any(|plugin| plugin["name"] == RESET_PLUGIN && is_true(&plugin["enabled"])))
}
