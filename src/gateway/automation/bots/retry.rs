//! The end of a turn that another bot asked for: its answer goes into the receipt, or the turn runs one more time.

use serde_json::{Value, json};

use super::{
    KEPT,
    door::event_of,
    kept,
    mailbox::remember,
    outcome::{FOLLOWED, delivery_result, may_retry, result},
    reason_of,
    shape::retry_name,
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::tools::{refusal, storage},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Tuple, is_true, is_word},
    },
    turn::tools::tell,
};

pub(super) const WATCH: &str = "gateway.session_bot:_watch_reply";
const DONE: &str = "gateway.session_bot:_watch_reply.<locals>.done";
const RECORD: &str = "gateway.session_bot:_record_reply";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_bot:_maybe_retry",
        |call, home: Value, record: Dictionary| async {
            let owner = Live::argument(call, "authority");
            let mut now = record;
            maybe_retry(&owner, &home, &mut now).await?;
            tell(&Live::argument(call, "record"), "update", [now]).await
        }
    )
    .keeps(KEPT),
    flow!(WATCH, |call,
                  home: Value,
                  key: Value,
                  admission_id: Value| async {
        let owner = Live::argument(call, "authority");
        watch(&owner, &home, &key, &admission_id).await
    })
    .keeps(KEPT),
    inner!(DONE, |call, key: Value, admission_id: Value| async {
        let watchers = Live::argument(call, "watchers");
        let Some(now) = watchers.make("get", [&key]).await? else {
            return Ok(());
        };
        let parts = [(1, "finished"), (2, "future")];
        let mut is_same = now.value::<Value>(0).await? == admission_id;
        for (place, name) in parts {
            let part = must(now.item(place).await?)?;
            is_same = is_same && part.same(&Live::argument(call, name)).await?;
        }
        if is_same {
            watchers.make("pop", (key, Value::Null)).await?;
        }
        Ok(())
    })
    .keeps(&["finished", "future", "watchers"]),
    flow!(RECORD, |call, home: Value, key: Value| async {
        let owner = Live::argument(call, "authority");
        let future = Live::argument(call, "future");
        let end = owner.other("asyncio:shield").make("", [future]).await;
        // The queue is on hold, and the message still waits in it. That is no error of the delivery.
        let is_held = match end {
            Err(error) if reason_of(&owner, &error).await?.is_some() => true,
            end => end.map(|_| false)?,
        };
        let work = async {
            let Some(mut record) = read(&owner, &home, &key).await?.1 else {
                return Ok(());
            };
            record.update(result(&owner, &record).await?);
            if !is_held {
                maybe_retry(&owner, &home, &mut record).await?;
            }
            record.update(delivery_result(&owner, &record).await?);
            save(&owner, &home, &record).await
        };
        in_order(&owner, work).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:refresh_receipt",
        |call, home: Value, key: Value| async {
            let owner = Live::argument(call, "authority");
            let work = async {
                let Some(record) = read(&owner, &home, &key).await?.1 else {
                    return Ok(());
                };
                let mut record = followed(&owner, &home, record).await?;
                maybe_retry(&owner, &home, &mut record).await?;
                save(&owner, &home, &record).await
            };
            in_order(&owner, work).await
        }
    )
    .keeps(KEPT),
];

/// Runs the work while no other task of this profile works with the receipts.
pub(super) async fn in_order<T>(owner: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    let lock = owner.other("gateway.session_bot_mailbox:mailbox_lock");
    lock.within("", [owner], work).await
}

/// The folder of the receipts, and one receipt.
pub(super) async fn read(
    near: &Live<'_>,
    home: &Value,
    key: &Value,
) -> Done<(HermesPath, Option<Dictionary>)> {
    let read = near.other("gateway.session_bot:read_receipt");
    let found: Tuple<_> = read.call("", (home, key)).await?;
    Ok(found.items)
}

/// Writes a receipt to its file. The answer says if the file had the status that it must have.
pub(super) async fn write(
    near: &Live<'_>,
    home: &Value,
    record: &Dictionary,
    named: Value,
) -> Done<bool> {
    let write = near.other("gateway.session_bot:write_receipt");
    let done: Value = write.call_named("", (home, record), named).await?;
    Ok(is_true(&done))
}

/// Writes a receipt, and keeps in mind if it still has no last answer.
pub(super) async fn save(owner: &Live<'_>, home: &Value, record: &Dictionary) -> Done<()> {
    write(owner, home, record, json!({})).await?;
    remember(owner, home, record).await
}

/// The receipt with its result. When there is none yet, a task waits for it. Python runs both in one step, because the
/// turn could end between them, and then nobody would wake the task.
pub(super) async fn followed(
    owner: &Live<'_>,
    home: &Value,
    record: Dictionary,
) -> Done<Dictionary> {
    let known = json!({"authority": owner, "home": home, "record": record});
    let follow = must(owner.callback(FOLLOWED, known, &[]).await?)?;
    follow.call("", ()).await
}

