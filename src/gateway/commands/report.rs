//! The commands that only tell something: `/help`, `/whoami`, `/profile`, `/version`, `/bundles` and `/platforms`.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    command::{Place, execute},
    loose::{Items, Pairs, truth},
    step::{Step, except},
};
use crate::gateway::{
    python::{strip, words},
    rules::{
        Rule,
        live::Live,
        values::{Member, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_help_command",
        help
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_whoami_command",
        whoami
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_profile_command",
        profile
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_version_command",
        version
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_bundles_command",
        bundles
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_platform_command",
        platforms
    ),
];

/// The commands, or with `/help 2` a page of the full list. The full list needs a right of its own.
async fn help(place: &Place<'_>) -> Step<Value> {
    let args = place.args().await?;
    let is_page = !args.is_empty() && args.chars().all(char::is_numeric);
    let is_paged = is_page && {
        let refused: Value = place
            .ask("_check_slash_access", (&place.source, "help-pages"))
            .await?;
        !is_true(&refused)
    };
    // The messages of Telegram are shorter.
    let size = if place.from.app() == "telegram" {
        15
    } else {
        20
    };
    let mut options = json!({"page_size": size});
    if let Some(commands) = known_commands(place).await? {
        options["allowed_commands"] = commands;
    }
    let args = if is_paged { args.as_str() } else { "" };
    let named = json!({"args": args, "options": options});
    let help = execute(&place.gateway, "help", named).await?;
    let text: Value = help.field("text").await?;
    // Telegram knows some commands only by another name.
    let change = "gateway.run:_telegramize_command_mentions";
    place.function(change, (text, &place.from.platform)).await
}

/// The commands that this person can use. `None` means all of them.
async fn known_commands(place: &Place<'_>) -> Step<Option<Value>> {
    let policy = place.policy().await?;
    let is_limited: Value = policy.field("enabled").await?;
    if !is_true(&is_limited) || policy.call("is_admin", [&place.from.user_id]).await? {
        return Ok(None);
    }
    let more: Items<String> = policy.field("user_runnable_commands").await?;
    let mut commands = vec!["help".to_owned(), "whoami".to_owned()];
    commands.extend(more.into_vec());
    Ok(Some(json!({"$set": commands})))
}

/// Who the person is here, and which commands they can use.
async fn whoami(place: &Place<'_>) -> Step<String> {
    let policy = place.policy().await?;
    let source = &place.from;
    let known = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let kind = known(&source.chat_type).unwrap_or_else(|| "dm".to_owned());
    let scope = if ["dm", "direct", "private"].contains(&kind.to_lowercase().as_str()) {
        "gateway.whoami.scope_dm"
    } else {
        "gateway.whoami.scope_group"
    };
    let user = known(&source.user_id).unwrap_or_else(|| "?".to_owned());
    let values = json!({
        "platform": source.platform.as_ref().map_or("?", |app| &app.value),
        "scope": place.text(scope, json!({})).await?, "user_id": user,
    });
    let head = place.text("gateway.whoami.header", values).await?;
    let rights = if !is_true(&policy.field("enabled").await?) {
        place
            .text("gateway.whoami.tier_unrestricted", json!({}))
            .await?
    } else if policy.call("is_admin", [&user]).await? {
        place.text("gateway.whoami.tier_admin", json!({})).await?
    } else {
        let more: Items<String> = policy.field("user_runnable_commands").await?;
        let mut more = more.into_vec();
        more.sort();
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        for name in ["help".to_owned(), "whoami".to_owned()]
            .into_iter()
            .chain(more)
        {
            if seen.insert(name.clone()) {
                let show = "gateway.slash_access:display_command";
                names.push(place.function::<String>(show, [name]).await?);
            }
        }
        let values = json!({"commands": names.join(", ")});
        place.text("gateway.whoami.tier_user", values).await?
    };
    Ok(head + &rights)
}

/// The profile that answers in this chat, and its home. One gateway can have many profiles.
async fn profile(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let has_many = match gateway.child("config").await? {
        Some(settings) => settings.known_field("multiplex_profiles").await?,
        None => None,
    };
    let (mut name, mut home) = ("", Value::from(""));
    if has_many.as_ref().is_some_and(is_true) {
        name = strip(place.from.profile.as_deref().unwrap_or_default());
        let show = || place.function::<Value>("hermes_constants:display_hermes_home", ());
        let find = async {
            let home: Value = place
                .ask("_resolve_profile_home_for_source", [&place.source])
                .await?;
            gateway
                .other("gateway.run:_profile_runtime_scope")
                .within("", [home], show())
                .await
        };
        home = match except(find.await)? {
            Ok(home) => home,
            Err(_) => show().await?,
        };
    }
    let options = json!({"options": {"profile_name": name, "home_display": home}});
    let reply = execute(gateway, "profile", options).await?;
    let data = reply.part("data").await?;
    let line = async |key, name: &str| {
        let value: Value = data.call("__getitem__", [name]).await?;
        place.text(key, json!({name: value})).await
    };
    let first = line("gateway.profile.header", "profile").await?;
    Ok(first + "\n" + &line("gateway.profile.home", "home").await?)
}

async fn version(place: &Place<'_>) -> Step<Value> {
    let reply = execute(&place.gateway, "version", json!({})).await?;
    reply.field("text").await
}

/// The bundles of skills. A bundle starts with its own command, and not with this one.
async fn bundles(place: &Place<'_>) -> Step<Value> {
    #[derive(Deserialize)]
    struct Data {
        error: Option<Value>,
        #[serde(default)]
        bundles: Vec<Bundle>,
        dir: Option<Value>,
    }
    #[derive(Deserialize)]
    struct Bundle {
        slug: Value,
        #[serde(default)]
        skills: Vec<Value>,
        #[serde(default)]
        description: Value,
    }
    let reply = execute(&place.gateway, "bundles", json!({})).await?;
    let data: Data = reply.field("data").await?;
    if let Some(error) = data.error {
        tracing::warn!(
            "Bundles command unavailable: {}",
            super::loose::text(&error)
        );
        return reply.field("text").await;
    }
    if data.bundles.is_empty() {
        let values = json!({"dir": data.dir});
        return Ok(place.text("gateway.bundles.none", values).await?.into());
    }
    let values = json!({"count": data.bundles.len()});
    let mut lines = vec![
        place.text("gateway.bundles.header", values).await?,
        String::new(),
    ];
    for bundle in data.bundles {
        let count = bundle.skills.len();
        let about = if is_true(&bundle.description) {
            bundle.description
        } else {
            let values = json!({"count": count});
            let key = "gateway.bundles.default_desc";
            place.text(key, values).await?.into()
        };
        let values = json!({"slug": bundle.slug, "desc": about, "count": count});
        lines.push(place.text("gateway.bundles.item", values).await?);
        for skill in &bundle.skills {
            lines.push(format!("    · {}", super::loose::text(skill)));
        }
    }
    lines.push(String::new());
    let hint = place.text("gateway.bundles.invoke_hint", json!({}));
    lines.push(hint.await?);
    Ok(lines.join("\n").into())
}

/// A chat app that does not work now.
#[derive(Deserialize)]
struct Failed {
    #[serde(default, deserialize_with = "truth")]
    paused: bool,
    #[serde(default)]
    pause_reason: Value,
    #[serde(default = "zero")]
    attempts: Value,
}

fn zero() -> Value {
    0.into()
}

/// Shows which chat apps work, and stops or starts the attempts to connect a broken one.
async fn platforms(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let args: Option<String> = place.event().known_field("content").await?;
    let args = args.unwrap_or_default();
    let mut args = words(&args).peekable();
    let is_name = |word: &&str| {
        let word = word.to_lowercase();
        word.trim_start_matches('/').starts_with("platform")
    };
    args.next_if(is_name);
    let action = args.next().unwrap_or("list").to_lowercase();
    let wanted = args.next().unwrap_or_default().to_lowercase();
    let failed: Option<Pairs<Member<String>, Failed>> =
        gateway.known_field("_failed_platforms").await?;
    let failed = failed.map_or_default(Pairs::into_vec);
    if action == "list" {
        return list_platforms(place, &failed).await;
    }
    if action != "pause" && action != "resume" {
        return place.text("gateway.platform.usage", json!({})).await;
    }
    if wanted.is_empty() {
        let values = json!({"action": action});
        return place.text("gateway.platform.usage_action", values).await;
    }
    let all = gateway
        .other("gateway.config:Platform.__members__")
        .part_of("values", ())
        .await?;
    let all: Vec<Member<String>> = place.function("builtins:list", [all]).await?;
    let found = all
        .into_iter()
        .find(|app| app.value.to_lowercase() == wanted);
    let Some(app) = found else {
        let values = json!({"name": wanted});
        return place.text("gateway.platform.unknown", values).await;
    };
    let state = failed.iter().find(|(name, _)| *name == app);
    let state = state.map(|(_, state)| state.paused);
    let key = match (action.as_str(), state) {
        ("pause", None) => "gateway.platform.not_queued_pause",
        ("pause", Some(true)) => "gateway.platform.already_paused",
        ("pause", Some(false)) => {
            let reason = place.text("gateway.platform.reason_manual", json!({}));
            let named = json!({"reason": reason.await?});
            gateway
                .call_named::<Value>("_pause_failed_platform", [&app], named)
                .await?;
            "gateway.platform.paused"
        }
        (_, None) => "gateway.platform.not_queued_resume",
        (_, Some(false)) => "gateway.platform.already_retrying",
        (_, Some(true)) => {
            place
                .ask::<Value>("_resume_paused_platform", [&app])
                .await?;
            "gateway.platform.resumed"
        }
    };
    place.text(key, json!({"name": app.value})).await
}

async fn list_platforms(place: &Place<'_>, failed: &[(Member<String>, Failed)]) -> Step<String> {
    let apps: Live<'_> = place.gateway.part("adapters").await?;
    let apps: Vec<Member<String>> = place.function("builtins:list", [apps]).await?;
    let mut apps: Vec<_> = apps.into_iter().map(|app| app.value).collect();
    apps.sort();
    let apps = if apps.is_empty() {
        place.text("gateway.shared.none_marker", json!({})).await?
    } else {
        apps.join(", ")
    };
    let mut lines = vec![
        place.text("gateway.platform.header", json!({})).await?,
        place
            .text("gateway.platform.connected", json!({"platforms": apps}))
            .await?,
    ];
    for (app, state) in failed {
        let name = &app.value;
        lines.push(if state.paused {
            let reason = if is_true(&state.pause_reason) {
                state.pause_reason.clone()
            } else {
                let key = "gateway.platform.reason_default";
                place.text(key, json!({})).await?.into()
            };
            let values = json!({"name": name, "reason": reason});
            place.text("gateway.platform.item_paused", values).await?
        } else {
            let values = json!({"name": name, "attempts": state.attempts});
            place.text("gateway.platform.item_retrying", values).await?
        });
    }
    if failed.is_empty() {
        lines.push(
            place
                .text("gateway.platform.none_failed", json!({}))
                .await?,
        );
    }
    Ok(lines.join("\n"))
}
