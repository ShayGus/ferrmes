//! The agents that this bot serves, each at its own path, and their cards.

use serde_json::{Map, Value, json};

use super::{app, messages::skills, protocol, security::Context};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, log_error},
    python::{repr, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Plain, Tuple, is_true},
    },
};

const MODULE: &str = "plugins.platforms.a2a.adapter";

const DESCRIPTION: &str = "Hermes Agent — a general-purpose agent reachable over A2A.";

/// A function beside the class.
macro_rules! file {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.a2a.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "builtins:str");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    file!("_reply_timeout", |any| reply_timeout(any)),
    file!("_orphan_timeout", |any| orphan_timeout(any)),
    file!("_default_agent_name", |any| async {
        let name = secret(any, "A2A_AGENT_NAME", "").await?;
        if !strip(&name).is_empty() {
            return Ok(strip(&name).to_owned());
        }
        let host = except(any.function::<String>("socket:gethostname", ()).await)?;
        Ok(host.map_or_else(
            |_| "hermes-agent".to_owned(),
            |host| format!("hermes-{host}"),
        ))
    }),
    plain!(
        "plugins.platforms.a2a.adapter:_clean_slug",
        &[],
        |call, value: Value| slug(&text_of(Some(&value)))
    ),
    file!(
        "_join_url",
        |any, base: Option<String>, prefix: Option<String>| async {
            join(any, &base.unwrap_or_default(), &prefix.unwrap_or_default()).await
        }
    ),
    file!("_active_profile_name", |any| async {
        let read = any
            .function::<Option<String>>("hermes_cli.profiles:get_active_profile_name", ())
            .await;
        let name = match except(read)? {
            Ok(name) => name,
            Err(_) => {
                any.function("os:getenv", ("HERMES_PROFILE", "default"))
                    .await?
            }
        };
        Ok(name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "default".to_owned()))
    }),
    file!("_profile_home", |any, profile: String| home_of(
        any, &profile
    )),
    plain!(
        "plugins.platforms.a2a.adapter:_safe_context_slug",
        &[],
        |call, value: Value, max_len: usize| safe_name(&text_of(Some(&value)), max_len)
    ),
    app!("_load_served_agents", |bot| async {
        let agents = served(bot, &bot.given("extra")).await?;
        Ok(agents.into_iter().collect::<Map<_, _>>())
    }),
    app!("_base_url", |bot, public_url: Option<String>| async {
        base(bot, public_url.as_deref()).await
    }),
    app!(
        "_served_agent_summary",
        |bot, public_url: Option<String>| async {
            let base = base(bot, public_url.as_deref()).await?;
            let agents: Map<String, Value> = bot.field("_agents").await?;
            let mut all = Vec::new();
            for agent in agents.values() {
                let tenant = agent.get("tenant").filter(|tenant| is_true(tenant));
                all.push(json!({
                "slug": Some(&agent["slug"]).filter(|slug| is_true(slug)).map_or_else(|| "default".into(), str_of),
                "name": agent.get("name"),
                "url": join(bot, &base, &text_of(agent.get("path"))).await?,
                "tenant": tenant,
                "profile": agent.get("profile"),
                "local": agent.get("local").is_some_and(is_true),
            }));
            }
            Ok(all)
        }
    ),
    app!("_route_for_path", |bot, raw_path: Option<String>| async {
        let route = route(bot, &raw_path.unwrap_or_default()).await?;
        Ok(json!({"agent": route.agent, "subpath": route.rest}))
    }),
    app!(
        "_route_for_request",
        |bot, raw_path: Option<String>, params: Option<Plain>| async {
            let mut route = route(bot, &raw_path.unwrap_or_default()).await?;
            let tenant = params.map_or_else(String::new, |params| text_of(params.0.get("tenant")));
            if !tenant.is_empty() && route.agent.get("slug").is_some_and(|slug| slug == "") {
                let mut agents: Map<String, Value> = bot.field("_agents").await?;
                let mut agents = agents.values_mut();
                if let Some(agent) =
                    agents.find(|agent| agent.get("tenant").is_some_and(|other| *other == tenant))
                {
                    route.agent = agent.take();
                }
            }
            let expected = text_of(route.agent.get("tenant"));
            if !tenant.is_empty() && !expected.is_empty() && tenant != expected {
                let slug = Some(text_of(route.agent.get("slug"))).filter(|slug| !slug.is_empty());
                let slug = slug.unwrap_or_else(|| "default".to_owned());
                let tenant = repr(&tenant.into());
                let why = format!("tenant {tenant} does not match routed agent {slug}");
                return Ok(json!({"error": why}));
            }
            Ok(json!({"agent": route.agent, "subpath": route.rest}))
        }
    ),
    app!(
        "_build_card",
        |bot, public_url: Option<String>, agent: Option<Value>| async {
            let agent = agent_or_first(bot, agent).await?;
            let base = base(bot, public_url.as_deref()).await?;
            let word = |name: &str| agent.get(name).cloned().filter(is_true);
            let name = match word("name") {
                Some(name) => name,
                None => bot.field("agent_name").await?,
            };
            let named = json!({
                "name": name,
                "url": join(bot, &base, &text_of(agent.get("path"))).await?,
                "description": word("description").unwrap_or_else(|| DESCRIPTION.into()),
                "skills": advertised(bot, agent.get("advertised_toolsets")).await?,
                "streaming": agent.get("local").is_none_or(is_true),
                "push_notifications": true,
                "auth_required": !Context::of_bot(bot).await?.is_local(),
                "tenant": text_of(agent.get("tenant")),
            });
            protocol(bot, "build_agent_card")
                .call_named::<Value>("", (), named)
                .await
        }
    ),
    app!("_advertised_skills", |bot, agent: Option<Value>| async {
        if let Some(agent) = agent.filter(is_true) {
            return advertised(bot, agent.get("advertised_toolsets")).await;
        }
        let own: Value = bot.field("_advertised_toolsets").await?;
        advertised(bot, Some(&own)).await
    }),
    app!("_scope_for_agent", |bot, agent: Option<Value>| async {
        let items = scope_of(&agent_or_first(bot, agent).await?);
        Ok(Tuple { items })
    }),
    app!(
        "_task_scope",
        |bot, agent: Option<Value>, peer: String| async {
            let (slug, tenant) = scope_of(&agent_or_first(bot, agent).await?);
            let items = (slug, tenant, Context::of_bot(bot).await?.owner(&peer));
            Ok(Tuple { items })
        }
    ),
];