/// Runs a turn one more time after an error of the model provider. The name of the new attempt goes into the receipt
/// before the queue gets it, so a restart between both never makes a third one.
pub(super) async fn maybe_retry(
    owner: &Live<'_>,
    home: &Value,
    record: &mut Dictionary,
) -> Done<()> {
    if !may_retry(owner, record).await? {
        return Ok(());
    }
    let name = retry_name(&str_of(&record.value("delivery_id")));
    let actor = sender(owner, record).await?;
    let (live, entry) = match open_target(owner, &actor, record).await {
        Ok(found) => found,
        Err(error) => {
            let Some(reason) = reason_of(owner, &error).await? else {
                return Err(error);
            };
            if reason == "runtime_draining" {
                // The next start of the gateway does it.
                wait_again(record);
                return Ok(());
            }
            record.put("retry", json!({"identity": name, "refused": reason}));
            write(owner, home, record, json!({})).await?;
            return Ok(());
        }
    };
    let event = event_of(&live, &entry, record, &record.value("author"), &name).await?;
    record.put("retry", json!({"identity": name}));
    record.put("status", "queued");
    record.put("reply", "");
    write(owner, home, record, json!({})).await?;
    if let Err(error) = admit(owner, &live, &event, &name).await {
        if reason_of(owner, &error).await?.as_deref() != Some("queue_full") {
            return Err(error);
        }
        wait_again(record);
        return Ok(());
    }
    *record = followed(owner, home, record.clone()).await?;
    save(owner, home, record).await
}

fn wait_again(record: &mut Dictionary) {
    record.put("status", "claimed");
    record.put("reply", "");
}

/// The sender of the first attempt, with the rights that it had then.
async fn sender<'a>(owner: &Live<'a>, record: &Dictionary) -> Done<Live<'a>> {
    let mut rights = vec!["session:submit", "session:read"];
    if record.value("operator") == true {
        rights.push("session:operator");
    }
    actor(
        owner,
        &record.value("principal_id"),
        &rights,
        "bot-delivery-retry",
    )
    .await
}

pub(super) async fn actor<'a>(
    owner: &Live<'a>,
    subject: &Value,
    rights: &[&str],
    way: &str,
) -> Done<Live<'a>> {
    let profile: Value = owner.field("profile_id").await?;
    let rights = json!({"$set": rights, "frozen": true});
    let new = owner.other("gateway.session_contract:SessionActor");
    new.part_of("", (subject, profile, rights, way)).await
}

/// The chat for a new attempt: the same one, and the answer to the first attempt must be in it.
async fn open_target<'a>(
    owner: &Live<'a>,
    actor: &Live<'_>,
    record: &Dictionary,
) -> Done<(Live<'a>, Live<'a>)> {
    owner.make("_require_admission_open", ()).await?;
    let (chat, live, entry) = target(owner, actor).await?;
    if chat.field::<Value>("session_id").await? != record.value("session_id") {
        return Err(refusal("admission_conflict"));
    }
    let store = storage(owner).await?;
    let id: Value = entry.field("session_id").await?;
    let role: Value = store
        .call("messages.latest_conversation_role", [id])
        .await?;
    if is_word(&role, "user") {
        return Err(refusal("open_user_tail"));
    }
    Ok((live, entry))
}

/// The chat for bots: its name, its state in this gateway, and its entry in the list of chats.
pub(super) async fn target<'a>(
    owner: &Live<'a>,
    actor: &Live<'_>,
) -> Done<(Live<'a>, Live<'a>, Live<'a>)> {
    let find = owner.other("gateway.session_bot:_target");
    let found = find.part_of("", (owner, actor)).await?;
    let [chat, live, entry] = [0, 1, 2].map(|place| found.part_of("__getitem__", [place]));
    Ok((chat.await?, live.await?, entry.await?))
}

/// Gives the message to the queue of the chat.
pub(super) async fn admit(
    owner: &Live<'_>,
    live: &Live<'_>,
    event: &Live<'_>,
    name: &str,
) -> Done<Value> {
    let runner = owner.part("runner").await?;
    let source = live.part("source").await?;
    let adapter = runner.make("_adapter_for_source", [source]).await?;
    let receipt = owner
        .part_of("admit_automation", (adapter, event, name))
        .await?;
    receipt.field("admission_id").await
}

/// Starts a task that waits for the end of an attempt. One is enough for each attempt.
async fn watch(owner: &Live<'_>, home: &Value, key: &Value, admission: &Value) -> Done<()> {
    let watchers = kept(owner, "_bot_reply_watchers", json!({})).await?;
    if let Some(old) = watchers.make("get", [key]).await?
        && old.value::<Value>(0).await? == *admission
        && !must(old.item(2).await?)?.says("done", ()).await?
    {
        return Ok(());
    }
    let main = owner.other("asyncio:get_running_loop");
    let main = main.part_of("", ()).await?;
    let new = main.later("create_future", ()).await?;
    let waiters = owner.part("waiters").await?;
    let future = must(waiters.later("setdefault", (admission, new)).await?)?;
    let work = owner.other(RECORD);
    let work = work.later("", (owner, home, key, &future)).await?;
    let task = owner.other("asyncio:create_task").later("", [work]).await?;
    let task = must(task)?;
    let items = (admission, &task, &future);
    watchers.put("", key, Tuple { items }).await?;
    let known = json!({
        "watchers": watchers, "key": key, "admission_id": admission, "future": future,
    });
    let done = owner.callback(DONE, known, &["finished"]).await?;
    tell(&task, "add_done_callback", [done]).await?;
    let track = owner.other("gateway.session_bot_mailbox:track_receipt_task");
    tell(&track, "", (owner, &task)).await
}
