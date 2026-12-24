//! Notes that a program in the background still runs, and the result at its end. A chat that works gets one message for
//! all of them, and no note after the end.

use serde_json::{Value, json};

use super::{
    super::tools::{REFUSAL, storage},
    identity::{admits, descriptor, encoded, parts_of, principal, producer},
    rows::{Row, active, contents, entry_of, heads, route_owner, rows_of, rows_off_loop, text},
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::{made, values},
    delivery::objects::shown,
    python::{str_of, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set, is_true, is_word, members},
    },
    turn::tools::{attributes, in_worker, inside, tell},
};

const LOCK: &str = "gateway.session_automation:_heartbeat_lock";
const LOCK_FIELD: &str = "_heartbeat_lock";
const PREPARE: &str = "gateway.session_automation:prepare_heartbeat";
const WAITING: &str = "gateway.session_automation:_waiting_completion";
const COMPLETED: &str = "gateway.session_automation:_process_completed";
const WITHDRAW: &str = "gateway.session_automation:withdraw_queued";
const JOIN: &str = "agent.completion_notices.rendering:join_heartbeat_outputs";
const OWN: &[&str] = &[
    "runner",
    "authority",
    "adapter",
    "event",
    "evt",
    "row",
    "prepared",
    "waiting",
    "metadata",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_automation:deliver_heartbeat",
        |call| async {
            let (run, event) = (
                Live::argument(call, "runner"),
                Live::argument(call, "event"),
            );
            // A note and the end of its program must not pass each other here.
            lock_of(&run).await?.hold("", deliver(&run, &event)).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_replaced_tick_claimed",
        |call| async {
            is_replaced(
                &Live::argument(call, "runner"),
                &Live::argument(call, "prepared"),
            )
            .await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:admit_process_notice",
        |call, evt: Dictionary| async {
            let run = Live::argument(call, "runner");
            let notice = Notice {
                owner: &Live::argument(call, "authority"),
                event: &Live::argument(call, "event"),
                identity: producer(&run, &Live::argument(call, "evt")).await?,
            };
            match evt.named("type").and_then(Value::as_str) {
                Some("completion") => {
                    let work = async {
                        let receipt = notice.join().await?;
                        withdraw(&run, &run.given("evt")).await?;
                        Ok(receipt)
                    };
                    lock_of(&run).await?.hold("", work).await
                }
                kind => notice.admit(evt.clone(), kind == Some("heartbeat")).await,
            }
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_admit_folded_completion",
        |call, identity: String| async {
            let notice = Notice {
                owner: &Live::argument(call, "authority"),
                event: &Live::argument(call, "event"),
                identity,
            };
            notice.join().await
        }
    )
    .keeps(OWN),
    flow!(WAITING, |call| async {
        let owner = Live::argument(call, "authority");
        waiting(
            &owner,
            &Live::argument(call, "evt"),
            &Live::argument(call, "event"),
        )
        .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_fold_completion",
        |call, waiting: Dictionary, identity: String| async {
            fold(&Live::argument(call, "event"), &waiting, &identity).await
        }
    )
    .keeps(OWN),
    flow!(PREPARE, |call| async {
        prepare(
            &Live::argument(call, "runner"),
            &Live::argument(call, "event"),
        )
        .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:withdraw_process_ticks",
        |call| async {
            withdraw(
                &Live::argument(call, "runner"),
                &Live::argument(call, "event"),
            )
            .await
        }
    )
    .keeps(OWN),
    flow!(LOCK, |call| async {
        lock_of(&Live::argument(call, "runner")).await
    })
    .keeps(OWN),
    flow!(COMPLETED, |call, owner: Value| async {
        let event = Live::argument(call, "event");
        is_over(
            &Live::argument(call, "runner"),
            &Live::argument(call, "authority"),
            &owner,
            &event,
        )
        .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_queued_tick",
        |call, process: Value, route: Value| async {
            let row = Live::argument(call, "row");
            let row = Row {
                status: row.field("status").await?,
                principal: row.field("principal_id").await?,
                request: row.field("request_id").await?,
            };
            Ok(row.is_tick(&process, &route))
        }
    )
    .keeps(OWN),
    flow!(WITHDRAW, |call| async {
        take_back(
            &Live::argument(call, "authority"),
            &Live::argument(call, "row"),
        )
        .await
    })
    .keeps(OWN),
];

async fn lock_of<'a>(run: &Live<'a>) -> Done<Live<'a>> {
    // A test can give an object that makes each field that somebody reads, so only the own fields count.
    if let Some(lock) = run.make("__dict__.get", [LOCK_FIELD]).await? {
        return Ok(lock);
    }
    let lock = run.other("asyncio:Lock").part_of("", ()).await?;
    run.put("__dict__", LOCK_FIELD, &lock).await?;
    Ok(lock)
}

/// Sends one note that a program still runs. `None` means that nobody needs it, and `false` that it must come again.
async fn deliver(run: &Live<'_>, event: &Live<'_>) -> Done<Option<Value>> {
    for _ in 0..2 {
        let work = async {
            let follow = run.other("gateway.session_detached:follow_detached_pin");
            let event = follow.make("", (run, event)).await?;
            run.made_by(PREPARE, (run, event)).await
        };
        let prepared = match except(work.await)? {
            Ok(prepared) => prepared,
            Err(error) => {
                let error = error.text();
                tracing::error!("Heartbeat preparation error; the tick is requeued: {error}");
                return Ok(Some(false.into()));
            }
        };
        let Some(prepared) = prepared else {
            return Ok(None);
        };
        let form = "gateway.run:_format_gateway_process_notification";
        let text: Value = run.function(form, [&prepared]).await?;
        if !is_true(&text) {
            return Ok(None);
        }
        let sent = run
            .call::<Value>("_inject_watch_notification", (text, &prepared))
            .await;
        let sent = match except(sent)? {
            Ok(sent) => sent,
            Err(error) => {
                tracing::error!("Watch notification injection error: {}", error.text());
                return Ok(Some(false.into()));
            }
        };
        if sent != false {
            return Ok(Some(sent));
        }
        if !prepared.same(event).await? {
            // The first event goes back into the list, so it must know the answer.
            let mark = "_refusal_permanent";
            let is_final: Value = prepared.call("get", [mark]).await?;
            event.put("", mark, is_final).await?;
        }
        if !is_replaced(run, &prepared).await? {
            return Ok(Some(sent));
        }
        // The note that this one replaces started first, so this one goes alone.
    }
    Ok(Some(false.into()))
}

/// Whether the note that this one replaces does not wait any more.
async fn is_replaced(run: &Live<'_>, prepared: &Live<'_>) -> Done<bool> {
    let old: Value = prepared.call("get", ["_replaces"]).await?;
    if !is_true(&old) {
        return Ok(false);
    }
    let Some(owner) = active(run).await? else {
        return Ok(false);
    };
    let store = storage(&owner).await?;
    let named = json!({"admission_id": old});
    match store.make_named("admissions.get", (), named).await? {
        Some(row) => Ok(!is_word(&row.field("status").await?, "queued")),
        None => Ok(false),
    }
}

/// A message about a program on its way into the queue of a chat.
struct Notice<'a, 'b> {
    owner: &'b Live<'a>,
    event: &'b Live<'a>,
    identity: String,
}

impl<'a> Notice<'a, '_> {
    async fn send(&self, named: Value) -> Done<Option<Live<'a>>> {
        let args = (Object::argument("adapter"), self.event, &self.identity);
        self.owner.make_named("admit_automation", args, named).await
    }

    async fn admit(&self, evt: Dictionary, is_tick: bool) -> Done<Option<Live<'a>>> {
        let mut named = json!({});
        if is_tick {
            let output = evt.some("output").map_or_default(str_of);
            let left_out = evt.some("omitted").and_then(whole_number).unwrap_or(0);
            // The next note takes this output from the database.
            let tick = json!({"output": output, "omitted": left_out});
            self.event.put("metadata", "heartbeat_tick", tick).await?;
            if let Some(old) = evt.some("_replaces") {
                named["replaces"] = old.clone();
            }
        }
        self.send(named).await
    }

    /// A result joins the last result that still waits, so a busy chat answers one time for all of them.
    async fn join(&self) -> Done<Option<Live<'a>>> {
        let Self { owner, event, .. } = self;
        let args = (owner, Object::argument("evt"), event);
        let waiting: Option<Dictionary> = in_worker(&owner.other(WAITING), "", args).await?;
        if let Some(waiting) = waiting {
            let text: Value = event.field("text").await?;
            let data = made("builtins:dict", &[inside(event, "metadata")]);
            let data = event.other("copy:copy").part_of("", [data]).await?;
            fold(event, &waiting, &self.identity).await?;
            let named = json!({
                "replaces": waiting.value("admission_id"),
                "fold": waiting.value("_skip"),
            });
            match self.send(named).await {
                Err(error) if is_a(owner, &error, &[REFUSAL]).await? && is_late(&error) => {
                    event.set("text", text).await?;
                    event.set("metadata", data).await?;
                }
                sent => return sent,
            }
        }
        self.send(json!({})).await
    }
}

