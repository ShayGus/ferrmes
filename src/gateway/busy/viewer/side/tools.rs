//! The tools and the skills of a chat, and a new look at the MCP servers of its profile.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use super::{
    Opened, check, file::refused_with, in_profile, in_thread, is_local, opened, own, policy_of,
};
use crate::gateway::{
    busy::{Step, partial},
    commands::step::refusal,
    delivery::objects::shown,
    python::is_true,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, Plain, Tuple},
    },
};

const BUILD: &str = "gateway.session_ancillary:show_tools.<locals>.build";
const RESCAN: &str = "gateway.session_ancillary:reload_skills.<locals>.rescan";
const DECIDE: &str = "gateway.session_ancillary:reload_mcp.<locals>.decide";
const RECONCILE: &str = "gateway.session_ancillary:reload_mcp.<locals>.reconcile";
const SETTLE: &str = "gateway.session_ancillary:reload_mcp.<locals>.settle";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ancillary:show_tools",
        |call, params: Plain| async {
            check(&params.0, &["session_id", "profile"], &[])?;
            let connection = Live::argument(call, "connection");
            let chat = opened(&connection, "session:read").await?;
            let known = json!({
                "authority": chat.owner, "policy": policy_of(&chat).await?,
                "agent": chat.owner.make("agent", [&chat.near]).await?,
            });
            in_thread(&connection, BUILD, known).await
        }
    ),
    inner!(BUILD, |call| async {
        let owner = Live::argument(call, "authority");
        let work = async { sections(call, &owner).await };
        owner
            .other("gateway.session_authorities:owner_scope")
            .within("", [&owner], work)
            .await
    }),
    flow!(
        "gateway.session_ancillary:reload_skills",
        |call, params: Plain| async {
            check(&params.0, &["session_id", "profile"], &[])?;
            let connection = Live::argument(call, "connection");
            let chat = opened(&connection, "session:control").await?;
            let known = json!({"authority": chat.owner, "policy": policy_of(&chat).await?});
            let result = in_thread(&connection, RESCAN, known).await?;
            let Plain(result) = match result {
                Some(result) => result.field("").await?,
                None => Plain::default(),
            };
            let lines = lines_of(&result);
            Ok(json!({"output": lines.join("\n"), "result": Plain(result)}))
        }
    ),
    inner!(RESCAN, |call| async {
        let owner = Live::argument(call, "authority");
        let policy = owner.other("gateway.session_policy:policy_scope");
        let work = async {
            owner
                .made_by("agent.skill_commands:reload_skills", ())
                .await
        };
        let named = json!({"authority": owner});
        let work = policy.within_named("", [owner.given("policy")], named, work);
        owner
            .other("gateway.session_authorities:owner_scope")
            .within("", [&owner], work)
            .await
    }),
    flow!(
        "gateway.session_ancillary:reload_mcp",
        |call, params: Plain| async { reload_mcp(call, &params.0).await }
    ),
    inner!(DECIDE, |call| async {
        let params = Live::argument(call, "params");
        let choice = params
            .made_by("approval.slash_confirm:mcp_reload_choice", [&params])
            .await?;
        let refusal = "approval.slash_confirm:mcp_reload_refusal";
        let refusal = params.made_by(refusal, [&choice]).await?;
        Ok(Tuple {
            items: (choice, refusal),
        })
    }),
    inner!(RECONCILE, |call, by_person: bool| async {
        let near = Live::name(call, "tools.mcp.manager:reconcile_mcp_servers_with_config");
        let manager = |name: &str| near.other(&format!("tools.mcp.manager:{name}"));
        let work = async {
            if by_person {
                // Only a person ends the wait between two tries. The program that watches the config does not.
                manager("retry_mcp_connections_now")
                    .call::<Value>("", ())
                    .await?;
            }
            let result = near.make("", ()).await?;
            if by_person {
                let wake = "tools.mcp.runtime:wake_disconnected_mcp_servers";
                near.function::<Value>(wake, ()).await?;
            }
            let end = manager("mcp_reload_outcome").part_of("", ()).await?;
            Ok(Tuple {
                items: (result, end.item(0).await?, end.item(1).await?),
            })
        };
        near.other("tools.mcp.auth:suppress_interactive_oauth")
            .within("", (), work)
            .await
    }),
    inner!(SETTLE, |call, is_ready: bool| async {
        let near = Live::argument(call, "failed");
        let opted = "approval.slash_confirm:mcp_reload_opt_out";
        let opted = near
            .other(opted)
            .part_of("", [near.given("consent")])
            .await?;
        let is_off: Value = opted.value(0).await?;
        let line = if is_true(&is_off) {
            Some(json!(""))
        } else {
            opted.item(1).await?.map(|line| json!(line))
        };
        let notes = "tools.mcp.manager:mcp_reload_notes";
        let notes: Items<String> = near.function(notes, (is_ready, &near, line)).await?;
        Ok(Tuple {
            items: (is_off, notes.0),
        })
    }),
    flow!("gateway.session_ancillary:_held_mcp_rev", |call| async {
        let connection = Live::argument(call, "connection");
        let Some(chat) = chat_or_none(&connection).await? else {
            return Ok(json!(""));
        };
        let known = (
            chat.owner.part("runner").await?,
            chat.live.child("source").await?,
        );
        let policy = chat
            .owner
            .made_by("gateway.session_policy:policy_for_source", known)
            .await?;
        let home: String = chat.owner.field("profile_id").await?;
        let known = (
            own(&connection, "_in_profile_scope"),
            HermesPath { path: home.into() },
            own(&connection, "_mcp_revision"),
            policy,
        );
        own(&connection, "asyncio.to_thread").call("", known).await
    }),
    flow!("gateway.session_ancillary:_mcp_revision", |call| async {
        let near = Live::name(call, "hermes_cli.config:load_config");
        let config = near.make("", ()).await?;
        let revision = "gateway.session_config:mcp_revision";
        near.made_by(revision, (near.given("policy"), config)).await
    }),
    flow!(
        "gateway.session_ancillary:_in_profile_scope",
        |call| async {
            let work = Live::argument(call, "fn");
            let args = work.given("args");
            let mut all = vec![json!(work)];
            for index in 0..args.length().await? {
                all.push(json!(args.item(index).await?));
            }
            let run = async { partial(&work, all, json!({})).await?.later("", ()).await };
            in_profile(&work, work.given("home"), run).await
        }
    )
    .keeps(&["args"]),
    flow!(
        "gateway.session_ancillary:_session_servers",
        |call, sid: Value| async {
            let owner = Live::argument(call, "authority");
            let store = owner.other("gateway.session_persistence:authority_persistence");
            let receipt = store
                .part_of("", [&owner])
                .await?
                .part_of("bindings.receipt", [sid])
                .await?;
            let policy = owner.other("gateway.session_policy:restore_policy");
            let policy = policy.part_of("", [receipt.child("policy").await?]).await?;
            let list = async |of: &Live<'_>| {
                owner
                    .function::<HashSet<String>>("builtins:list", [of])
                    .await
            };
            let config = owner
                .other("json:loads")
                .part_of("", [policy.child("config_json").await?])
                .await?;
            let on = owner
                .other("tools.toolsets:enabled_mcp_server_names")
                .part_of("", [config])
                .await?;
            let (on, tools) = (
                list(&on).await?,
                list(&policy.part("toolsets").await?).await?,
            );
            let ready = list(&owner.given("ready")).await?;
            let mut names: Vec<_> = tools
                .into_iter()
                .filter(|name| on.contains(name) && ready.contains(name))
                .collect();
            names.sort_unstable();
            Ok(names)
        }
    )
    .keeps(&["ready"]),
    flow!(
        "gateway.session_ancillary:_commit_session_mcp",
        |call| async {
            let connection = Live::argument(call, "connection");
            let Some(chat) = chat_or_none(&connection).await? else {
                return Ok(None);
            };
            if !is_local(&chat.live).await? {
                return Ok(None);
            }
            let known = (
                &connection,
                &chat.near,
                connection.given("params"),
                "session:control",
            );
            own(&connection, "authorize")
                .call::<Value>("", known)
                .await?;
            let commit = connection.other("gateway.session_policy_refresh:commit_refresh");
            let done = commit
                .make_named("", (&chat.owner, &chat.near), json!({"mcp_only": true}))
                .await;
            match done {
                Ok(done) => {
                    let is_new = match done {
                        Some(done) => done.is_true().await?,
                        None => false,
                    };
                    Ok(Some(if is_new { "applied" } else { "unchanged" }))
                }
                Err(error) => {
                    let reason = shown(error.field("reason"));
                    let waits = ["session_busy", "unknown_execution", "revision_conflict"];
                    if waits.contains(&reason.as_str()) {
                        Ok(Some("busy"))
                    } else {
                        Err(error)
                    }
                }
            }
        }
    ),
];