/// How long the bot waits for the answer of its agent, in seconds.
pub(super) async fn reply_timeout(any: &Live<'_>) -> Step<f64> {
    let text: String = any
        .function("os:getenv", ("A2A_REPLY_TIMEOUT", "300"))
        .await?;
    let seconds = crate::gateway::python::number(&text.into()).unwrap_or(300.0);
    // A number without an end has no form in JSON.
    Some(seconds.max(1.0))
        .filter(|seconds| seconds.is_finite())
        .ok_or_else(for_python)
}

/// After this time, a task that nobody works on counts as failed. It is never shorter than the time for an answer.
pub(super) async fn orphan_timeout(any: &Live<'_>) -> Step<f64> {
    const SHORTEST: f64 = 300.0;
    const LONGEST: f64 = 86400.0;
    Ok(reply_timeout(any).await?.clamp(SHORTEST, LONGEST))
}

/// A setting of this profile. A profile beside the first one never gets a setting of the first one.
async fn secret(any: &Live<'_>, name: &str, default: &str) -> Step<String> {
    any.function(
        "plugins.platforms.a2a.adapter:_get_scoped_secret",
        (name, default),
    )
    .await
}

/// The first part of a path as the short name of an agent. It is empty for the first agent.
fn slug(text: &str) -> String {
    let text = strip(text).trim_matches('/');
    let is_first = ["", "default", "root"].contains(&text);
    let first = text.split('/').next().filter(|_| !is_first);
    first.unwrap_or_default().to_owned()
}

/// The address of an agent below the address of the bot.
async fn join(any: &Live<'_>, base: &str, prefix: &str) -> Step<String> {
    let mut base = Some(strip(base))
        .filter(|base| !base.is_empty())
        .unwrap_or("/")
        .to_owned();
    if !base.ends_with('/') {
        base.push('/');
    }
    let prefix = prefix.trim_matches('/');
    if prefix.is_empty() {
        return Ok(base);
    }
    any.function("urllib.parse:urljoin", (base, format!("{prefix}/")))
        .await
}

/// The folder of a profile.
async fn home_of(any: &Live<'_>, profile: &str) -> Step<Option<String>> {
    let folder = async |name: &str, args: &[&str]| {
        let text = async {
            let folder = any.other(name).part_of("", args).await?;
            any.function::<String>("builtins:str", [folder]).await
        };
        Ok(except(text.await)?.ok())
    };
    if let Some(home) = folder("hermes_cli.profiles:get_profile_dir", &[profile]).await? {
        return Ok(Some(home));
    }
    if !profile.is_empty() && profile != "default" {
        let home = format!("~/.hermes/profiles/{profile}");
        return any.function("os.path:expanduser", [home]).await.map(Some);
    }
    folder("hermes_cli.config:get_hermes_home", &[]).await
}

/// A name that a title can have. Another agent chose the text.
fn safe_name(text: &str, most: usize) -> String {
    let mut name = String::new();
    for letter in text.chars() {
        if letter.is_ascii_alphanumeric() || "_.-".contains(letter) {
            name.push(letter);
        } else if !name.ends_with('\n') {
            // This sign stands for a row of other letters, because a `-` of the text stays.
            name.push('\n');
        }
    }
    let name = name.replace('\n', "-");
    let name = name.trim_matches(['-', '.', '_']);
    let name = if name.is_empty() { "ctx" } else { name };
    name.chars().take(most).collect()
}

