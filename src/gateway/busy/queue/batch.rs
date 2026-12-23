//! Messages that wait in the queue and can run as one turn. The rows in the database stay as they are until the turn
//! begins. A command, a task of a room and another sender always end a batch.

use serde_json::{Map, Value, json};

use super::{
    hold::Held,
    input::{Input, field_is},
};
use crate::gateway::{
    busy::{Step, session_of},
    commands::step::{is_a, refusal},
    rules::{
        Call, Rule,
        live::Live,
        macros::{answer, flow, plain},
        values::{Dict, Tuple, is_true, is_word},
    },
};

pub(super) const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_queue_batch:_viewer_key",
        &[],
        |call, row: Dict| viewer_key(Input::of(&row.0)?)?
    ),
    flow!(
        "gateway.session_queue_batch:_native_key",
        |call, row: Dict| async {
            native_key(&Live::argument(call, "live"), readable(&row.0)?).await
        }
    ),
    flow!(
        "gateway.session_queue_batch:_kind",
        |call, row: Dict| async {
            let live = Live::argument(call, "live");
            let kind = kind_of(&live, readable(&row.0)?).await?;
            Ok(kind.map(|items| Tuple { items }))
        }
    ),
    flow!(
        "gateway.session_queue_batch:_validate",
        |call, row: Dict| async {
            let chat = Chat::of(call);
            chat.check(&row.0).await
        }
    ),
    flow!("gateway.session_queue_batch:ready_batch", |call,
                                                      pending: Vec<
        Dict,
    >| async {
        Chat::of(call).batch(pending).await
    }),
    plain!(
        "gateway.session_queue_batch:_join",
        &[],
        |call, rows: Vec<Dict>, api: bool| {
            let rows: Option<Vec<_>> = rows.iter().map(|row| Input::of(&row.0)).collect();
            join(&rows?, api)?
        }
    ),
    plain!(
        "gateway.session_queue_batch:compile_claim",
        &[],
        |call, claim: Value, batch: Value| {
            if is_true(&claim) && is_true(&batch) {
                let claim: Dict = call.get("claim")?;
                let batch: Vec<Dict> = call.get("batch")?;
                json!(together(claim.0, &batch)?)
            } else {
                claim
            }
        }
    ),
    flow!(
        "gateway.session_queue_batch:unknown_group",
        |call, admission_id: Value, generation: Value| async {
            let (store, near) = (Live::argument(call, "store"), Live::argument(call, "ref"));
            unknown_group(&store, &near, &admission_id, &generation).await
        }
    ),
    flow!(
        "gateway.session_queue_batch:_refresh_resumes",
        |call, rows: Vec<Dict>| async { refresh_goals(call, rows).await }
    ),
    flow!(
        "gateway.session_queue_batch:claim_ready",
        |call, prepared: Option<Dict>, batch: Vec<Dict>| async {
            claim(call, prepared, batch).await
        }
    ),
    Rule::flow(CLAIM, &[], |call| {
        Box::pin(async move { answer(claim_now(&call).await) })
    }),
    Rule::flow(STAMP, &[], |call| {
        Box::pin(async move { answer(stamp(&call).await) })
    })
    .in_step(),
];

const CLAIM: &str = "gateway.session_queue_batch:claim_ready.<locals>.<lambda>";
const STAMP: &str = "gateway.session_queue_batch:claim_ready.<locals>.stamp";

/// A row without a payload breaks the function of Hermes too.
fn readable(row: &Map<String, Value>) -> Step<Input<'_>> {
    Input::of(row).ok_or_else(|| refusal("invalid_params"))
}

