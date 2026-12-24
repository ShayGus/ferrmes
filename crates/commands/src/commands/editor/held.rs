//! The open connections to the servers of an editor. Each chat has its own ones.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{Items, Pairs},
        step::{Step, new},
    },
    check::hash,
};
use crate::rules::{
    Rule,
    live::Live,
    values::{Plain, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_local_mcp:session_scope", |call| {
        let authority = Live::argument(&call, "authority");
        scope_of(&authority, &call.get::<String>("sid")?).await
    }),
    Rule::plain("gateway.session_local_mcp:_server_names", &[], |call| {
        let scope: String = call.get("scope")?;
        let Plain(servers) = call.get("servers")?;
        let servers = servers.as_array()?.iter().enumerate();
        let names = servers.map(|(index, server)| {
            let name = plain_name(server.get("name")?.as_str()?);
            let tag = hash(&format!("{scope}:{index}"));
            Some((index, format!("editor_{name}_{}", &tag[..8])))
        });
        Some(by_index(&names.collect::<Option<Vec<_>>>()?).into())
    }),
    Rule::plain("gateway.session_local_mcp:_frozen_names", &[], |call| {
        let Plain(kept) = call.get("data")?;
        let Plain(servers) = call.get("servers")?;
        let kept: Kept = serde_json::from_value(kept).ok()?;
        Some(by_index(&kept.numbered(servers.as_array()?.len())?).into())
    }),
    Rule::plain("gateway.session_local_mcp:_frozen_toolset", &[], |call| {
        let Plain(kept) = call.get("data")?;
        let tools: String = call.get("toolset")?;
        let is_empty = !is_true(&kept);
        Some((!is_empty && serde_json::from_value::<Kept>(kept).ok()?.has(&tools)).into())
    }),
    Rule::plain("gateway.session_local_mcp:_configs", &[], |call| {
        let Plain(servers) = call.get("servers")?;
        let names: Pairs<usize, String> = call.get("names")?;
        let folder: Value = call.get("cwd")?;
        let settings = names.into_vec().into_iter().map(|(index, name)| {
            let settings = settings_of(servers.get(index)?, &folder)?;
            Some((name, settings))
        });
        Some(Plain(Value::Object(settings.collect::<Option<_>>()?)).into())
    }),
    function!("gateway.session_local_mcp:_held", |call| {
        let authority = Live::argument(&call, "authority");
        held(&authority, &call.get::<String>("scope")?)
            .await
            .map(|held| json!(held))
    }),
    function!("gateway.session_local_mcp:_viewed", |call| {
        let authority = Live::argument(&call, "authority");
        is_viewed(&authority, &call.get::<String>("scope")?).await
    }),
    function!("gateway.session_local_mcp:_connected", |call| {
        let find = "tools.mcp.runtime:live_mcp_server_names_in_scope";
        let find = Live::name(&call, find);
        let names: Pairs<i64, String> = call.get("names")?;
        let scope: Value = call.get("scope")?;
        connected(&find, names.into_vec(), &scope).await
    }),
    function!("gateway.session_local_mcp:_disconnect", |call| {
        let held = Live::argument(&call, "held");
        disconnect(&held, &call.get::<String>("scope")?)
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:release_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let chats: Items<String> = call.get("session_ids")?;
        release(&authority, &chats.into_vec())
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:retire_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let chat: String = call.get("sid")?;
        async {
            let scope = scope_of(&authority, &chat).await?;
            let held = held(&authority, &scope).await?;
            held.hold("lock", disconnect(&held, &scope))
                .await
                .map(|()| Value::Null)
        }
        .await
    }),
];

/// The tools of an editor that a chat works with, as its settings keep them.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    pub(super) scope: String,
    pub(super) fingerprint: String,
    pub(super) schemas: Value,
    /// The name of each server. Old chats do not have it.
    names: Option<Map<String, Value>>,
}

impl Kept {
    /// Whether these tools come from one of the servers.
    pub(super) fn has(&self, tools: &str) -> bool {
        let Some(name) = tools.strip_prefix("mcp-") else {
            return false;
        };
        match &self.names {
            Some(names) => names.values().any(|known| *known == name),
            None => name.starts_with(&format!("{}_", self.old_name())),
        }
    }

    /// The servers with their place in the list of the editor. `None` is a place that is no number.
    fn numbered(&self, count: usize) -> Option<Vec<(usize, String)>> {
        let Some(names) = &self.names else {
            let start = self.old_name();
            return Some(
                (0..count)
                    .map(|index| (index, format!("{start}_{index}")))
                    .collect(),
            );
        };
        let pair = |(index, name): (&String, &Value)| {
            Some((index.parse().ok()?, name.as_str()?.to_owned()))
        };
        names.iter().map(pair).collect()
    }

    /// The names of the servers, in the order of the list of the editor.
    pub(super) fn places(&self) -> Vec<usize> {
        let names = self.names.iter().flat_map(Map::keys);
        let mut places: Vec<_> = names.filter_map(|index| index.parse().ok()).collect();
        places.sort_unstable();
        places
    }

