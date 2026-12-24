//! Turns that were lost, for example with a restart of the gateway. Nobody knows what they did, so they never run
//! again. A turn of a program, and a message of a chat app, end here as interrupted, and the queue goes on. For a
//! turn of a client at this computer the queue waits, because the person can decide there.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{
    batch::REFUSED,
    input::{field_is, row_of},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    busy::{NONE, Step, live_chat, made, storage},
    commands::step::{is_a, reason},
    delivery::{caught, objects::shown},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Dict, Items, Tuple, is_true},
    },
};

/// The text for a turn of a program.
pub(super) const INTERRUPTED: &str = "agent.turn_failure_copy:AUTOMATION_INTERRUPTED_NOTICE";
/// The text for a person in a chat app.
const LOST: &str = "agent.turn_failure_copy:LOST_CHAT_TURN_NOTICE";
const TIMEOUT: &str = ":_NOTICE_SEND_TIMEOUT_S";
const FINISHED: &str = "gateway.session_unattended_unknown:_dispatch_notice.<locals>.finished";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_unattended_unknown:is_unattended",
        &[],
        |call, row: Dict| is_unattended(&row.0)
    ),
    plain!(
        "gateway.session_unattended_unknown:is_chat_message",
        &[],
        |call, row: Dict| is_chat_message(&row.0)
    ),
    plain!(
        "gateway.session_unattended_unknown:_settles_itself",
        &[],
        |call, row: Dict| is_unattended(&row.0) || is_chat_message(&row.0)
    ),
    plain!(
        "gateway.session_unattended_unknown:_notice",
        &[INTERRUPTED, LOST],
        |call, group: Vec<Dict>| {
            let is_program = group.iter().all(|row| is_unattended(&row.0));
            let notice = if is_program { INTERRUPTED } else { LOST };
            call.need::<Value>(notice)?
        }
    ),
    plain!(
        "gateway.session_unattended_unknown:_self_settling_unknown",
        &[INTERRUPTED, LOST],
        |call, records: Vec<Value>| {
            let notices = Notices {
                program: call.need(INTERRUPTED)?,
                chat: call.need(LOST)?,
            };
            let rows = rows_of(records);
            let lost = notices.of_lost(&rows).into_iter();
            json!(lost.map(Lost::for_python).collect::<Vec<_>>())
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:settle_recovered_unattended",
        &[INTERRUPTED, LOST],
        |call, epoch: Value| async {
            let notices = Notices {
                program: call.need(INTERRUPTED).unwrap_or_default(),
                chat: call.need(LOST).unwrap_or_default(),
            };
            settle_at_start(&Live::argument(call, "store"), &epoch, &notices).await
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:_tell_chat",
        |call, row: Dict, notice: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            tell(&owner, &near, &row.0, &notice).await
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:_dispatch_notice",
        &[TIMEOUT],
        |call, row: Dict, notice: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let limit = call.need(TIMEOUT).unwrap_or_default();
            send(&owner, &near, row.0, notice, limit).await
        }
    ),
    inner!(FINISHED, |call, row: Dict, limit: f64| async {
        let done = Live::argument(call, "done");
        Live::argument(call, "tasks")
            .call::<()>("discard", [&done])
            .await?;
        if done.call::<bool>("cancelled", ()).await? {
            return Ok(());
        }
        // This also takes the error out of the task.
        let error = done.make("exception", ()).await?;
        if let Some(error) = error
            && error.is_one_of(&["builtins:TimeoutError"]).await?
        {
            let id = id_of(&row.0);
            tracing::warn!(
                "Lost chat turn {id} settled, but its chat notice timed out after {limit:.0}s"
            );
        }
        Ok(())
    }),
    flow!(
        "gateway.session_unattended_unknown:drain_lost_turn_notices",
        |call, grace: f64| async { drain(&Live::argument(call, "authority"), grace).await }
    ),
    flow!(
        "gateway.session_unattended_unknown:_notify_committed",
        |call, row: Dict, notice: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let outcome = Live::argument(call, "record")
                .known_field("outcome")
                .await?;
            let outcome: Value = outcome.unwrap_or_default();
            let (id, session): (_, Value) = (id_of(&row.0), near.field("session_id").await?);
            let session = shown(&session);
            if outcome != "interrupted" {
                let outcome = shown(&outcome);
                tracing::info!(
                    "Lost chat turn {id} on session {session} settled {outcome} without a notice"
                );
                return Ok(());
            }
            tracing::info!(
                "Lost chat turn {id} on session {session} settled interrupted (not replayed); telling the chat"
            );
            let send = "gateway.session_unattended_unknown:_dispatch_notice";
            owner.function(send, (&owner, near, row.0, notice)).await
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:unknown_refusal_cleared",
        |call, rechecked: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let settle = "gateway.session_unattended_unknown:settle_unattended_unknown";
            let current = "gateway.session_unattended_unknown:unknown_admission_current";
            let items = if owner.function(settle, (&owner, &near)).await? {
                (true, rechecked)
            } else if !is_true(&rechecked)
                && !owner.function::<bool>(current, (&owner, &near)).await?
            {
                // The refusal is old. Something else ended the unknown turn in the meantime.
                (true, true.into())
            } else {
                (false, rechecked)
            };
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:unknown_admission_current",
        |call| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let rows = rows_of(records(&owner, &near).await?);
            Ok(rows.iter().any(is_unknown))
        }
    ),
    flow!(
        "gateway.session_unattended_unknown:settle_unattended_unknown",
        &[INTERRUPTED, LOST],
        |call| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let notices = Notices {
                program: call.need(INTERRUPTED).unwrap_or_default(),
                chat: call.need(LOST).unwrap_or_default(),
            };
            settle(&owner, &near, &notices).await
        }
    ),
];