/// What two messages of a client must have in common, or a null for a message that runs alone. `None` means that only
/// Python can read the row.
fn viewer_key(input: Input<'_>) -> Option<Value> {
    let payload = input.payload;
    let is_alone = !input.is_from_viewer()?
        || ["finite", "unattended", "hermes_launched"]
            .iter()
            .any(|name| payload.get(*name).is_some_and(is_true))
        || payload.contains_key("kanban_card_v1")
        || is_command(input.text()?)
        // A quote belongs to its own message.
        || input.true_note("display_v1", "kind").is_some()
        || input.true_note("display_v1", "reply_to").is_some()
        || input.note("cli_turn_v1", "model_override").is_some();
    if is_alone {
        return Some(Value::Null);
    }
    let items = [
        input.row.get("principal_id"),
        payload.get("local_operator_v1"),
        payload.get("surface_v1"),
        input.note("cli_turn_v1", "turn_author"),
        input.note("cli_turn_v1", "clarify_batch"),
    ];
    Some(json!({"$tuple": items}))
}

fn is_command(text: &str) -> bool {
    crate::gateway::python::strip(text).starts_with('/')
}

fn without(from: &Map<String, Value>, names: [&str; 2]) -> Map<String, Value> {
    from.iter()
        .filter(|(name, _)| !names.contains(&name.as_str()))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The same for a message of a chat app. Most adapters answer to one message, so only messages with the same
/// destination of the answer go together, for example in a topic of a group.
async fn native_key(live: &Live<'_>, input: Input<'_>) -> Step<Option<Value>> {
    let native = input.payload.get("native_text_v1");
    let Some(native) = native
        .and_then(Value::as_object)
        .filter(|note| !note.is_empty())
    else {
        return Ok(None);
    };
    let is_alone = ["webhook_delivery", "media", "message_type"]
        .iter()
        .any(|name| native.contains_key(*name));
    if is_alone || is_command(input.text().unwrap_or_default()) {
        return Ok(None);
    }
    let event = native.get("event").and_then(Value::as_object);
    let event = event.ok_or_else(|| refusal("invalid_params"))?;
    let mut fields = event.clone();
    fields.insert("source".to_owned(), json!(live.child("source").await?));
    let message = live
        .other("types:SimpleNamespace")
        .part_of_named("", (), Value::Object(fields))
        .await?;
    let answers_to: Value = live
        .function("gateway.platforms.base:_reply_anchor_for_event", [message])
        .await?;
    Ok(Some(json!(Tuple {
        items: (
            input.row.get("principal_id"),
            answers_to,
            without(native, ["timestamp", "event"]),
            without(event, ["message_id", "platform_update_id"]),
        )
    })))
}

/// The results that a chat can also get as a note, without a turn.
pub(super) const NOTED: [&str; 4] = [
    "async_delegation",
    "completion",
    "watch_match",
    "watch_disabled",
];

/// The program that made the message: the first word of its identity.
pub(super) fn producer_of(identity: Option<&Value>) -> Option<Value> {
    let identity: Value = serde_json::from_str(identity?.as_str()?).ok()?;
    match identity {
        Value::Array(parts) => parts.into_iter().next(),
        Value::String(text) => text.chars().next().map(|first| first.to_string().into()),
        _ => None,
    }
}

fn is_local(app: &Value) -> bool {
    app.get("v").is_some_and(|app| app == "local")
}

/// Whether the message is a `prompt` of a person or the `result` of a program, and what it must have in common with
/// the next one. `None` is a message that runs alone.
async fn kind_of(live: &Live<'_>, input: Input<'_>) -> Step<Option<(&'static str, Value)>> {
    let app: Value = live.field("source.platform").await?;
    if let Some(note) = input.automation() {
        let producer = producer_of(note.get("identity"));
        if !producer.is_some_and(|name| NOTED.iter().any(|noted| name == *noted)) {
            return Ok(None);
        }
        // Without a viewer this one can become a note, and a note has no turn.
        let wakes = ["resumes_parent", "wakes_parent"];
        let wakes = wakes
            .iter()
            .any(|name| note.get(*name).is_some_and(is_true));
        if is_local(&app) && !wakes && !live.is_on("subscribers").await? {
            return Ok(None);
        }
        let key = json!(Tuple {
            items: (
                input.row.get("principal_id"),
                note.get("turn_author"),
                input.note("native_text_v1", "source"),
            )
        });
        return Ok(Some(("result", key)));
    }
    let key = if is_local(&app) {
        let key = viewer_key(input).ok_or_else(|| refusal("invalid_params"))?;
        (!key.is_null()).then_some(key)
    } else {
        native_key(live, input).await?
    };
    Ok(key.map(|key| ("prompt", key)))
}

/// A chat with a queue in the database.
struct Chat<'a> {
    owner: Live<'a>,
    /// The name of the chat.
    near: Live<'a>,
    live: Live<'a>,
}

