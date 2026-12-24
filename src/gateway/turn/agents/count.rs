//! An agent in the memory knows how many messages its chat had. When the count on the disk is another one, another
//! program wrote to the chat, and the next turn makes a new agent. So the own messages of a turn must be counted too.

use serde_json::{Value, json};

use super::evict::WAITS;
use crate::gateway::{
    access::ask::Done,
    rules::{Rule, live::Live, values::Tuple},
    turn::tools::quiet,
};

/// The places in the entry of the memory. An old entry has only the first two or three.
const COUNT: usize = 2;
const CHAT: usize = 3;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[turn!(
    "gateway.run_agent_cache:GatewayAgentCacheMixin._refresh_agent_cache_message_count",
    |call, session_key: Value, session_id: Option<String>| async {
        let run = Live::argument(call, "self");
        let Some(id) = session_id.filter(|id| !id.is_empty()) else {
            return Ok(());
        };
        count_again(&run, &session_key, &id).await
    }
)];

async fn count_again(run: &Live<'_>, key: &Value, id: &str) -> Done<()> {
    let store = run.child("persistence").await?;
    let lock = run.child("_agent_cache_lock").await?;
    let cache = run.child("_agent_cache").await?;
    let (Some(store), Some(lock), Some(cache)) = (store, lock, cache) else {
        return Ok(());
    };
    let read = async {
        let chat = store.make("aio.sessions.get", [id]).await?;
        match chat {
            Some(chat) => chat.field::<Option<i64>>("message_count").await,
            None => Ok(None),
        }
    };
    let Some(now) = quiet(read.await)?.flatten() else {
        return Ok(());
    };
    let change = async {
        let Some(entry) = cache.make("get", [key]).await? else {
            return Ok(());
        };
        if !entry.is_one_of(&["builtins:tuple"]).await? {
            return Ok(());
        }
        let length = entry.length().await?;
        if length <= COUNT {
            return Ok(());
        }
        let agent = entry.part_of("__getitem__", [0]).await?;
        if agent.same(&run.other(WAITS)).await? {
            return Ok(());
        }
        let chat: Value = if length > CHAT {
            entry.value(CHAT).await?
        } else {
            Value::Null
        };
        let old: Value = entry.value(COUNT).await?;
        if (!chat.is_null() && chat != id) || old == now {
            return Ok(());
        }
        let mut items = vec![json!(agent), entry.value(1).await?, now.into()];
        items.extend(Some(chat).filter(|chat| !chat.is_null()));
        cache.put("", key, Tuple { items }).await
    };
    lock.hold("", change).await
}