type Row = Map<String, Value>;

/// Whether a program sent the message: a timed job, a tool in the background, a webhook or a Kanban card. So nobody
/// can send it again.
pub(super) fn is_unattended(row: &Row) -> bool {
    let sender = row.get("principal_id").and_then(Value::as_str);
    let sender = sender.unwrap_or_default();
    let payload = row.get("payload");
    let has = |name| payload.is_some_and(|payload| payload.get(name).is_some());
    let native = payload.and_then(|payload| payload.get("native_text_v1"));
    let is_native = |name| native.is_some_and(|native| native.get(name).is_some());
    sender == "cron-owner"
        || sender.starts_with("automation:")
        || has("local_automation_v1")
        || has("kanban_card_v1")
        || is_native("automation")
        || is_native("webhook_delivery")
}

/// Whether a person wrote it in a chat app. That chat can get a text about the lost turn.
fn is_chat_message(row: &Row) -> bool {
    let request = row.get("request_id").filter(|id| is_true(id));
    let request = request.map_or_default(str_of);
    let payload = row.get("payload");
    payload.is_some_and(|payload| payload.get("native_text_v1").is_some())
        && !request.starts_with("hosted:")
}

fn is_unknown(row: &Row) -> bool {
    field_is(row, "status", "unknown")
}

fn id_of(row: &Row) -> String {
    row.get("admission_id").map_or_default(shown)
}

fn rows_of(records: Vec<Value>) -> Vec<Row> {
    let rows = records.into_iter().map(row_of);
    rows.filter_map(|row| match row {
        Value::Object(row) => Some(row),
        _ => None,
    })
    .collect()
}

/// The turn that a row belongs to. More than one message can be in one turn.
fn turn_of(row: &Row) -> [Option<&Value>; 3] {
    ["target_session_id", "owner_epoch", "generation"].map(|name| row.get(name))
}

/// The two texts for a lost turn.
struct Notices {
    program: Value,
    chat: Value,
}

/// A lost turn that ends without a decision of a person.
struct Lost<'a> {
    /// Its first message.
    row: &'a Row,
    notice: &'a Value,
}

impl<'a> Lost<'a> {
    fn for_python(self) -> Tuple<(&'a Row, &'a Value)> {
        Tuple {
            items: (self.row, self.notice),
        }
    }
}

impl Notices {
    /// A turn ends as a whole. When one of its messages came from a client at this computer, the person decides.
    fn of_lost<'a>(&'a self, rows: &'a [Row]) -> Vec<Lost<'a>> {
        let mut turns: Vec<Vec<&Row>> = Vec::new();
        for row in rows.iter().filter(|row| is_unknown(row)) {
            match turns
                .iter_mut()
                .find(|turn| turn_of(turn[0]) == turn_of(row))
            {
                Some(turn) => turn.push(row),
                None => turns.push(vec![row]),
            }
        }
        let ends = |row: &&Row| is_unattended(row) || is_chat_message(row);
        turns
            .into_iter()
            .filter(|turn| turn.iter().all(ends))
            .map(|turn| {
                let is_program = turn.iter().all(|row| is_unattended(row));
                Lost {
                    row: turn[0],
                    notice: if is_program {
                        &self.program
                    } else {
                        &self.chat
                    },
                }
            })
            .collect()
    }
}