impl<'a> Chat<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            owner: Live::argument(call, "authority"),
            near: Live::argument(call, "ref"),
            live: Live::argument(call, "live"),
        }
    }

    /// Whether the sender may still write into this chat.
    async fn check(&self, row: &Map<String, Value>) -> Step<()> {
        let payload = readable(row)?.payload;
        let (owner, near) = (&self.owner, &self.near);
        if payload.contains_key("native_text_v1") {
            let source = self.live.child("source").await?;
            let gateway = owner.part("runner").await?;
            let target: Value = owner.call("physical_target", [near]).await?;
            let adapter = gateway.make("_adapter_for_source", [&source]).await?;
            let known = (&gateway, payload, target, source, adapter);
            let check = "gateway.session_envelope:check_native_route";
            owner.function::<Value>(check, known).await?;
        } else {
            let check = if payload.contains_key("local_automation_v1") {
                "gateway.session_automation:check_local_automation"
            } else {
                "gateway.session_operator:check_local_input"
            };
            owner.function::<Value>(check, (owner, near, row)).await?;
        }
        Ok(())
    }

    /// The messages at the front of the queue that run together. A message that may not run ends the batch. It has
    /// its own turn later, with its own answer.
    async fn batch(&self, pending: Vec<Dict>) -> Step<Vec<Map<String, Value>>> {
        let queued = pending.into_iter().map(|Dict(row)| row);
        let queued: Vec<_> = queued
            .filter(|row| field_is(row, "status", "queued"))
            .collect();
        // A correction runs alone, wherever it is.
        let is_corrected = queued.iter().any(|row| field_is(row, "intent", "redirect"));
        if is_corrected || queued.len() < 2 {
            return Ok(Vec::new());
        }
        let app: Value = self.live.field("source.platform").await?;
        if app.get("v").is_some_and(|app| app == "api_server") {
            return Ok(Vec::new());
        }
        let mut batch = Vec::new();
        let mut keys: Vec<(&str, Value)> = Vec::new();
        let mut size = 0;
        for row in queued {
            let input = readable(&row)?;
            let Some((name, key)) = kind_of(&self.live, input).await? else {
                break;
            };
            if Held::of(&self.live).await?.has(input.row.get("request_id")) {
                break;
            }
            match keys.iter().find(|(known, _)| *known == name) {
                Some((_, known)) if *known != key => break,
                Some(_) => {}
                None => {
                    if !keys.is_empty() && !self.takes_both_kinds(&app).await? {
                        break;
                    }
                    keys.push((name, key));
                }
            }
            if !batch.is_empty() {
                let check = "gateway.session_queue_batch:_validate";
                let known = (&self.owner, &self.near, &self.live, &row);
                let done: Step<()> = self.owner.function(check, known).await;
                if !self.is_fine(done).await? {
                    break;
                }
            }
            if let Some(files) = input
                .payload
                .get("attachments_v1")
                .filter(|files| is_true(files))
            {
                let files = files.get("media").and_then(Value::as_array);
                let sizes = files.into_iter().flatten();
                size += sizes
                    .filter_map(|file| file.get("size")?.as_i64())
                    .sum::<i64>();
                let check = "gateway.session_ingress_media:validate_media_batch_size";
                let done: Step<Value> = self.owner.function(check, [[size]]).await;
                if !self.is_fine(done.map(drop)).await? {
                    break;
                }
            }
            batch.push(row);
        }
        if batch.len() < 2 {
            batch.clear();
        }
        Ok(batch)
    }

    /// Whether the text of a person and the result of a program can be one turn. The answer in a chat app belongs to
    /// one message, and a chat that the person closed gets its results as notes.
    async fn takes_both_kinds(&self, app: &Value) -> Step<bool> {
        if !is_local(app) {
            return Ok(false);
        }
        if self.live.is_on("subscribers").await? {
            return Ok(true);
        }
        let is_closed = "gateway.session_completion_notes:_closed_by_user";
        let session = session_of(&self.near).await?;
        let is_closed: Value = self
            .owner
            .function(is_closed, (&self.owner, session))
            .await?;
        Ok(!is_true(&is_closed))
    }

    async fn is_fine(&self, checked: Step<()>) -> Step<bool> {
        match checked {
            Ok(()) => Ok(true),
            Err(error) if is_a(&self.owner, &error, REFUSED).await? => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// The texts as one. When a person and a program wrote them, each one gets a title.
fn join(rows: &[Input<'_>], is_for_api: bool) -> Option<String> {
    let is_mixed = rows.iter().any(|row| row.automation().is_some())
        && rows.iter().any(|row| row.automation().is_none());
    let texts = rows.iter().map(|row| {
        let api = row.note("cli_turn_v1", "api_text").filter(|_| is_for_api);
        let text = match api {
            Some(text) => text.as_str()?,
            None => row.text()?,
        };
        Some(if !is_mixed {
            text.to_owned()
        } else if row.automation().is_some() {
            format!("[Internal notification, not user input]\n{text}")
        } else {
            format!("[User message]\n{text}")
        })
    });
    let texts: Option<Vec<_>> = texts.collect();
    Some(texts?.join("\n\n"))
}

/// The row that runs, with the texts and the files of the whole batch.
fn together(mut claim: Map<String, Value>, batch: &[Dict]) -> Option<Map<String, Value>> {
    let rows: Option<Vec<_>> = batch.iter().map(|row| Input::of(&row.0)).collect();
    let rows = rows?;
    let of_people = rows.iter().filter(|row| row.automation().is_none());
    let of_people: Vec<_> = of_people.copied().collect();
    let first = of_people.first().or_else(|| rows.first())?;
    let mut payload = first.payload.clone();
    payload.insert("text".to_owned(), join(&rows, false)?.into());
    if of_people.is_empty() {
        merge_results(&mut payload, &rows)?;
    } else {
        let has_api_text = |row: &Input<'_>| row.note("cli_turn_v1", "api_text").is_some();
        if of_people.iter().any(has_api_text) {
            let turn = payload.entry("cli_turn_v1").or_insert_with(|| json!({}));
            let text = join(&rows, true)?.into();
            turn.as_object_mut()?.insert("api_text".to_owned(), text);
        }
        let files = of_people.iter();
        let files: Vec<_> = files
            .filter_map(|row| row.payload.get("attachments_v1"))
            .collect();
        if !files.is_empty() {
            let mut all = Map::new();
            for name in ["media", "media_types"] {
                let mut parts = Vec::new();
                for file in &files {
                    parts.extend(file.get(name)?.as_array()?.iter().cloned());
                }
                all.insert(name.to_owned(), parts.into());
            }
            payload.insert("attachments_v1".to_owned(), all.into());
        }
    }
    let followers = rows.iter().skip(1).map(|row| row.row.get("admission_id"));
    let followers: Option<Vec<_>> = followers.collect();
    let texts = of_people.iter().map(|row| {
        let items = (row.row.get("seq")?, row.payload.get("text")?);
        Some(Tuple { items })
    });
    let texts: Option<Vec<_>> = texts.collect();
    let mut submissions = Vec::new();
    for row in &of_people {
        if row.is_from_viewer()? {
            submissions.push(row.row.get("request_id")?);
        }
    }
    let notes = [
        ("batch_ids", json!(Tuple { items: followers? })),
        ("goal_reply", json!(Tuple { items: texts? })),
        ("submission_ids", json!(submissions)),
    ];
    claim.insert("payload".to_owned(), payload.into());
    claim.extend(notes.map(|(name, value)| (name.to_owned(), value)));
    Some(claim)
}

/// Makes one note of the notes of all results.
fn merge_results(payload: &mut Map<String, Value>, rows: &[Input<'_>]) -> Option<()> {
    let notes: Option<Vec<_>> = rows.iter().map(|row| row.automation()).collect();
    let notes = notes?;
    let mut identities = Vec::new();
    for note in &notes {
        match note.get("identities") {
            Some(all) => {
                let all = all.as_array()?.iter().map(Value::as_str);
                identities.extend(all.collect::<Option<Vec<_>>>()?);
            }
            None => identities.push(note.get("identity")?.as_str()?),
        }
    }
    identities.sort_unstable();
    identities.dedup();
    let has = |note: &Map<String, Value>, name| note.get(name).is_some_and(is_true);
    let is_local = payload.get("local_automation_v1").is_some_and(is_true);
    let merged = if is_local {
        payload.get_mut("local_automation_v1")?
    } else {
        payload.get_mut("native_text_v1")?.get_mut("automation")?
    };
    let merged = merged.as_object_mut()?;
    merged.insert("identities".to_owned(), json!(identities));
    if merged.contains_key("display_kind") {
        let text = format!("{} background results", identities.len());
        merged.insert("display_text".to_owned(), text.into());
    }
    let category = |note: &&Map<String, Value>| note.get("notification_category").cloned();
    if notes
        .iter()
        .any(|note| category(note) != Some(json!("diagnostic")))
    {
        merged.shift_remove("notification_category");
    }
    for flag in ["resumes_parent", "wakes_parent"] {
        if notes.iter().any(|note| has(note, flag)) {
            merged.insert(flag.to_owned(), true.into());
        }
    }
    // A failed delegation wakes its chat only a few times. A good result in the same batch has no such limit.
    let is_good =
        |note: &&&Map<String, Value>| has(note, "resumes_parent") && !has(note, "wakes_parent");
    if notes.iter().any(|note| is_good(&note)) {
        merged.shift_remove("wakes_parent");
    }
    Some(())
}

/// The rows that ran together with this one when the gateway ended. To drop one of them drops them all.
async fn unknown_group<'a>(
    store: &Live<'a>,
    near: &Live<'_>,
    id: &Value,
    run: &Value,
) -> Step<Vec<Live<'a>>> {
    let of_chat = json!({"session_id": session_of(near).await?});
    let rows = store
        .part_of_named("aio.admissions.list", (), of_chat)
        .await?;
    let names = ["status", "generation", "admission_id", "owner_epoch"];
    let facts: Vec<(Value, Value, Value, Value)> =
        crate::gateway::delivery::objects::fields_of(&rows, &names).await?;
    let is_member =
        |fact: &(Value, Value, Value, Value)| is_word(&fact.0, "unknown") && fact.1 == *run;
    let asked = facts.iter().find(|fact| is_member(fact) && fact.2 == *id);
    let mut group = Vec::new();
    if let Some(asked) = asked {
        for (index, fact) in facts.iter().enumerate() {
            if is_member(fact) && fact.3 == asked.3 {
                group.extend(rows.item(index).await?);
            }
        }
    }
    Ok(group)
}

fn turn_of(row: &mut Map<String, Value>) -> Option<&mut Map<String, Value>> {
    row.get_mut("payload")?
        .get_mut("cli_turn_v1")?
        .as_object_mut()
}

/// Writes the texts of `/goal resume` again, because the goal can be another one now. When it is over, the answer is
/// the number of the row that must not run.
async fn refresh_goals(call: &Call, mut rows: Vec<Dict>) -> Step<Value> {
    let (owner, near) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
    );
    let store = Live::argument(call, "store");
    let home: Value = owner.field("profile_id").await?;
    let home = owner.other("pathlib:Path").part_of("", [home]).await?;
    let profile = owner.other("gateway.run:_profile_runtime_scope");
    let work = async {
        let target = "gateway.session_ancillary:physical_target";
        let target: Value = owner.function(target, (&owner, &near)).await?;
        let session: Value = store.call("lineage.tip", [target]).await?;
        let goals = owner.other("hermes_cli.goals:GoalManager");
        let goals = goals.part_of("", [session]).await?;
        for Dict(row) in &mut rows {
            let token = turn_of(row).and_then(|turn| turn.shift_remove("goal_resume"));
            let Some(token) = token.filter(is_true) else {
                continue;
            };
            let input = readable(row)?;
            let has_files = input.payload.get("attachments_v1").is_some_and(is_true);
            let original = input.text().unwrap_or_default().to_owned();
            let text: Option<String> = owner
                .other("hermes_cli.goal_command:refresh_resume")
                .call_named("", (&goals, &original, token), json!({"media": has_files}))
                .await?;
            let Some(text) = text else {
                return Ok(Some(row.get("admission_id").cloned().unwrap_or_default()));
            };
            if let Some(turn) = turn_of(row)
                && let Some(rest) = turn.get("api_text").and_then(Value::as_str)
                && let Some(rest) = rest.strip_prefix(&original)
            {
                let rest = format!("{text}{rest}");
                turn.insert("api_text".to_owned(), rest.into());
            }
            if let Some(payload) = row.get_mut("payload").and_then(Value::as_object_mut) {
                payload.insert("text".to_owned(), text.into());
            }
        }
        Ok(None)
    };
    let scope = json!({"hydrate_secrets": false});
    let refused = profile.within_named("", [home], scope, work).await?;
    if let Some(refused) = refused {
        return Ok(refused);
    }
    let first = rows.first().map_or_default(|row| row.0.clone());
    if rows.len() < 2 {
        return Ok(first.into());
    }
    let all = together(first, &rows).ok_or_else(|| refusal("invalid_params"))?;
    Ok(all.into())
}

/// Starts exactly the rows that were checked. `false` means that the queue changed, so the caller looks again.
async fn claim(call: &Call, mut prepared: Option<Dict>, batch: Vec<Dict>) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let (store, near) = (Live::argument(call, "store"), Live::argument(call, "ref"));
    let live = Live::argument(call, "live");
    let resumes = |row: &Map<String, Value>| {
        Input::of(row).is_some_and(|row| row.true_note("cli_turn_v1", "goal_resume").is_some())
    };
    let is_resumed = match &prepared {
        Some(row) if batch.is_empty() => resumes(&row.0),
        Some(_) => batch.iter().any(|row| resumes(&row.0)),
        None => false,
    };
    if is_resumed {
        let rows: Vec<_> = if batch.is_empty() {
            prepared.iter().map(|row| &row.0).collect()
        } else {
            batch.iter().map(|row| &row.0).collect()
        };
        let refresh = owner.other("gateway.session_queue_batch:_refresh_resumes");
        let done: Value = owner
            .function("asyncio:to_thread", (refresh, &owner, &store, &near, rows))
            .await?;
        match done {
            Value::Object(row) => prepared = Some(Dict(row)),
            row => {
                owner
                    .call::<Value>("_refuse_head", (&near, row, "stale_goal_resume"))
                    .await?;
                return Ok(false.into());
            }
        }
    }
    // A message that comes after this can be too late for the claim.
    live.set("rescan", false).await?;
    let prepared = prepared.map(|row| row.0);
    let of_prepared = |name: &str| prepared.as_ref().and_then(|row| row.get(name)).cloned();
    let followers = of_prepared("batch_ids").unwrap_or(json!({"$tuple": []}));
    let known = json!({
        "authority": owner, "store": store, "ref": near,
        "head": of_prepared("admission_id"), "followers": followers,
    });
    let work = owner.callback(CLAIM, known, &[]).await?;
    let texts: Vec<_> = batch.iter().map(|row| row.0.get("request_id")).collect();
    let known = json!({
        "authority": owner, "store": store, "ref": near, "live": live, "resumes": is_resumed,
        "prepared": prepared, "requests": texts, "followers": followers,
    });
    let then = owner.callback(STAMP, known, &["claimed"]).await?;
    let named = json!({"then": then, "runner": store.part("aio.call").await?});
    owner
        .other("gateway.session_runtime_workers:tracked_write")
        .call_named("", (&owner, work), named)
        .await
}