/// Whether the other message started before this one could take its place.
fn is_late(error: &HermesError) -> bool {
    error.field("reason") == "stale_generation"
}

/// The last message in the queue, if it is a result of the gateway too. The notes of the program that ends now do not
/// count as the last one.
async fn waiting(owner: &Live<'_>, evt: &Live<'_>, event: &Live<'_>) -> Done<Option<Value>> {
    let Some(entry) = entry_of(owner, &text(evt, "session_key").await?).await? else {
        return Ok(None);
    };
    let chat = route_owner(owner, &entry).await?;
    let rows = rows_of(owner, &chat, false).await?;
    let heads = heads(&rows).await?;
    let mut queue: Vec<_> = heads
        .iter()
        .enumerate()
        .filter(|(_, row)| row.is_queued())
        .collect();
    let route: Value = entry.field("session_key").await?;
    let program = text(evt, "session_id").await?.into();
    let mut skip: Vec<Value> = Vec::new();
    while let Some((place, _)) = queue.pop_if(|(_, row)| row.is_tick(&program, &route)) {
        let row = must(rows.item(place).await?)?;
        skip.push(row.field("admission_id").await?);
    }
    let Some((place, last)) = queue.pop() else {
        return Ok(None);
    };
    let is_result = parts_of(&last.request).is_some_and(|parts| parts[0] == "completion");
    if last.principal != principal(&route) || !is_result {
        return Ok(None);
    }
    let row = must(rows.item(place).await?)?;
    let known = descriptor(&row.field("payload").await?);
    let data: Dictionary = event.field("metadata").await?;
    let category = |data: &Dictionary| match data.named("notification_category") {
        Some(category) => category.clone(),
        None => "result".into(),
    };
    if category(&known) != category(&data)
        || known.value("display_kind") != data.value("display_kind")
    {
        return Ok(None);
    }
    let shape = "gateway.session_authority:admission_row";
    let mut row: Dictionary = owner.function(shape, [row]).await?;
    row.put("_skip", skip);
    Ok(Some(json!(row)))
}