/// The chat of a request that can also be about no chat.
async fn chat_or_none<'a>(connection: &Live<'a>) -> Step<Option<Opened<'a>>> {
    let near = connection.given("ref");
    let owner = connection.part("authority").await?;
    let chat: Value = near.known_field("session_id").await?.unwrap_or_default();
    if !is_true(&chat) {
        return Ok(None);
    }
    let Some(live) = owner.make("sessions.get", [&chat]).await? else {
        return Ok(None);
    };
    if live.child("source").await?.is_none() {
        return Ok(None);
    }
    Ok(Some(Opened { owner, live, near }))
}

/// The tools of the chat in groups, with the first sentence of each text.
async fn sections(call: &Call, owner: &Live<'_>) -> Step<Value> {
    let policy = Live::optional(call, "policy");
    let (on, off) = match Live::optional(call, "agent") {
        Some(agent) => (
            agent.child("enabled_toolsets").await?,
            agent.child("disabled_toolsets").await?,
        ),
        None => toolsets(owner, policy.as_ref()).await?,
    };
    let named = json!({
        "enabled_toolsets": on, "disabled_toolsets": off, "quiet_mode": true, "skip_tool_search_assembly": true,
    });
    let tools = owner.other("tools.schemas:get_tool_definitions");
    let tools: Option<Vec<Plain>> = tools.call_named("", (), named).await?;
    let mut tools: Vec<_> = tools
        .unwrap_or_default()
        .into_iter()
        .map(|tool| tool.0)
        .collect();
    let name = |tool: &Value| {
        tool["function"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    tools.sort_by_key(name);
    let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for tool in &tools {
        let name = name(tool);
        let text = tool["function"]
            .get("description")
            .filter(|text| is_true(text))
            .map(shown);
        let text = text.unwrap_or_default();
        let line = text.split('\n').next().unwrap_or_default();
        let sentence = line
            .find(". ")
            .and_then(|end| line.get(..=end))
            .unwrap_or(line);
        let group: Value = owner
            .function("tools.schemas:get_toolset_for_tool", [&name])
            .await?;
        let group = if is_true(&group) {
            shown(&group)
        } else {
            "unknown".to_owned()
        };
        groups
            .entry(group)
            .or_default()
            .push(json!({"name": name, "description": sentence}));
    }
    let groups: Vec<_> = groups
        .iter()
        .map(|(name, tools)| json!({"name": name, "tools": tools}))
        .collect();
    Ok(json!({"sections": groups, "total": tools.len()}))
}

/// The groups of tools that are on and off for a chat without an agent.
async fn toolsets<'a>(
    owner: &Live<'a>,
    policy: Option<&Live<'a>>,
) -> Step<(Option<Live<'a>>, Option<Live<'a>>)> {
    let dict = owner.other("builtins:dict");
    let config = match policy {
        Some(policy) => {
            let named = json!({"secrets": false});
            policy.part_of_named("config", [owner], named).await?
        }
        None => dict.part_of("", ()).await?,
    };
    let on = match policy {
        Some(policy) => {
            let on = policy.part_of("current_toolsets", [&config]).await?;
            Some(owner.other("builtins:list").part_of("", [on]).await?)
        }
        None => None,
    };
    let off = match config.make("get", ["agent"]).await? {
        Some(agent) if agent.is_true().await? => agent.make("get", ["disabled_toolsets"]).await?,
        _ => None,
    };
    let off = owner
        .made_by("agent.skill_utils:parse_config_string_list", [off])
        .await?;
    let off = match off {
        Some(off) if off.is_true().await? => Some(off),
        _ => None,
    };
    let (app, is_oneshot) = match policy {
        Some(policy) => {
            let source: Value = policy.field("source").await?;
            (policy.field("platform").await?, source == "oneshot")
        }
        None => (json!("cli"), false),
    };
    let find = owner.other("tools.toolsets:session_disabled_toolsets");
    let off = find
        .make_named("", (off, app), json!({"oneshot": is_oneshot}))
        .await?;
    Ok((on, off))
}

/// What the terminal shows after a new look at the skills.
fn lines_of(result: &Value) -> Vec<String> {
    let list = |name: &str| {
        result
            .get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (added, removed) = (list("added"), list("removed"));
    let mut lines = vec!["Reloading skills...".to_owned()];
    if added.is_empty() && removed.is_empty() {
        lines.push("No new skills detected.".to_owned());
    }
    for (label, items) in [("Added skills:", added), ("Removed skills:", removed)] {
        if !items.is_empty() {
            lines.push(label.to_owned());
        }
        for item in items {
            lines.push(format!("  - {}", item.get("name").map_or_default(shown)));
        }
    }
    let total = result
        .get("total")
        .and_then(Value::as_i64)
        .unwrap_or_default();
    lines.push(format!("{total} skill(s) available"));
    lines
}

/// What the look at the config of the MCP servers did.
struct Reload {
    changes: Map<String, Value>,
    failed: Vec<String>,
}

impl Reload {
    fn names(&self, name: &str) -> Vec<String> {
        let names = self.changes.get(name).and_then(Value::as_array);
        names.map_or_default(|names| names.iter().map(shown).collect())
    }

    /// Whether a server came or went.
    fn has_change(&self) -> bool {
        !self.names("added").is_empty() || !self.names("removed").is_empty()
    }

    fn text(&self) -> String {
        let parts: Vec<_> = self
            .changes
            .iter()
            .filter(|(_, names)| is_true(names))
            .map(|(name, _)| format!("{name}: {}", self.names(name).join(", ")))
            .collect();
        if parts.is_empty() {
            "no server changes".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

async fn reload_mcp(call: &Call, params: &Value) -> Step<Value> {
    let connection = Live::argument(call, "connection");
    let known = [
        "session_id",
        "confirm",
        "always",
        "answer",
        "rev",
        "profile",
    ];
    check(params, &known, &[])?;
    if !connection
        .call::<bool>("actor.capabilities.__contains__", ["session:control"])
        .await?
    {
        return Err(refusal("permission_denied"));
    }
    let owner = connection.part("authority").await?;
    let home: String = owner.field("profile_id").await?;
    let home = HermesPath {
        path: home.clone().into(),
    };
    let to_thread = own(&owner, "asyncio.to_thread");
    let in_scope = own(&owner, "_in_profile_scope");
    let decide = owner
        .callback(DECIDE, json!({"params": connection.given("params")}), &[])
        .await?;
    let decided = to_thread.part_of("", (&in_scope, &home, decide)).await?;
    let consent = decided.item(0).await?;
    if let Some(refusal) = decided.item(1).await? {
        return refusal.field("").await;
    }
    let by_person = params.get("rev").is_none();
    let known = json!({"by_person": by_person});
    let done = in_thread(&owner, RECONCILE, known)
        .await?
        .ok_or_else(|| refusal("invalid_params"))?;
    let ready = done.item(1).await?;
    let mut reload = Reload {
        changes: done.value(0).await?,
        failed: done.value::<Items<String>>(2).await?.0,
    };
    let is_ready = match &ready {
        Some(ready) => ready.is_true().await?,
        None => false,
    };
    let known = json!({"consent": consent, "failed": done.item(2).await?, "is_ready": is_ready});
    let settle = owner.callback(SETTLE, known, &[]).await?;
    let settled: Tuple<(Value, Vec<String>)> = to_thread.call("", (in_scope, home, settle)).await?;
    let (is_off, notes) = settled.items;
    // A server counts as new only when it answers.
    let added: Vec<_> = reload
        .names("added")
        .into_iter()
        .filter(|name| !reload.failed.contains(name))
        .collect();
    reload.changes.insert("added".to_owned(), json!(added));
    refresh_agents(&owner).await?;
    let near = connection.given("ref");
    let known = (&connection, &near, connection.given("params"));
    let session: Option<String> = own(&owner, "_commit_session_mcp").call("", known).await?;
    let rev = params.get("rev").unwrap_or(&Value::Null);
    let held: Value = if is_true(rev) {
        own(&owner, "_held_mcp_rev")
            .call("", (&connection, &near))
            .await?
    } else {
        json!("")
    };
    let is_applied = session.as_deref() == Some("applied");
    if !reload.failed.is_empty() && !is_applied && !reload.has_change() && *rev != held {
        return Err(no_server(&owner, consent, &is_off, &reload).await?);
    }
    let mut lines = vec![format!(
        "MCP servers reconciled ({}){}",
        reload.text(),
        note_of(session.as_deref())
    )];
    lines.extend(notes);
    let mut answer = json!({"status": "reloaded", "message": lines.join("\n")});
    if is_true(&is_off) {
        answer["opted_out"] = json!(true);
    }
    if is_true(&held) {
        answer["loaded_rev"] = held;
    }
    if let Some(session) = &session {
        answer["session"] = json!(session);
    }
    if !reload.failed.is_empty() {
        answer["unavailable"] = json!(reload.failed);
    }
    if session.is_some() {
        let id: Value = near.field("session_id").await?;
        let known = (own(&owner, "_session_servers"), &owner, id, ready);
        answer["session_servers"] = to_thread.call("", known).await?;
    }
    Ok(answer)
}

/// The refusal of a new look that changed nothing.
async fn no_server(
    owner: &Live<'_>,
    consent: Option<Live<'_>>,
    is_off: &Value,
    reload: &Reload,
) -> Step<HermesError> {
    let consent: Value = match consent {
        Some(consent) => consent.field("").await?,
        None => Value::Null,
    };
    // The client shows only the first 160 letters, so the state of the question comes first.
    let start = match (consent == "always", is_off) {
        (true, Value::Bool(true)) => "confirm prompt now off; ",
        (true, Value::Bool(false)) => "confirm prompt still on (opt-out not saved); ",
        _ => "",
    };
    let detail = format!("{start}did not connect: {}", reload.failed.join(", "));
    refused_with(owner, "mcp_servers_unavailable", "mcp_servers", &detail).await
}

/// What the new look means for the chat of the client.
fn note_of(chat: Option<&str>) -> &'static str {
    match chat {
        Some("applied") => "; this chat's tools changed for its next turn",
        Some("busy") => {
            "; this chat is busy: its new tools apply once the turn finishes and reload runs again or the chat is \
             reopened"
        }
        _ => "",
    }
}

/// The agents in memory get the new tools.
async fn refresh_agents(owner: &Live<'_>) -> Step<()> {
    let gateway = owner.part("runner").await?;
    let has_more: Option<Value> = gateway.known_field("config.multiplex_profiles").await?;
    let has_more = has_more.is_some_and(|has_more| is_true(&has_more));
    let home: Value = owner.field("profile_id").await?;
    let name: Value = owner
        .function("gateway.session_authorities:served_profile_name", [home])
        .await?;
    gateway
        .call::<Value>("_mcp_reload_refresh_cached_agents", (has_more, name))
        .await
        .map(drop)
}