/// The write itself, in the thread of the database.
async fn claim_now(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "authority");
    let session = session_of(&Live::argument(call, "ref")).await?;
    let head: Value = call.get("head").unwrap_or_default();
    let mut named = json!({
        "epoch": owner.field::<Value>("epoch").await?, "session_id": session,
        "gate": owner.make("gate_refusal", ()).await?, "head": head,
    });
    let followers: Value = call.get("followers").unwrap_or_default();
    if is_true(&followers) {
        named["batch"] = followers;
    }
    let store = Live::argument(call, "store");
    store.make_named("admissions.claim", (), named).await
}

/// Marks the claimed rows as running, in the same step of the event loop as the end of the write. When the gateway
/// began to stop, or the person stopped the chat in the meantime, the rows go back to the queue.
async fn stamp(call: &Call) -> Step<Value> {
    let owner = Live::argument(call, "authority");
    let (store, near) = (Live::argument(call, "store"), Live::argument(call, "ref"));
    let live = Live::argument(call, "live");
    let claimed: Value = call.get("claimed").unwrap_or_default();
    let requests: Vec<Value> = call.get("requests").unwrap_or_default();
    let has_batch = !requests.is_empty();
    let prepared: Option<Dict> = call.get("prepared").unwrap_or_default();
    let prepared = prepared.unwrap_or_default().0;
    let of_prepared = |name: &str| prepared.get(name).cloned().unwrap_or_default();
    let is_claimed = is_true(&claimed);
    let mut row = claimed;
    if is_claimed {
        let claimed = Live::argument(call, "claimed");
        if let Err(error) = owner.call::<Value>("_require_admission_open", ()).await {
            if is_a(&owner, &error, REFUSED).await? {
                owner
                    .call::<Value>("_return_claim", (&store, claimed))
                    .await?;
            }
            return Err(error);
        }
        let request: Value = claimed.field("request_id").await?;
        let held = Held::of(&live).await?;
        if held.has(Some(&request)) || requests.iter().any(|id| held.has(Some(id))) {
            owner
                .call::<Value>("_return_claim", (&store, claimed))
                .await?;
            owner.call::<Value>("_publish_pending", [&near]).await?;
            return Ok("held".into());
        }
        let to_row = "gateway.session_authority:admission_row";
        row = owner.function(to_row, [&claimed]).await?;
        if let Some(row) = row.as_object_mut() {
            if has_batch {
                let mut members = Vec::new();
                for member in claimed.part("batch").await?.items().await? {
                    members.push(owner.function::<Value>(to_row, [member]).await?);
                }
                let followers: Value = call.get("followers").unwrap_or_default();
                for (name, value) in [
                    ("payload", of_prepared("payload")),
                    ("batch_ids", followers),
                    ("goal_reply", of_prepared("goal_reply")),
                    ("batch_rows", members.into()),
                    ("submission_ids", of_prepared("submission_ids")),
                ] {
                    row.insert(name.to_owned(), value);
                }
            } else if call.get("resumes") == Some(true) {
                row.insert("payload".to_owned(), of_prepared("payload"));
            }
        }
    }
    owner.call("_stamp_claim", (near, live, row)).await
}
