//! The lists of people and roles that may write to the bot. They follow the settings file while the bot runs.

use serde_json::{Map, Value, json};

use super::{
    HERE,
    settings::{entries, gate},
};
use crate::gateway::{
    commands::{function, loose::dict, step::Step},
    python::{str_of, strip},
    rules::{Rule, live::Live, values::Set},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin.allowlist_user_id_alias",
        |call| {
            let entry: Value = call.get("entry")?;
            let me = Live::argument(&call, "self");
            alias(&me, strip(&str_of(&entry))).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._mark_live_gate_baseline",
        |call| {
            let me = Live::argument(&call, "self");
            me.function::<()>(&format!("{FILE}mark_live_gate_baseline"), [&me])
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._derive_connect_gates",
        |call| { at_the_start(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._get_allowed_users",
        |call| {
            people(&Live::argument(&call, "self"))
                .await
                .map(|people| json!(people))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._get_allowed_roles",
        |call| {
            let raw = gate(
                &Live::argument(&call, "self"),
                None,
                "allowed_roles",
                "DISCORD_ALLOWED_ROLES",
            )
            .await;
            raw.map(|raw| {
                // Python stops at a number that is too long for its text form. No role of Discord is that long.
                let roles = entries(&raw)
                    .items
                    .into_iter()
                    .filter_map(|role| role.parse::<u64>().ok());
                json!(Set {
                    items: roles.collect::<Vec<_>>(),
                    is_frozen: false
                })
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._refresh_live_gates",
        |call| { refresh(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._rederive_live_gates",
        |call| { again(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_live_gates:DiscordLiveGatesMixin._current_gate_sets",
        |call| {
            let me = Live::argument(&call, "self");
            async {
            me.call::<()>("_refresh_live_gates", ()).await?;
            Step::Ok(json!({"$tuple": [me.given("self._allowed_user_ids"), me.given("self._allowed_role_ids")]}))
        }
        .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_clean_discord_id",
        &[],
        |call| Some(clean(&call.get::<String>("entry")?).into()),
    ),
];

const FILE: &str = "plugins.platforms.discord.adapter_live_gates:";

/// The number of a person that an entry of a list means: `<@123>`, `<@!123>`, `user:123`, or a name that the bot knows.
async fn alias(me: &Live<'_>, entry: &str) -> Step<Option<String>> {
    let pasted = entry
        .strip_prefix("<@")
        .map(|rest| rest.strip_prefix('!').unwrap_or(rest))
        .and_then(|rest| rest.strip_suffix('>'))
        .or_else(|| {
            entry
                .split_at_checked(5)
                .filter(|(start, _)| start.eq_ignore_ascii_case("user:"))
                .map(|(_, id)| id)
        })
        .filter(|id| !id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit()));
    if let Some(id) = pasted {
        return Ok(Some(id.to_owned()));
    }
    let names = known(me).await?;
    Ok(names.get(&entry.to_lowercase()).map(str_of))
}

/// The numbers of the names in the list. The bot asks Discord for them when it connects.
async fn known(me: &Live<'_>) -> Step<Map<String, Value>> {
    let names: Option<Value> = me.known_field("_username_to_id").await?;
    Ok(names.as_ref().and_then(dict).cloned().unwrap_or_default())
}

/// An entry of a list without the signs that a person pastes with it.
fn clean(entry: &str) -> String {
    let mut entry = strip(entry);
    if entry.starts_with("<@") && entry.ends_with('>') {
        entry = entry
            .trim_start_matches(['<', '@', '!'])
            .trim_end_matches('>');
    }
    if entry.to_lowercase().starts_with("user:") {
        entry = &entry[5..];
    }
    strip(entry).to_owned()
}

/// The people who may write. A name that the bot found in Discord counts as its number.
async fn people(me: &Live<'_>) -> Step<Set<String>> {
    let mut raw = gate(me, None, "allow_from", "DISCORD_ALLOWED_USERS").await?;
    if raw.is_null() {
        let extra: Option<Value> = me.known_field("config.extra").await?;
        raw = extra
            .as_ref()
            .and_then(dict)
            .and_then(|extra| extra.get("allowed_users"))
            .cloned()
            .unwrap_or_default();
    }
    let known = known(me).await?;
    let mut items = Vec::new();
    for entry in entries(&raw)
        .items
        .iter()
        .map(|entry| clean(entry))
        .filter(|entry| !entry.is_empty())
    {
        let entry = known.get(&entry.to_lowercase()).map_or(entry, str_of);
        if !items.contains(&entry) {
            items.push(entry);
        }
    }
    Ok(Set {
        items,
        is_frozen: false,
    })
}

/// Takes the lists for a new connection. The names of people are looked up again, because a person can change a name.
async fn at_the_start(me: &Live<'_>) -> Step<()> {
    me.call::<()>("_snapshot_gate_env", ()).await?;
    let extra: Option<Value> = me.known_field("config.extra").await?;
    let list = extra
        .as_ref()
        .and_then(dict)
        .and_then(|extra| extra.get("allow_from"));
    if let Some(list) = list.filter(|list| crate::gateway::python::is_true(list))
        && !me
            .function::<bool>(&format!("{HERE}_multiplex_active"), ())
            .await?
        && me
            .function(&format!("{FILE}bridge_owns_env"), ["DISCORD_ALLOWED_USERS"])
            .await?
    {
        me.put("_gate_env_snapshot", "DISCORD_ALLOWED_USERS", list)
            .await?;
    }
    me.set("_username_to_id", json!({})).await?;
    lists(me).await?;
    me.call("_mark_live_gate_baseline", ()).await
}

async fn lists(me: &Live<'_>) -> Step<()> {
    me.set(
        "_allowed_user_ids",
        me.part_of("_get_allowed_users", ()).await?,
    )
    .await?;
    me.set(
        "_allowed_role_ids",
        me.part_of("_get_allowed_roles", ()).await?,
    )
    .await
}

/// Reads the lists again after a change of the settings file.
pub(super) async fn refresh(me: &Live<'_>) -> Step<()> {
    let args = (me, me.other(&format!("{FILE}_LIVE_GATE_EXTRA_KEYS")));
    let named = json!({"on_reload": me.part("_rederive_live_gates").await?});
    me.other(&format!("{FILE}refresh_live_gate_extra"))
        .call_named("", args, named)
        .await
}

async fn again(me: &Live<'_>) -> Step<()> {
    me.call::<()>("_snapshot_gate_env", ()).await?;
    lists(me).await?;
    let known = known(me).await?;
    let allowed: Set<String> = me.field("_allowed_user_ids").await?;
    let mut items: Vec<String> = known
        .values()
        .map(str_of)
        .filter(|id| allowed.items.contains(id))
        .collect();
    items.sort_unstable();
    items.dedup();
    me.set(
        "_username_resolved_ids",
        json!(Set {
            items,
            is_frozen: false
        }),
    )
    .await
}