/// How the text of more than one result starts.
const MANY: (&str, &str) = (
    "[IMPORTANT: ",
    " background process results arrived while this session was busy.",
);
const HOW: &str = " Treat them as one batch and give one consolidated response; preserve failures and \
                   actionable results.]";

/// Puts the text of the result that waits before the text of the new one.
async fn fold(event: &Live<'_>, waiting: &Dictionary, identity: &str) -> Done<()> {
    let content = waiting.value("payload");
    let known = descriptor(&content);
    let mut data: Dictionary = event.field("metadata").await?;
    let list = |ids: Option<&Value>, own: Value| {
        let ids = ids.and_then(members).cloned();
        ids.unwrap_or_else(|| vec![own])
    };
    let mut ids = list(known.some("identities"), waiting.value("request_id"));
    ids.extend(list(data.some("automation_identities"), identity.into()));
    let mut ids: Vec<String> = ids.iter().map(str_of).collect();
    ids.sort_unstable();
    ids.dedup();
    let end = "gateway.run_notifications:INTERNAL_NOTIFICATION_FOOTER";
    let end: String = event.other(end).field("").await?;
    let old = Dictionary::or_empty(Some(&content)).value("text");
    let new: String = event.field("text").await?;
    let parts = [
        format!("{}{}{}{HOW}", MANY.0, ids.len(), MANY.1),
        body(&str_of(&old), &end).to_owned(),
        body(&new, &end).to_owned(),
    ];
    let mark = "gateway.run_notifications:_mark_internal_notification";
    let text: Value = event.function(mark, [parts.join("\n\n")]).await?;
    event.set("text", text).await?;
    if data.has("display_text") {
        let show = "agent.completion_notices.rendering:process_completion_display_text";
        let rows = vec![json!({}); ids.len()];
        let line: Value = event.function(show, [rows]).await?;
        data.put("display_text", line);
        event
            .put("metadata", "display_text", data.value("display_text"))
            .await?;
    }
    event.put("metadata", "automation_identities", ids).await
}