    fn old_name(&self) -> String {
        format!("editor_{}", &hash(&self.scope)[..20])
    }
}

/// The owner of the connections of a chat. No other chat and no other profile has the same one.
pub(super) async fn scope_of(authority: &Live<'_>, chat: &str) -> Step<String> {
    let profile: String = authority.field("profile_id").await?;
    Ok(scope(&profile, chat))
}

fn scope(profile: &str, chat: &str) -> String {
    format!("editor-session:{}", hash(&format!("{profile}:{chat}")))
}

/// It is `sanitize_mcp_name_component` of Hermes, for the name of a tool.
fn plain_name(name: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    name.chars()
        .map(|letter| if is_plain(letter) { letter } else { '_' })
        .collect()
}

/// A dictionary with whole numbers as keys.
pub(super) fn by_index(names: &[(usize, String)]) -> Value {
    if names.is_empty() {
        return json!({});
    }
    json!({"$map": names})
}

/// How Hermes connects to a server. It asks one time for the tools and does not ask again later.
fn settings_of(server: &Value, folder: &Value) -> Option<Value> {
    let kind = server.get("type").map_or(Some("stdio"), Value::as_str)?;
    let pairs = |field| {
        let pairs = server
            .get(field)
            .map_or(Some(&[][..]), |pairs| Some(pairs.as_array()?.as_slice()))?;
        let pair = |pair: &Value| {
            Some((
                pair.get("name")?.as_str()?.to_owned(),
                pair.get("value")?.clone(),
            ))
        };
        pairs.iter().map(pair).collect::<Option<Map<_, _>>>()
    };
    let mut settings = if kind == "stdio" {
        json!({
            "command": server.get("command")?, "args": server.get("args")?, "env": pairs("env")?, "cwd": folder,
        })
    } else {
        json!({"url": server.get("url")?, "headers": pairs("headers")?})
    };
    if kind == "sse" {
        settings["transport"] = "sse".into();
    }
    settings["connect_timeout"] = 5.into();
    settings["timeout"] = 30.into();
    settings["lazy"] = false.into();
    Some(settings)
}

/// The connections of a chat, with the lock for them. The first one who asks for it makes it.
pub(super) async fn held<'a>(authority: &Live<'a>, scope: &str) -> Step<Live<'a>> {
    const TABLE: &str = "_editor_mcp_held";
    let lock = authority.other("gateway.session_local_mcp:_HELD_LOCK");
    let find = async {
        if authority.child(TABLE).await?.is_none() {
            authority.set(TABLE, json!({})).await?;
        }
        let table = authority.part(TABLE).await?;
        let first = new("gateway.session_local_mcp:_Held", (), json!({}));
        table.part_of("setdefault", (scope, first)).await
    };
    lock.hold("", find).await
}

/// Whether a person looks at the chat of these connections now.
pub(super) async fn is_viewed(authority: &Live<'_>, of: &str) -> Step<bool> {
    let Some(chats) = authority.child("sessions").await? else {
        return Ok(false);
    };
    let profile: String = authority.field("profile_id").await?;
    let ids: Vec<String> = chats.function("builtins:list", [&chats]).await?;
    for id in ids.iter().filter(|id| scope(&profile, id) == of) {
        // The chat can end at this moment.
        if let Some(chat) = chats.make("get", [id]).await?
            && chat.part("subscribers").await?.is_true().await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The places of the servers that have a connection now.
pub(super) async fn connected(
    find: &Live<'_>,
    names: Vec<(i64, String)>,
    scope: &Value,
) -> Step<Vec<i64>> {
    let wanted: Vec<_> = names.iter().map(|(_, name)| name).collect();
    let live: Vec<String> = find.call("", (wanted, scope)).await?;
    let is_live = |(index, name): (i64, String)| live.contains(&name).then_some(index);
    Ok(names.into_iter().filter_map(is_live).collect())
}

pub(super) async fn disconnect(held: &Live<'_>, scope: &str) -> Step<()> {
    let stop = held.other("tools.mcp.runtime:shutdown_mcp_servers");
    stop.call_named::<Value>("", (), json!({"scope": scope}))
        .await?;
    held.set("fingerprint", Value::Null).await
}

/// The last person closed these chats. An answer that still works with a connection closes it at its end.
async fn release(authority: &Live<'_>, chats: &[String]) -> Step<()> {
    let Some(table) = authority.child("_editor_mcp_held").await? else {
        return Ok(());
    };
    for chat in chats {
        let scope = scope_of(authority, chat).await?;
        let Some(held) = table.make("get", [&scope]).await? else {
            continue;
        };
        let work = async {
            let is_idle = !is_true(&held.field("users").await?);
            let is_open = held.child("fingerprint").await?.is_some();
            if is_idle && is_open && !is_viewed(authority, &scope).await? {
                disconnect(&held, &scope).await?;
            }
            Ok(())
        };
        held.hold("lock", work).await?;
    }
    Ok(())
}
