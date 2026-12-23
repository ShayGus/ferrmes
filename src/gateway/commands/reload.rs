//! `/reload mcp` and `/reload skills`: the agent sees new tools and new skills without a restart.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    command::Place,
    loose::text,
    step::{Step, except},
};
use crate::gateway::{
    python::{strip, words},
    rules::{Rule, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_reload_command",
        reload
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_reload_mcp_command",
        reload_mcp
    ),
    function!(ON_CONFIRM, |call| {
        let place = Place::of_event(&call).await?;
        let choice: String = call.get("choice")?;
        confirmed(&place, &choice).await
    })
    .in_step(),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_reload_skills_command",
        reload_skills
    ),
];

/// The function that gets the answer of the person.
const ON_CONFIRM: &str = "gateway.slash_commands:GatewaySlashCommandsMixin._handle_reload_mcp_command.<locals>._on_confirm";

async fn reload(place: &Place<'_>) -> Step<Value> {
    let args = place.args().await?;
    let what = words(&args).next().unwrap_or_default().to_lowercase();
    let method = match what.as_str() {
        "mcp" => "_handle_reload_mcp_command",
        "skills" => "_handle_reload_skills_command",
        _ => {
            let usage = place.text("commands.reload_usage", json!({}));
            return Ok(usage.await?.into());
        }
    };
    place.ask(method, [place.event()]).await
}

/// Connects the servers with tools again. The next message then costs more, because the model must read the whole chat
/// again. So the person must say yes first, with a button or as in `/reload mcp now`.
async fn reload_mcp(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let key = place.chat_key().await?;
    let args = place.args().await?;
    let first = words(&args).next().unwrap_or_default();
    let typed = strip(&args[first.len()..]);
    let choice: Option<String> = place
        .function(
            "approval.slash_confirm:mcp_reload_choice",
            [json!({"answer": typed})],
        )
        .await?;
    if let Some(choice) = choice {
        // An older question must go, or its button does the work a second time.
        let old: Option<serde_json::Map<String, Value>> = place
            .function("approval.slash_confirm:get_pending", [&key])
            .await?;
        if let Some(old) = old
            && old.get("command").is_some_and(|name| name == "reload mcp")
        {
            gateway
                .other("approval.slash_confirm:clear")
                .call_named::<Value>("", [&key], json!({"confirm_id": old.get("confirm_id")}))
                .await?;
        }
        return confirmed(place, &choice).await;
    }
    // The file is read again, because the person can have switched off the question a moment ago.
    let settings = gateway.make("_read_user_config", ()).await?;
    let question = gateway.other("approval.slash_confirm:MCP_RELOAD_GATE");
    let must_ask: Value = place
        .function("approval.slash_confirm:gate_on", (settings, question))
        .await?;
    if !is_true(&must_ask) {
        return place.ask("_execute_mcp_reload", [place.event()]).await;
    }
    let known = json!({"self": gateway, "event": place.event(), "session_key": key});
    let named = json!({
        "event": place.event(), "command": "reload mcp", "title": "/reload mcp",
        "message": place.text("gateway.reload_mcp.confirm_prompt", json!({})).await?,
        "handler": gateway.callback(ON_CONFIRM, known, &["choice"]).await?,
    });
    gateway
        .call_named("_request_slash_confirm", (), named)
        .await
}

/// Does what the person chose: once, always, or not at all.
async fn confirmed(place: &Place<'_>, choice: &str) -> Step<Value> {
    if choice == "cancel" {
        let text = place.text("gateway.reload_mcp.cancelled", json!({}));
        return Ok(text.await?.into());
    }
    let done: Value = place.ask("_execute_mcp_reload", [place.event()]).await?;
    // "Always" switches the question off, but only after the work is done.
    let saved = place
        .gateway
        .other("approval.slash_confirm:mcp_reload_opt_out")
        .part_of("", [choice])
        .await?;
    if is_true(&saved.value(0).await?) {
        let key = text(&place.chat_key().await?);
        tracing::info!("User opted out of /reload mcp confirmation (session={key})");
    }
    let line: Value = saved.value(1).await?;
    if !is_true(&line) {
        return Ok(done);
    }
    let done = if done.is_null() {
        "None".to_owned()
    } else {
        text(&done)
    };
    Ok(format!("{done}\n\n{}", text(&line)).into())
}

