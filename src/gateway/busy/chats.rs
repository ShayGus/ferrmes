//! The turns of the other people and threads in the same chat, for a `/stop` that must reach them.

use serde_json::Value;

use super::{Step, fields, fifo::shown};
use crate::gateway::rules::{
    Rule,
    live::Live,
    macros::{flow, plain},
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_busy:_strip_slot",
        &[],
        |call, text: String, slot: String| { after_slot(&text, &slot) }
    ),
    plain!(
        "gateway.run_busy:_tail_has_slot",
        &[],
        |call, tail: String, slot: String| { after_slot(&tail, &slot).is_some() }
    ),
    plain!(
        "gateway.run_busy:_same_chat_key_slots",
        &[],
        |call, key: String, prefix: String, chat_id: String, scope_id: Option<String>| {
            same_chat(&key, &prefix, &chat_id, scope_id.as_deref()).map(|items| Tuple { items })
        }
    ),
    flow!(
        "gateway.run_busy:GatewayBusySessionMixin._same_chat_runs",
        |call, own_key: String| async {
            let gateway = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            other_runs(&gateway, &source, &own_key).await
        }
    ),
    plain!(
        "gateway.run_busy:GatewayBusySessionMixin._sibling_thread_run_keys",
        &[".source.thread_id", ".source.chat_type"],
        |call, runs: Vec<Run>| {
            let thread: Option<Value> = call.maybe(".source.thread_id").ok()?;
            let kind: Option<Value> = call.maybe(".source.chat_type").ok()?;
            let (thread, kind) = (text(thread.as_ref()), text(kind.as_ref()));
            let is_near = |run: &(String, String, String)| {
                run.1 == kind && after_slot(&run.2, &thread).is_some()
            };
            let runs = runs.into_iter().map(|run| run.items);
            let mut keys = Vec::new();
            if !thread.is_empty() && !kind.is_empty() {
                keys.extend(runs.filter(is_near).map(|run| run.0));
            }
            keys
        }
    ),
    plain!(
        "gateway.run_busy:GatewayBusySessionMixin._chat_scoped_run_keys",
        &[".source.thread_id"],
        |call, runs: Vec<Run>| {
            let thread: Option<Value> = call.maybe(".source.thread_id").ok()?;
            let thread = text(thread.as_ref());
            let runs = runs.into_iter().map(|run| run.items);
            let is_reached = |run: &(String, String, String)| {
                thread.is_empty() || run.2.is_empty() || after_slot(&run.2, &thread).is_some()
            };
            runs.filter(is_reached).map(|run| run.0).collect::<Vec<_>>()
        }
    ),
];

/// The key of a turn, the kind of its chat, and the rest of the key after the id of the chat.
type Run = Tuple<(String, String, String)>;

/// `str(value or "")`
fn text(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_default(shown)
}

/// The rest of a key after this part. Only a whole part counts: an id can be the start of another one.
fn after_slot<'t>(text: &'t str, slot: &str) -> Option<&'t str> {
    let rest = text.strip_prefix(slot)?;
    if rest.is_empty() {
        Some(rest)
    } else {
        rest.strip_prefix(':')
    }
}

/// The kind of the chat and the rest of the key, when the key is one of this chat. An id can have a `:` in it, as in
/// Matrix. A key without the workspace is one of this chat too.
fn same_chat<'t>(
    key: &'t str,
    prefix: &str,
    chat: &str,
    workspace: Option<&str>,
) -> Option<(&'t str, &'t str)> {
    let rest = key.strip_prefix(prefix)?;
    let (kind, rest) = rest.split_once(':').unwrap_or((rest, ""));
    let workspace = workspace.filter(|workspace| !workspace.is_empty());
    let whole = workspace.map(|workspace| format!("{workspace}:{chat}"));
    let tail = whole
        .and_then(|whole| after_slot(rest, &whole))
        .or_else(|| after_slot(rest, chat))?;
    Some((kind, tail))
}

/// The other turns that run in the chat of this message.
async fn other_runs(gateway: &Live<'_>, source: &Live<'_>, own_key: &str) -> Step<Vec<Run>> {
    let mut chat = text(source.known_field("chat_id").await?.as_ref());
    if chat.is_empty() {
        return Ok(Vec::new());
    }
    let (kind, app): (Value, Value) = fields(source, &["chat_type", "platform.value"]).await?;
    if kind == "dm" && app == "whatsapp" {
        // A person of WhatsApp has more than one id, and the key has this one.
        let home: Value = source
            .function("gateway.session_identity:receiving_bridge_home", [source])
            .await?;
        let known: Option<String> = source
            .function(
                "gateway.whatsapp_identity:canonical_whatsapp_identifier",
                (&chat, home),
            )
            .await?;
        chat = known.filter(|known| !known.is_empty()).unwrap_or(chat);
    }
    let mut parts = own_key.splitn(3, ':');
    let owner = [parts.next(), parts.next()];
    let owner: Vec<_> = owner.into_iter().flatten().collect();
    let prefix = format!("{}:{}:", owner.join(":"), shown(&app));
    let workspace = text(source.known_field("scope_id").await?.as_ref());
    let running = gateway.part_of("_snapshot_running_agents", ()).await?;
    let keys: Vec<String> = running.function("builtins:list", [&running]).await?;
    let runs = keys.iter().filter(|key| *key != own_key);
    let runs = runs.filter_map(|key| {
        let (kind, tail) = same_chat(key, &prefix, &chat, Some(&workspace))?;
        let items = (key.clone(), kind.to_owned(), tail.to_owned());
        Some(Tuple { items })
    });
    Ok(runs.collect())
}

#[cfg(test)]
mod tests {
    use super::same_chat;

    #[test]
    fn only_a_whole_id_is_the_same_chat() {
        let find = |key, workspace| same_chat(key, "agent:main:slack:", "C1", workspace);
        assert_eq!(
            find("agent:main:slack:channel:C1", None),
            Some(("channel", ""))
        );
        assert_eq!(
            find("agent:main:slack:thread:C1:7:U2", None),
            Some(("thread", "7:U2"))
        );
        assert_eq!(find("agent:main:slack:thread:C12:7", None), None);
        assert_eq!(
            find("agent:main:slack:group:T1:C1:7", Some("T1")),
            Some(("group", "7"))
        );
        assert_eq!(find("agent:main:slack:group:T2:C1:7", Some("T1")), None);
        assert_eq!(find("agent:work:slack:channel:C1", None), None);
    }
}
