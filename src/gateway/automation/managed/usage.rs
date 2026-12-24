//! How many tokens a chat used. Each turn has its own program, so the numbers come from the database. A long chat goes
//! on in a new row there when it is made shorter, so the numbers of these rows go together.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::ask::{Done, is_a},
    automation::tools::storage,
    rules::{Rule, live::Live, macros::flow, values::is_true},
    turn::tools::{attributes, or_nothing},
};

const FAILURES: &str = "persistence.core.errors:STORE_FAILURES";
const PATH: &str = "gateway.session_managed_worker:_continuation_path";
const BEFORE: &str = "gateway.session_managed_worker:_compression_ancestors";
/// The longest way through the rows.
const MOST: usize = 200;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_managed_worker:_settled_session_usage",
        |call, session_id: Value, execution_id: Value| async {
            let store = storage(&Live::argument(call, "authority")).await?;
            let rows = match rows_of(&store, &session_id, &execution_id).await {
                // The numbers are only for the eye. The end of a turn never waits for them.
                Err(error) if is_a(&store, &error, &[FAILURES]).await? => return Ok(json!({})),
                rows => rows?,
            };
            let accepted = Live::argument(call, "accepted");
            let model: Value = accepted.call("get", ["model"]).await?;
            count(&rows, &model).await
        }
    )
    .keeps(KEPT),
    flow!(PATH, |call, start: Value, tip: Value| async {
        path(&Live::argument(call, "store"), &start, &tip).await
    })
    .keeps(KEPT),
    flow!(BEFORE, |call, session_id: Value| async {
        before(&Live::argument(call, "store"), &session_id).await
    })
    .keeps(KEPT),
];

/// The rows of a chat, the first one first. `None` is a row that is gone.
async fn rows_of<'a>(
    store: &Live<'a>,
    chat: &Value,
    execution: &Value,
) -> Done<Vec<Option<Live<'a>>>> {
    let mut later = None;
    if is_true(execution) {
        let named = json!({"execution_id": execution});
        let find = "worker_executions.execution_session";
        let tip: Value = store.call_named(find, (), named).await?;
        if is_true(&tip) && tip != *chat {
            later = path(store, chat, &tip).await?;
        }
    }
    let mut ids = before(store, chat).await?;
    for id in later.unwrap_or_else(|| vec![chat.clone()]) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut rows = Vec::new();
    for id in ids {
        rows.push(store.make("sessions.get", [id]).await?);
    }
    Ok(rows)
}

async fn count(rows: &[Option<Live<'_>>], model: &Value) -> Done<Value> {
    let mut sums = [0_i64; 6];
    let mut last = Value::Null;
    for row in rows {
        last = Value::Null;
        let Some(row) = row else {
            continue;
        };
        let wanted = [
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_write_tokens",
            "reasoning_tokens",
            "api_call_count",
            "model",
        ];
        let [counts @ .., own] = attributes(row, wanted).await?;
        for (sum, count) in sums.iter_mut().zip(&counts) {
            *sum += count.as_i64().unwrap_or_default();
        }
        last = own;
    }
    let [input, output, read, write, thought, calls] = sums;
    let prompt = input + read + write;
    let model = if is_true(model) { model } else { &last };
    Ok(json!({"session_usage": {
        "input_tokens": input,
        "output_tokens": output,
        "cache_read_tokens": read,
        "cache_write_tokens": write,
        "reasoning_tokens": thought,
        "prompt_tokens": prompt,
        "completion_tokens": output,
        "total_tokens": prompt + output,
        "api_calls": calls,
        "model": or_nothing(model),
    }}))
}

/// The row before this one, when this one goes on after a chat that was made shorter.
async fn parent(store: &Live<'_>, row: &Live<'_>) -> Done<Option<Value>> {
    let goes_on: bool = store.says("lineage.is_compression_child", [row]).await?;
    if !goes_on {
        return Ok(None);
    }
    row.field("parent_session_id").await.map(Some)
}

/// The ids from the first row to the last one. There is no way when a row between them is not a shorter chat.
async fn path(store: &Live<'_>, start: &Value, tip: &Value) -> Done<Option<Vec<Value>>> {
    let mut path = vec![tip.clone()];
    let mut now = tip.clone();
    while now != *start && path.len() <= MOST {
        let Some(row) = store.make("sessions.get", [&now]).await? else {
            return Ok(None);
        };
        let Some(old) = parent(store, &row).await? else {
            return Ok(None);
        };
        path.push(old.clone());
        now = old;
    }
    path.reverse();
    Ok((now == *start).then_some(path))
}

/// The ids of the rows before this one, the first one first.
async fn before(store: &Live<'_>, chat: &Value) -> Done<Vec<Value>> {
    let mut ids = Vec::new();
    let mut now = store.make("sessions.get", [chat]).await?;
    while let Some(row) = now {
        if ids.len() >= MOST {
            break;
        }
        let Some(old) = parent(store, &row).await? else {
            break;
        };
        if ids.contains(&old) || old == *chat {
            break;
        }
        now = store.make("sessions.get", [&old]).await?;
        ids.push(old);
    }
    ids.reverse();
    Ok(ids)
}