/// The text of a result without the lines that the gateway puts around it.
fn body<'a>(text: &'a str, end: &str) -> &'a str {
    let text = text.trim_end();
    let text = text.strip_suffix(end).unwrap_or(text).trim_end();
    let rest = || {
        let rest = text.strip_prefix(MANY.0)?;
        let rest = rest.trim_start_matches(|letter: char| letter.is_ascii_digit());
        let (_, rest) = rest.strip_prefix(MANY.1)?.split_once(']')?;
        rest.strip_prefix("\n\n")
    };
    rest().unwrap_or(text)
}

/// The note that goes into the chat. It takes the output of the note that still waits. There is none when the program
/// is already over.
async fn prepare<'a>(run: &Live<'a>, event: &Live<'a>) -> Done<Option<Live<'a>>> {
    let own = Ok(Some(event.clone()));
    let Some(owner) = active(run).await? else {
        return own;
    };
    let route = text(event, "session_key").await?;
    let Some(entry) = entry_of(&owner, &route).await? else {
        return own;
    };
    let chat = route_owner(&owner, &entry).await?;
    let program = text(event, "session_id").await?;
    let args = (run, &owner, &chat, event);
    let is_over: Value = in_worker(&run.other(COMPLETED), "", args).await?;
    if is_true(&is_over) {
        let id = shown(&event.call("get", ["event_id"]).await?);
        tracing::debug!(
            "Dropped heartbeat {id} of process {program}: its completion is already admitted"
        );
        return Ok(None);
    }
    let route: Value = entry.field("session_key").await?;
    let find = storage(&owner).await?.part("admissions.find").await?;
    let named = json!({
        "principal_id": principal(&route),
        "session_id": chat,
        "request_id": producer(run, event).await?,
    });
    let known = run
        .other("asyncio:to_thread")
        .make_named("", [find], named)
        .await?;
    if let Some(known) = known
        && known.is_true().await?
    {
        // This note is there already, and only its answer was lost.
        return Ok(None);
    }
    let rows = rows_off_loop(&owner, &chat).await?;
    let program = program.into();
    let heads = heads(&rows).await?;
    let place = heads.iter().position(|row| row.is_tick(&program, &route));
    let Some(place) = place else {
        return own;
    };
    let row = must(rows.item(place).await?)?;
    let [content, id] = attributes(&row, ["payload", "admission_id"]).await?;
    let earlier = descriptor(&content).value("tick");
    let Some(earlier) = Dictionary::of(&earlier) else {
        return own;
    };
    let joined: Value = run.function(JOIN, (earlier, event)).await?;
    let next = event.other("builtins:dict").part_of("", [event]).await?;
    tell(&next, "update", [joined]).await?;
    next.put("", "_replaces", id).await?;
    Ok(Some(next))
}