/// Looks for new and deleted skills. The agent hears of them with the next message.
async fn reload_skills(place: &Place<'_>) -> Step<String> {
    match except(find_skills(place).await)? {
        Ok(answer) => Ok(answer),
        Err(error) => {
            tracing::warn!("Skills reload failed: {}", error.text());
            let values = json!({"error": error});
            place.text("gateway.reload_skills.failed", values).await
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Skills {
    added: Vec<Skill>,
    removed: Vec<Skill>,
    total: Value,
}

#[derive(Deserialize)]
struct Skill {
    #[serde(default)]
    name: Value,
    #[serde(default)]
    description: Value,
}

async fn find_skills(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let find = gateway.other("agent.skill_commands:reload_skills");
    let Skills {
        added,
        removed,
        total,
    } = place.ask("_run_in_executor_with_context", [find]).await?;
    let total = if total.is_null() { json!(0) } else { total };
    refresh_apps(place).await?;
    let mut lines = vec![
        place
            .text("gateway.reload_skills.header", json!({}))
            .await?,
    ];
    let total = place
        .text("gateway.reload_skills.total", json!({"count": total}))
        .await?;
    if added.is_empty() && removed.is_empty() {
        let none = place.text("gateway.reload_skills.no_new", json!({}));
        lines.extend([none.await?, total]);
        return Ok(lines.join("\n"));
    }
    // The model gets the list in the same form as the list of all skills at the start.
    let mut note = vec!["[USER INITIATED SKILLS RELOAD:".to_owned()];
    for (key, title, skills) in [
        ("gateway.reload_skills.added_header", "Added Skills:", added),
        (
            "gateway.reload_skills.removed_header",
            "Removed Skills:",
            removed,
        ),
    ] {
        if skills.is_empty() {
            continue;
        }
        lines.push(place.text(key, json!({})).await?);
        note.extend([String::new(), title.to_owned()]);
        for Skill { name, description } in skills {
            let name = if name.is_null() { json!("") } else { name };
            let (key, values) = if is_true(&description) {
                let values = json!({"name": name, "desc": description});
                ("gateway.reload_skills.item_with_desc", values)
            } else {
                ("gateway.reload_skills.item_no_desc", json!({"name": name}))
            };
            let line = place.text(key, values).await?;
            lines.push(line.clone());
            note.push(line);
        }
    }
    lines.push(total);
    note.extend([
        String::new(),
        "Use skills_list to see the updated catalog.]".to_owned(),
    ]);
    let key = place.chat_key().await?;
    if gateway
        .child("_pending_skills_reload_notes")
        .await?
        .is_none()
    {
        gateway
            .set("_pending_skills_reload_notes", json!({}))
            .await?;
    }
    if is_true(&key) {
        let args = (key, note.join("\n"));
        let method = "_pending_skills_reload_notes.__setitem__";
        place.ask::<Value>(method, args).await?;
    }
    Ok(lines.join("\n"))
}

/// Some apps show the skills in a menu of their own, such as Discord.
async fn refresh_apps(place: &Place<'_>) -> Step<()> {
    let apps = place.gateway.part_of("adapters.values", ()).await?;
    let apps = apps.other("builtins:list").part_of("", [apps]).await?;
    for index in 0..apps.length().await? {
        let Some(app) = apps.item(index).await? else {
            continue;
        };
        let Some(refresh) = app.child("refresh_skill_group").await? else {
            continue;
        };
        if !app.function("builtins:callable", [&refresh]).await? {
            continue;
        }
        if let Err(error) = except(refresh.make("", ()).await)? {
            let name: Value = app.known_field("name").await?.unwrap_or_else(|| json!(app));
            let name: String = app.function("builtins:str", [name]).await?;
            let error = error.text();
            tracing::warn!("Adapter {name} refresh_skill_group raised: {error}");
        }
    }
    Ok(())
}
