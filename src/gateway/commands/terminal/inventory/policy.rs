//! What the settings of a chat say about its tools and its skills, before the agent starts.

use serde_json::{Map, Value, json};

use super::super::super::{
    loose::text,
    step::{Step, except, new},
};
use super::tool_names;
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_local_inventory:_policy_tools", |call| {
        let policy = Live::argument(&call, "policy");
        let found = tools(&policy, &Live::argument(&call, "config")).await;
        found.map(|items| json!(Tuple { items }))
    }),
    function!(
        "gateway.session_local_inventory:_cli_startup_notices",
        |call| {
            let any = Live::name(&call, "tools.toolsets:resolve_toolset");
            let groups: Option<Vec<Value>> = call.get("enabled")?;
            let lines = warnings(&any, &groups.unwrap_or_default()).await;
            lines.map(|lines| json!({"tool_availability_warnings": lines}))
        }
    ),
    function!(
        "gateway.session_local_inventory:_unknown_toolsets",
        |call| {
            let groups: Vec<Value> = call.get("enabled")?;
            unknown(&groups, &Live::argument(&call, "config")).await
        }
    ),
    function!("gateway.session_local_inventory:_cli_skills", |call| {
        skills(&Live::name(&call, "tools.skills_tool:find_all_skills")).await
    }),
];

/// The groups of tools and the tools that the agent of the chat will have.
pub(super) async fn tools<'a>(
    policy: &Live<'a>,
    config: &Live<'a>,
) -> Step<(Vec<Value>, Live<'a>)> {
    let list = policy.other("builtins:list");
    let groups = policy.part_of("current_toolsets", [config]).await?;
    let groups: Vec<Value> = list.call("", [groups]).await?;
    let app: Value = policy.field("platform").await?;
    let of_agent: Value = config.call("get", ["agent"]).await?;
    let off = "agent.skill_utils:parse_config_string_list";
    let off: Value = policy
        .function(off, [&of_agent["disabled_toolsets"]])
        .await?;
    let off = Some(off).filter(is_true);
    let is_oneshot = policy.field::<Value>("source").await? == "oneshot";
    let named = json!({"oneshot": is_oneshot});
    let off = policy
        .other("tools.toolsets:session_disabled_toolsets")
        .make_named("", (off, &app), named)
        .await?;
    let named = json!({"enabled_toolsets": groups, "disabled_toolsets": off, "quiet_mode": true});
    let tools = policy.other("tools.schemas:get_tool_definitions");
    let Some(tools) = tools.make_named("", (), named).await? else {
        return Ok((groups, list.part_of("", ()).await?));
    };
    let without = policy.other("tools.toolsets:session_platform_tool_drops");
    let without = without.part_of("", [app]).await?;
    let without: Vec<Value> = list.call("", [without]).await?;
    let all = tool_names(&tools).await?;
    let is_good: Vec<bool> = all.iter().map(|name| !without.contains(name)).collect();
    let good = new("itertools:compress", (tools, is_good), json!({}));
    Ok((groups, list.part_of("", [good]).await?))
}

/// The warnings about tools that cannot work now, for example without a key.
pub(super) async fn warnings(any: &Live<'_>, groups: &[Value]) -> Step<Value> {
    let read = async {
        let check = any.other("tools.schemas:check_tool_availability");
        let state = check.part_of("", ()).await?;
        let of_tools = "hermes_cli.tool_availability_notices";
        let find = any.other("tools.toolsets:resolve_toolset");
        let missing = any.other(&format!("{of_tools}:filter_to_enabled_toolsets"));
        let missing = missing
            .part_of("", (state.item(1).await?, groups, find))
            .await?;
        let why = "tools.terminal_tool:terminal_backend_unavailable_reason";
        let why: Value = any.function(why, ()).await?;
        let place = any.other(&format!("{of_tools}:current_terminal_backend"));
        let named = json!({
            "terminal_reason": why, "terminal_backend": place.call::<Value>("", ()).await?,
        });
        let lines = any.other(&format!("{of_tools}:tool_availability_warning_lines"));
        lines.call_named("", [missing], named).await
    };
    Ok(except(read.await)?.unwrap_or_else(|_| json!([])))
}

/// The groups of tools that nothing knows any more, for example from a plugin that is gone.
pub(super) async fn unknown(groups: &[Value], config: &Live<'_>) -> Step<Value> {
    if groups.iter().any(|name| name == "all" || name == "*") {
        return Ok(json!([]));
    }
    let find = async {
        let known = "hermes_cli.toolset_validation:saved_toolset_resolver";
        let known = config.other(known).part_of("", [config]).await?;
        let known = new("builtins:map", (known, groups), json!({}));
        let known: Vec<Value> = config.function("builtins:list", [known]).await?;
        let all = groups.iter().zip(known);
        Ok(all
            .filter_map(|(name, is_known)| (!is_true(&is_known)).then_some(name.clone()))
            .collect())
    };
    Ok(except(find.await)?.unwrap_or_else(|_| json!([])))
}

/// The skills by their kind, with those for boards. The list that Python keeps for other places must not have them.
pub(super) async fn skills(any: &Live<'_>) -> Step<Value> {
    let kept = any.other("tools.skills_tool:_SKILLS_CACHE");
    let items = ("filtered", false);
    let name = Tuple { items };
    let saved = kept.make("pop", (&name, Value::Null)).await?;
    let scope = any.other("tools.kanban_toolset_context:scoped_kanban_toolset_selection");
    let find = any.function("tools.skills_tool:find_all_skills", ());
    let found: Step<Vec<Value>> = scope.within("", [["kanban"]], find).await;
    kept.call::<Value>("pop", (&name, Value::Null)).await?;
    if let Some(saved) = saved {
        kept.call::<Value>("__setitem__", (&name, saved)).await?;
    }
    let mut kinds = Map::new();
    for mut skill in found? {
        let kind = Some(&skill["category"]).filter(|kind| is_true(kind));
        let kind = kind.map_or_else(|| "general".to_owned(), text);
        let names = kinds.entry(kind).or_insert_with(|| json!([]));
        if let Value::Array(names) = names {
            names.push(skill["name"].take());
        }
    }
    Ok(kinds.into())
}