/// The end of a program is in the chat, so its notes that still wait go away. An error here only gives a line in the
/// log, because the end is already there.
async fn withdraw(run: &Live<'_>, event: &Live<'_>) -> Done<()> {
    let work = async {
        let Some(owner) = active(run).await? else {
            return Ok(());
        };
        let route = text(event, "session_key").await?;
        let Some(entry) = entry_of(&owner, &route).await? else {
            return Ok(());
        };
        let mut ids = vec![Value::from(producer(run, event).await?)];
        let others: Value = event.call("get", ["_automation_identities"]).await?;
        ids.extend(members(&others).into_iter().flatten().cloned());
        let ends = ids.iter().filter_map(parts_of);
        let ends = ends.filter(|parts| parts.len() > 1 && parts[0] == "completion");
        let programs: Vec<Value> = ends.map(|mut parts| parts.swap_remove(1)).collect();
        let chat = route_owner(&owner, &entry).await?;
        let rows = rows_off_loop(&owner, &chat).await?;
        let route: Value = entry.field("session_key").await?;
        for (place, row) in heads(&rows).await?.iter().enumerate() {
            if programs.iter().any(|program| row.is_tick(program, &route)) {
                take_back(&owner, &must(rows.item(place).await?)?).await?;
            }
        }
        Ok(())
    };
    if let Err(error) = except(work.await)? {
        let id = shown(&event.call("get", ["session_id"]).await?);
        tracing::warn!(
            "Could not withdraw the waiting heartbeats of finished process {id}: {}",
            error.text()
        );
    }
    Ok(())
}

/// Whether the chat has the end of this program already.
async fn is_over(run: &Live<'_>, owner: &Live<'_>, chat: &Value, event: &Live<'_>) -> Done<bool> {
    let [id, start]: [Value; 2] = values(event, &["session_id", "started_at"]).await?;
    let end = json!({"type": "completion", "session_id": id, "started_at": start});
    let Some(known) = run.make("_completion_delivery_identity", [end]).await? else {
        return Ok(false);
    };
    let identity = encoded(&known).await?;
    let store = storage(owner).await?;
    let named = json!({"session_id": chat, "request_id": identity});
    let found = store.make_named("admissions.match", (), named).await?;
    if let Some(found) = found
        && found.is_true().await?
    {
        return Ok(true);
    }
    let rows = rows_of(owner, chat, true).await?;
    let all = contents(&rows, None).await?;
    Ok(all.iter().any(|content| admits(content, &identity)))
}

/// Takes a message of the gateway itself out of the queue. The answer is `false` when it started before.
async fn take_back(owner: &Live<'_>, row: &Live<'_>) -> Done<bool> {
    let [who, chat, id] =
        attributes(row, ["principal_id", "target_session_id", "admission_id"]).await?;
    let profile: Value = owner.field("profile_id").await?;
    let rights = ["session:submit", "session:control", "session:operator"];
    let rights = Set {
        items: rights.to_vec(),
        is_frozen: true,
    };
    let actor = made(
        "gateway.session_contract:SessionActor",
        &(who, &profile, rights, "producer-withdraw"),
    );
    let place = made("gateway.session_automation:SessionRef", &(profile, chat));
    match owner.part_of("cancel_queued", (actor, place, id)).await {
        Err(error) if is_a(owner, &error, &[REFUSAL]).await? => Ok(false),
        receipt => Ok(receipt?.field::<Value>("outcome").await? == "cancelled"),
    }
}