/// The agents in the settings. The first one is always the bot itself.
async fn served(bot: &Live<'_>, extra: &Live<'_>) -> Step<Vec<(String, Value)>> {
    let mut rows = Value::Null;
    for name in ["agents", "served_agents"] {
        if !is_true(&rows) {
            rows = extra.call("get", [name]).await?;
        }
    }
    if rows.is_null() {
        let config = bot
            .function::<Value>("hermes_cli.config:load_config", ())
            .await;
        let config = except(config)?.unwrap_or_default();
        rows = config.get("a2a_served_agents").cloned().unwrap_or_default();
        if !is_true(&rows) {
            let part = config.get("a2a").filter(|part| is_true(part));
            rows = part
                .and_then(|part| part.get("served_agents"))
                .cloned()
                .unwrap_or_default();
        }
    }
    let own: String = bot.field("_active_profile").await?;
    let mut agents = vec![(
        String::new(),
        json!({
            "slug": "",
            "path": "",
            "tenant": "",
            "profile": own,
            "local": true,
            "name": bot.field::<Value>("agent_name").await?,
            "description": secret(bot, "A2A_AGENT_DESCRIPTION", DESCRIPTION).await?,
            "advertised_toolsets": bot.field::<Value>("_advertised_toolsets").await?,
        }),
    )];
    let rows: Vec<_> = match rows {
        Value::Object(rows) => rows.into_iter().collect(),
        Value::Array(rows) => rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| (index.to_string(), row))
            .collect(),
        _ => Vec::new(),
    };
    let mut tenants: Vec<(String, String)> = Vec::new();
    for (key, row) in rows {
        let Value::Object(row) = row else {
            continue;
        };
        let first = |names: &[&str]| {
            let mut texts = names.iter().map(|name| text_of(row.get(*name)));
            texts.find(|text| !text.is_empty())
        };
        let slug = slug(&first(&["slug", "id"]).unwrap_or(key));
        if slug.is_empty() {
            continue;
        }
        let name = repr(&slug.clone().into());
        let path = self::slug(&first(&["path"]).unwrap_or_else(|| slug.clone()));
        if ["", "health", "metrics", ".well-known"].contains(&path.as_str()) {
            let path = repr(&path.into());
            tracing::warn!("A2A: ignoring served agent {name} with reserved/invalid path {path}");
            continue;
        }
        let word = |name: &str| strip(&first(&[name]).unwrap_or_else(|| slug.clone())).to_owned();
        let (profile, tenant) = (word("profile"), word("tenant"));
        if !tenant.is_empty() {
            if let Some((_, other)) = tenants.iter().find(|(other, _)| *other == tenant) {
                let (tenant, other) = (repr(&tenant.into()), repr(&other.clone().into()));
                tracing::warn!(
                    "A2A: ignoring served agent {name} with duplicate tenant {tenant} already used by {other}"
                );
                continue;
            }
            tenants.push((tenant.clone(), slug.clone()));
        }
        let agent = json!({
            "slug": slug,
            "path": format!("/{path}"),
            "tenant": tenant,
            "profile": if profile.is_empty() { &slug } else { &profile },
            "local": row.get("local").is_some_and(is_true) || ["", "default", &own].contains(&profile.as_str()),
            "name": first(&["name"]).unwrap_or_else(|| format!("Hermes {slug}")),
            "description": first(&["description"]).unwrap_or_else(|| {
                format!("Hermes profile '{}' exposed over A2A.", if profile.is_empty() { &slug } else { &profile })
            }),
            "advertised_toolsets": tools_of(&row)?,
            "timeout": match row.get("timeout").filter(|timeout| is_true(timeout)) {
                Some(timeout) => whole_number(timeout).ok_or_else(for_python)?,
                None => whole_number(&reply_timeout(bot).await?.into()).ok_or_else(for_python)?,
            },
        });
        // A later agent with the same name takes the place of the first one.
        match agents.iter_mut().find(|(other, _)| *other == slug) {
            Some((_, old)) => *old = agent,
            None => agents.push((slug, agent)),
        }
    }
    Ok(agents)
}

/// The groups of tools that the card of an agent shows.
fn tools_of(row: &Map<String, Value>) -> Step<Value> {
    let names = ["advertised_toolsets", "toolsets", "capabilities"];
    let tools = names
        .iter()
        .filter_map(|name| row.get(*name))
        .find(|tools| is_true(tools));
    match tools {
        None => Ok(json!([])),
        Some(Value::String(tools)) => {
            let tools = tools.split(',').map(strip).filter(|tool| !tool.is_empty());
            Ok(tools.collect::<Vec<_>>().into())
        }
        Some(tools @ Value::Array(_)) => Ok(tools.clone()),
        Some(_) => Err(for_python()),
    }
}