/// After a start of the gateway, before a queue runs: ends the lost turns of programs. A message of a chat app ends
/// later, when its app is connected.
async fn settle_at_start(store: &Live<'_>, epoch: &Value, notices: &Notices) -> Step<usize> {
    let rows = rows_of(store.call("admissions.list_unknown", ()).await?);
    // A worker that runs on its own can still have the turn. Then the turn stays unknown.
    let Items(holds): Items<Dict> = store
        .call_named(
            "worker_executions.detached_holds",
            (),
            json!({"epoch": epoch}),
        )
        .await?;
    let held: HashSet<_> = holds
        .iter()
        .filter_map(|hold| hold.0.get("admission_id"))
        .collect();
    let is_held = |row: &Row| row.get("admission_id").is_some_and(|id| held.contains(id));
    let held: HashSet<_> = rows
        .iter()
        .filter(|row| is_held(row))
        .map(turn_of)
        .collect();
    let free: Vec<Row> = rows
        .iter()
        .filter(|row| !held.contains(&turn_of(row)))
        .cloned()
        .collect();
    let lost = notices.of_lost(&free);
    let ending: HashSet<_> = lost.iter().map(|lost| turn_of(lost.row)).collect();
    for row in free.iter().filter(|row| !ending.contains(&turn_of(row))) {
        let session = row.get("target_session_id").map_or_default(shown);
        let profile: Value = store.field("scope.hermes_home_key").await?;
        let (id, profile) = (id_of(row), shown(&profile));
        tracing::warn!(
            "Session {session} admission {id} (profile={profile}) remains unknown_execution; queued input is blocked, \
             not replayed. Use /discard (Slack: /hermes discard) to acknowledge the lost turn, or /reset"
        );
    }
    let mut count = 0;
    for Lost { row, .. } in lost.iter().filter(|lost| lost.notice == &notices.program) {
        let (id, number) = (id_of(row), row.get("admission_id"));
        let named = json!({
            "epoch": epoch, "admission_id": number, "generation": row.get("generation"),
            "notice": notices.program,
        });
        let end = "admissions.resolve_unknown";
        if let Err(error) = store.call_named::<Value>(end, (), named).await {
            if !is_a(store, &error, REFUSED).await? {
                return Err(error);
            }
            let reason = reason(&error).unwrap_or_default();
            tracing::warn!("Lost automation admission {id} left unknown: {reason}");
            continue;
        }
        let release = "gateway.session_ingress_media:release_admission_media";
        store.function::<()>(release, (store, number)).await?;
        count += 1;
        let session = row.get("target_session_id").map_or_default(shown);
        tracing::info!(
            "Lost automation admission {id} on session {session} settled interrupted (not replayed)"
        );
    }
    Ok(count)
}

/// Sends the text to the chat of the lost message. The turn is ended already, so an error here only costs this text.
async fn tell(owner: &Live<'_>, near: &Live<'_>, row: &Row, notice: &Value) -> Step<()> {
    let id = id_of(row);
    let live = live_chat(owner, near).await?;
    let work = async {
        let runner = owner.child("runner").await?;
        let restore = owner.other("gateway.session_envelope:restore_native_source");
        let source = restore.make("", (row.get("payload"), &runner)).await?;
        let adapter = match &runner {
            Some(runner) => runner.make("_adapter_for_source", [&source]).await?,
            None => None,
        };
        let (Some(adapter), Some(live)) = (adapter, live) else {
            tracing::warn!(
                "Lost chat turn {id} settled, but no connected adapter could tell its chat"
            );
            return Ok(());
        };
        let scope = owner.other("gateway.session_ingress:_execution_scope");
        let scope = scope.part_of("", (owner, Value::Null)).await?;
        let send = async {
            let event = json!({"text": "", "source": source});
            let event = json!({
                (NEW.as_str()): "gateway.platforms.event:MessageEvent", "args": [], "named": event,
            });
            let route: Value = live.field("route").await?;
            let text = format!("⚠️ {}", shown(notice));
            let deliver = "gateway.session_ingress:deliver_response";
            owner
                .function::<()>(deliver, (adapter, event, route, text))
                .await
        };
        scope.hold("", send).await
    };
    if caught(work.await)?.is_err() {
        tracing::warn!("Lost chat turn {id} settled, but telling its chat failed");
    }
    Ok(())
}

/// Sends the text in its own task and with a limit, so that a slow app does not keep the next chat waiting.
async fn send(owner: &Live<'_>, near: &Live<'_>, row: Row, notice: Value, limit: f64) -> Step<()> {
    let tasks = "lost_turn_notices";
    if owner.child(tasks).await?.is_none() {
        owner.set(tasks, made("builtins:set", &NONE)).await?;
    }
    let tasks = owner.part(tasks).await?;
    let name = format!("lost-turn-notice:{}", id_of(&row));
    let known = (owner, near, &row, notice);
    let tell = made("gateway.session_unattended_unknown:_tell_chat", &known);
    let tell = made("asyncio:wait_for", &(tell, limit));
    let events = owner
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let task = events
        .later_named("create_task", [tell], json!({"name": name}))
        .await?;
    tasks.call::<()>("add", [&task]).await?;
    let known = json!({"tasks": tasks, "row": row, "limit": limit});
    let finished = owner.callback(FINISHED, known, &["done"]).await?;
    match task {
        Some(task) => task.call("add_done_callback", [finished]).await,
        None => Ok(()),
    }
}

/// Before a stop of the gateway: gives the texts some time, and then cancels them without a wait for their end.
async fn drain(owner: &Live<'_>, grace: f64) -> Step<usize> {
    let list = owner.other("builtins:list");
    let Some(tasks) = owner.child("lost_turn_notices").await? else {
        return Ok(0);
    };
    let tasks = list.part_of("", [tasks]).await?;
    let mut pending = Vec::new();
    for index in 0..tasks.length().await? {
        if let Some(task) = tasks.item(index).await?
            && !task.call::<bool>("done", ()).await?
        {
            pending.push(task);
        }
    }
    if pending.is_empty() {
        return Ok(0);
    }
    let named = json!({"timeout": grace});
    let ended = owner.other("asyncio:wait");
    let ended = ended.part_of_named("", [pending], named).await?;
    let late = ended.part_of("__getitem__", [1]).await?;
    let late = list.part_of("", [late]).await?;
    let count = late.length().await?;
    for index in 0..count {
        if let Some(task) = late.item(index).await? {
            task.call::<Value>("cancel", ()).await?;
            let name: String = task.call("get_name", ()).await?;
            let id = name.strip_prefix("lost-turn-notice:").unwrap_or(&name);
            tracing::warn!(
                "Lost chat turn notice {id} cancelled at shutdown after {grace:.0}s: the chat was not told"
            );
        }
    }
    Ok(count)
}

/// All messages of this chat in the database.
async fn records(owner: &Live<'_>, near: &Live<'_>) -> Step<Vec<Value>> {
    let store = storage(owner).await?;
    let session: Value = near.field("session_id").await?;
    let read = owner.other("asyncio:to_thread");
    let list = [store.part("admissions.list").await?];
    read.call_named("", list, json!({"session_id": session}))
        .await
}

/// Ends the lost turns at the front of the queue. `true` means that the queue goes on. For a message of a chat app
/// only one caller can do it, and that one tells the chat.
async fn settle(owner: &Live<'_>, near: &Live<'_>, notices: &Notices) -> Step<bool> {
    let rows = rows_of(records(owner, near).await?);
    let mut is_settled = false;
    for Lost { row, notice } in notices.of_lost(&rows) {
        let is_chat = !is_unattended(row);
        // Hermes asks this function, and a test of Hermes replaces it.
        let ask = "gateway.session_unattended_unknown:is_chat_message";
        if is_chat && !owner.function::<bool>(ask, [row]).await? {
            continue;
        }
        // The text belongs to the write. Then it also goes out when this task ends.
        let tell = if is_chat {
            let notify = owner.other("gateway.session_unattended_unknown:_notify_committed");
            made("functools:partial", &(notify, owner, near, row, notice))
        } else {
            Value::Null
        };
        let named = json!({"notice": notice, "owner_settle": is_chat, "on_commit": tell});
        let known = (near, row.get("admission_id"), row.get("generation"));
        let end = owner.call_named::<Value>("resolve_unknown_as_owner", known, named);
        if let Err(error) = end.await {
            if !is_a(owner, &error, REFUSED).await? {
                return Err(error);
            }
            let reason = reason(&error).unwrap_or_default();
            // Another caller was first. It also tells the chat.
            if !(is_chat && reason == "stale_generation") {
                tracing::warn!("Lost admission {} left unknown: {reason}", id_of(row));
                continue;
            }
        }
        is_settled = true;
    }
    Ok(is_settled)
}