/// The address of the bot, for other agents.
async fn base(bot: &Live<'_>, public: Option<&str>) -> Step<String> {
    let public = strip(public.unwrap_or_default());
    if !public.is_empty() {
        return Ok(public.to_owned());
    }
    let (host, port): (String, Value) = (bot.field("host").await?, bot.field("port").await?);
    // An address of version 6 has brackets in a web address.
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Ok(format!("http://{host}:{}/", str_of(&port)))
}

/// The agent for a path, with the rest of the path.
struct Route {
    agent: Value,
    rest: String,
}

/// The longest path of an agent wins. The first agent takes all other paths.
async fn route(bot: &Live<'_>, path: &str) -> Step<Route> {
    let is_wire = |letter: char| letter.is_ascii_graphic() && !"[]".contains(letter);
    let path = if path.starts_with('/') && !path.starts_with("//") && path.chars().all(is_wire) {
        path.split(['?', '#']).next().unwrap_or_default().to_owned()
    } else {
        let path = Some(path).filter(|path| !path.is_empty()).unwrap_or("/");
        let parts = bot
            .other("urllib.parse:urlsplit")
            .part_of("", [path])
            .await?;
        parts.field("path").await?
    };
    let path = if path.is_empty() {
        "/".to_owned()
    } else {
        path
    };
    let mut agents: Map<String, Value> = bot.field("_agents").await?;
    let mut paths: Vec<_> = agents
        .iter()
        .map(|(slug, agent)| (text_of(agent.get("path")), slug.clone()))
        .collect();
    paths.sort_by_key(|(path, _)| std::cmp::Reverse(path.chars().count()));
    for (prefix, slug) in paths.iter().filter(|(prefix, _)| !prefix.is_empty()) {
        if let Some(rest) = path.strip_prefix(prefix.as_str())
            && (rest.is_empty() || rest.starts_with('/'))
        {
            let rest = if rest.is_empty() { "/" } else { rest };
            return Ok(Route {
                agent: agents[slug].take(),
                rest: rest.to_owned(),
            });
        }
    }
    let agent = agents.get_mut("").map(Value::take).ok_or_else(for_python)?;
    Ok(Route { agent, rest: path })
}

/// The agent, or the first one.
pub(super) async fn agent_or_first(bot: &Live<'_>, agent: Option<Value>) -> Step<Value> {
    match agent.filter(is_true) {
        Some(agent) => Ok(agent),
        None => bot.call("_agents.__getitem__", [""]).await,
    }
}

/// The short name and the key of an agent.
pub(super) fn scope_of(agent: &Value) -> (String, String) {
    (text_of(agent.get("slug")), text_of(agent.get("tenant")))
}

/// What an agent can do, from the tools of now. Without a list of tools, the names in the settings are enough.
async fn advertised(bot: &Live<'_>, names: Option<&Value>) -> Step<Value> {
    let names = names.filter(|names| is_true(names));
    let allowed = names.and_then(Value::as_array);
    let find = async {
        let all = bot.other("tools.registry:registry");
        let mut groups = Map::new();
        for group in all
            .call::<Vec<String>>("get_registered_toolset_names", ())
            .await?
        {
            if allowed.is_none_or(|allowed| allowed.iter().any(|name| *name == group)) {
                let tools = all.call("get_tool_names_for_toolset", [&group]).await?;
                groups.insert(group, tools);
            }
        }
        Ok(groups)
    };
    match except(find.await)? {
        Ok(groups) if !groups.is_empty() => return skills(&groups.into()).ok_or_else(for_python),
        Ok(_) => {}
        Err(error) => {
            let text = "A2A: tool registry unavailable for Agent Card";
            log_error(bot, MODULE, "debug", text, &error).await?;
        }
    }
    let names = names.cloned().unwrap_or_else(|| json!([]));
    skills(&names).ok_or_else(for_python)
}

#[cfg(test)]
mod tests {
    use super::{safe_name, slug};

    #[test]
    fn a_path_gives_a_short_name() {
        for (text, name) in [
            ("/a/b/", "a"),
            (" default ", ""),
            ("/", ""),
            ("root", ""),
            ("a b", "a b"),
        ] {
            assert_eq!(slug(text), name);
        }
    }

    #[test]
    fn a_title_has_only_safe_letters() {
        for (text, name) in [
            ("a  b/c", "a-b-c"),
            ("--a--", "a"),
            ("é", "ctx"),
            ("a-é-b", "a---b"),
            ("abc", "ab"),
        ] {
            assert_eq!(safe_name(text, if text == "abc" { 2 } else { 96 }), name);
        }
    }
}
