//! `/rollback` and `/diff session` of a terminal: the files of the project as they were before a turn. The program
//! writes such a checkpoint before the agent changes a file.

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{plain, split_lines, text},
        step::{Step, each, is_a, new, refusal},
    },
    Params, in_thread,
    keep::{Request, filled, given, messages, store},
};
use crate::gateway::{
    python::first_letters,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(ROLLBACK, |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        rollback(&request, &call.get::<String>("kind")?).await
    })
    .in_step(),
    function!(RUN, |call| {
        let run = Run {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            policy: Live::argument(&call, "policy"),
            task: call.get("task_id")?,
            settings: call.get("kwargs")?,
            params: call.get("params")?,
        };
        let kind: String = call.get("kind")?;
        run.answer(&kind).await
    }),
    function!(CHANGES, |call| {
        let store = Live::argument(&call, "mgr");
        changes(&store, &call.get("cwd")?, call.get("refusal")?).await
    }),
    Rule::plain("gateway.session_tui_ops:_wire_bytes", &[], |call| {
        Some(wire_bytes(&call.get::<String>("text")?).into())
    }),
    Rule::plain("gateway.session_tui_ops:_fit_frame", &[], |call| {
        let text: String = call.get("text")?;
        Some(fit(&text, call.get("budget")?).into())
    }),
    function!("gateway.session_tui_ops:_rewind_last_turn", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        let taken = call.get("taken").unwrap_or_default();
        take_back_turn(&client, &chat, taken).await
    })
    .in_step(),
];

/// What a client can ask for, such as `rollback.list`.
pub(super) const KINDS: [&str; 4] = ["list", "diff", "restore", "session_diff"];
pub(super) const ROLLBACK: &str = "gateway.session_tui_ops:rollback";
const RUN: &str = "gateway.session_tui_ops:rollback.<locals>.run";
const CHANGES: &str = "gateway.session_tui_ops:_session_diff";
/// The size of an answer with all changes of a chat: half of what a client accepts in one message.
const MOST_BYTES: usize = 4 * 1024 * 1024;

fn is_id(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}

/// Refuses a request with a wrong kind of value. The names of its parameters have their own check.
fn check_values(params: &Params, kind: &str) -> Step<()> {
    let is_text = |name: &str| params.get(name).is_none_or(Value::is_string);
    let is_good = is_text("hash")
        && is_text("file_path")
        && params.get("hash").is_none_or(is_true)
        && (params.contains_key("hash") || !["diff", "restore"].contains(&kind))
        && given(params, "all").is_none_or(Value::is_boolean)
        && given(params, "undo_since").is_none_or(Value::is_number)
        && given(params, "undo_message_id").is_none_or(is_id);
    if is_good {
        Ok(())
    } else {
        Err(refusal("invalid_params"))
    }
}

async fn rollback(request: &Request<'_>, kind: &str) -> Step<Value> {
    let (client, chat, params) = (&request.client, &request.chat, &request.params);
    check_values(params, kind)?;
    let is_restore = kind == "restore";
    let known: &[&str] = match kind {
        "list" => &["session_id", "profile", "undo_since", "undo_message_id"],
        "diff" => &["session_id", "profile", "hash"],
        "restore" => &["session_id", "profile", "hash", "file_path", "all"],
        _ => &["session_id", "profile"],
    };
    let right = if is_restore {
        "session:control"
    } else {
        "session:read"
    };
    let live = request.live(known, right).await?;
    let authority = client.part("authority").await?;
    let args = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    let policy = client.made_by("gateway.session_policy:policy_for_source", args);
    let Some(policy) = policy.await? else {
        return Err(refusal("permission_denied"));
    };
    let is_for_all = is_restore && filled(params, "file_path").is_none();
    if is_for_all {
        let state = authority.part_of("_handle", [chat]).await?;
        let state: Value = state.field("execution_state").await?;
        // One file can come back in a turn. The whole folder cannot.
        if *plain(&state) != "idle" {
            return Err(refusal("session_busy"));
        }
    }
    let task = request.target().await?;
    let named = json!({"secrets": false});
    let config = policy.part_of_named("config", [&authority], named).await?;
    let settings = "gateway.run:_checkpoint_agent_kwargs";
    let settings: Value = client.function(settings, [config]).await?;
    let known = json!({
        "authority": authority, "ref": chat, "policy": policy, "task_id": task, "kwargs": settings, "params": params,
        "kind": kind,
    });
    let run = client.callback(RUN, known, &[]).await?;
    let mut result: Value = in_thread(client, [run]).await?;
    if is_restore {
        // When the program wrote the checkpoint.
        let taken = result["taken"].take();
        result = result["result"].take();
        if is_for_all && result.get("success").is_some_and(is_true) {
            result["history_removed"] = take_back_turn(client, chat, taken).await?.into();
        }
    }
    Ok(result)
}

/// The work of a request. It reads and writes files, so it runs in another thread.
struct Run<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    policy: Live<'a>,
    task: Value,
    /// What the settings of the chat say about checkpoints.
    settings: Params,
    params: Params,
}

impl<'a> Run<'a> {
    async fn answer(&self, kind: &str) -> Step<Value> {
        let any = &self.authority;
        let store = self.store().await?;
        let folder: Value = self.policy.field("cwd").await?;
        if !is_true(&store.field("enabled").await?) {
            match kind {
                "list" => return Ok(json!({"enabled": false, "checkpoints": []})),
                "session_diff" => return Ok(json!({"enabled": false})),
                _ => {}
            }
        }
        let refused = self.why_not(&store).await?;
        if kind == "list" {
            return self.list(&store, &folder, is_true(&refused)).await;
        }
        if kind == "session_diff" {
            return any.function(CHANGES, (store, folder, refused)).await;
        }
        let find = "tui_gateway.checkpoints:_resolve_checkpoint_hash";
        let args = (&store, &folder, &self.params["hash"]);
        let target: Value = match any.function(find, args).await {
            Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => {
                if kind == "diff" {
                    return Err(refusal("invalid_checkpoint").because(&error));
                }
                return Ok(json!({"result": {"success": false, "error": error.text()}}));
            }
            target => target?,
        };
        if kind == "diff" {
            if is_true(&refused) {
                return Err(refusal("unsupported_terminal_backend"));
            }
            return show_change(&store, &folder, &target).await;
        }
        if is_true(&refused) {
            return Ok(json!({"result": {"success": false, "error": refused}}));
        }
        let taken = "agent.checkpoints.undo_hint:checkpoint_taken_at";
        let taken: Value = any.function(taken, (&folder, &target)).await?;
        let file = filled(&self.params, "file_path");
        // What a person wrote after the agent stays, unless the request says to take back all.
        let is_safe = file.is_none() && !self.params.get("all").is_some_and(is_true);
        let named = json!({"file_path": file, "safe": is_safe});
        let result: Value = store.call_named("restore", (folder, target), named).await?;
        Ok(json!({"result": result, "taken": taken}))
    }

    /// The object that has the checkpoints. The settings of the chat say how it works, not those of now.
    async fn store(&self) -> Step<Live<'a>> {
        let mut named = Map::new();
        let is_on = self
            .settings
            .get("checkpoints_enabled")
            .is_some_and(is_true);
        named.insert("enabled".to_owned(), is_on.into());
        for (name, value) in &self.settings {
            if let Some(name) = name.strip_prefix("checkpoint_") {
                named.insert(name.to_owned(), value.clone());
            }
        }
        let store = "agent.checkpoints.manager:CheckpointManager";
        self.authority
            .other(store)
            .part_of_named("", (), named.into())
            .await
    }

    /// Why the files of the chat have no checkpoint, for example because its commands run in a container.
    async fn why_not(&self, store: &Live<'_>) -> Step<Value> {
        let any = &self.authority;
        let terminal: String = self.policy.field("terminal_json").await?;
        let terminal = new("json:loads", [terminal], json!({}));
        let named = json!({"profile_home": any.field::<Value>("profile_id").await?});
        let bind = any.other("agent.runtime_scope:bind_terminal_policy");
        let bound = bind.part_of_named("", [terminal], named).await?;
        let why = "unsupported_backend_reason";
        let why = store.call::<Value>(why, [&self.task]).await;
        let reset = "terminal_backends.terminal_scope:reset_terminal_scope";
        any.function::<Value>(reset, [bound]).await?;
        why
    }

    async fn list(&self, store: &Live<'_>, folder: &Value, is_refused: bool) -> Step<Value> {
        let all: Vec<Params> = store.call("list_checkpoints", [folder]).await?;
        let get = |one: &Params, name| one.get(name).cloned().unwrap_or_else(|| "".into());
        let all = all.iter().map(|one| {
            json!({
                "hash": get(one, "hash"), "timestamp": get(one, "timestamp"), "message": get(one, "reason"),
            })
        });
        let mut list = json!({"enabled": true, "checkpoints": all.collect::<Vec<_>>()});
        if let Some(since) = given(&self.params, "undo_since").filter(|_| !is_refused) {
            let hint = self.hint(store, folder, since).await?;
            if is_true(&hint) {
                list["undo_hint"] = hint;
            }
        }
        Ok(list)
    }

    /// After `/undo`: which checkpoint takes back the files of the turns that are gone.
    async fn hint(&self, store_of_files: &Live<'_>, folder: &Value, since: &Value) -> Step<Value> {
        let any = &self.authority;
        let mut kept = Vec::new();
        if let Some(cut) = given(&self.params, "undo_message_id").and_then(Value::as_i64) {
            // The newest line that stayed is the start of the time, so a new turn does not move it.
            let target = "gateway.session_local_recovery:transcript_target";
            let target: Value = any.function(target, (any, &self.chat)).await?;
            let wanted = json!({"include_row_ids": true});
            let rows = messages(&store(any).await?, &target, wanted).await?;
            kept = rows.field::<Vec<Params>>("").await?;
            kept.retain(|row| {
                let id = row.get("_row_id").and_then(Value::as_i64);
                id.is_some_and(|id| id < cut)
            });
        }
        let start = "agent.checkpoints.undo_hint:undo_span_start";
        let start: Value = any.function(start, (since, kept)).await?;
        let hint = any.other("agent.checkpoints.undo_hint:undo_hint_payload");
        let named = json!({"task_id": null});
        hint.call_named("", (store_of_files, folder, start), named)
            .await
    }
}

/// What is different between a checkpoint and the files now. A chat shows only the first part.
async fn show_change(store: &Live<'_>, folder: &Value, target: &Value) -> Step<Value> {
    let result: Value = store.call("diff", (folder, target)).await?;
    let get = |name: &str| result.get(name).cloned().unwrap_or_else(|| "".into());
    let diff = get("diff");
    let diff = first_letters(diff.as_str().unwrap_or_default(), 4000);
    let mut answer = json!({"stat": get("stat"), "diff": diff});
    let show = "tui_gateway.render:render_diff";
    let shown: Value = store.function(show, (diff, 80)).await?;
    if is_true(&shown) {
        answer["rendered"] = shown;
    }
    Ok(answer)
}

/// `/diff session`: all changes since the first checkpoint that is still there.
async fn changes(store: &Live<'_>, folder: &Value, refused: Value) -> Step<Value> {
    if is_true(&refused) {
        return Ok(json!({"enabled": true, "success": false, "error": refused}));
    }
    let result: Value = store.call("session_diff", [folder]).await?;
    if !result.get("success").is_some_and(is_true) {
        let error = text(result.get("error").unwrap_or(&Value::Null));
        return Ok(json!({"enabled": true, "success": false, "error": error}));
    }
    let get = |name: &str| result.get(name).and_then(Value::as_str).unwrap_or_default();
    let diff = get("diff");
    let stat = fit(get("stat"), MOST_BYTES);
    Ok(json!({
        "enabled": true, "success": true, "stat": stat, "diff": fit(diff, MOST_BYTES - wire_bytes(stat)),
        "diff_lines": split_lines(diff).len(), "empty": result.get("empty").is_some_and(is_true),
    }))
}

/// The size of the text in a message to a client, where a control sign is six bytes long.
fn wire_bytes(text: &str) -> usize {
    let sizes = text.bytes().map(|byte| match byte {
        b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 8 | 12 => 2,
        ..b' ' => 6,
        _ => 1,
    });
    sizes.sum()
}

/// The first whole lines of the text that have this size in a message.
fn fit(text: &str, most: usize) -> &str {
    if wire_bytes(text) <= most {
        return text;
    }
    let (mut end, mut used) = (0, 0);
    for line in text.split_inclusive('\n') {
        used += wire_bytes(line);
        if used > most {
            break;
        }
        end += line.len();
    }
    let kept = &text[..end];
    kept.strip_suffix('\n').unwrap_or(kept)
}

/// After the files are back, the newest turn of the chat goes too. The result is the number of the lines. It is 0 when
/// that turn ended before the checkpoint, because `/undo` took the right turn already.
async fn take_back_turn(client: &Live<'_>, chat: &Live<'_>, taken: Value) -> Step<i64> {
    let authority = client.part("authority").await?;
    let read = client.other("gateway.session_local_recovery:local_history");
    let mut rows: Vec<Params> = in_thread(client, (read, &authority, chat)).await?;
    rows.retain(|row| !row.get("archived").is_some_and(is_true));
    let with_id: Vec<_> = (0..rows.len())
        .filter(|index| rows[*index].get("row_id").is_some_and(is_id))
        .collect();
    let of_person = client.other("session_rules.turns:user_originated_turn_view");
    let wanted: Vec<_> = with_id.iter().map(|index| &rows[*index]).collect();
    let views: Vec<Value> = each(&of_person, wanted).await?.field("").await?;
    let turns = with_id.into_iter().zip(views);
    let turns = turns.filter(|(_, view)| !view.is_null());
    let turns: Vec<_> = turns.map(|(index, _)| index).collect();
    let Some(last) = turns.last() else {
        return Ok(0);
    };
    let is_newer = "agent.checkpoints.undo_hint:rollback_rewinds_newest_turn";
    if !is_true(&client.function(is_newer, (&rows, &turns, taken)).await?) {
        return Ok(0);
    }
    let handle = authority.part_of("_handle", [chat]).await?;
    let request = json!({
        "session_id": chat.field::<Value>("session_id").await?,
        "request_id": format!("rollback:{}", uuid::Uuid::new_v4().simple()),
        "expected_revision": handle.field::<Value>("revision").await?,
        "expected_generation": handle.field::<Value>("execution_generation").await?,
        "operation": "rewind", "payload": {"target_message_id": rows[*last]["row_id"]},
    });
    let change = "gateway.session_mutations:mutate_session";
    let args = (&authority, client.child("actor").await?, chat, request);
    let is_newer = ["persistence.core.errors:MUTATION_GUARD_REFUSALS"];
    let result: Value = match client.function(change, args).await {
        Err(error) if is_a(client, &error, &is_newer).await? => {
            return Err(refusal("session_busy").because(&error));
        }
        result => result?,
    };
    Ok(result["rewound_count"].as_i64().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::{fit, wire_bytes};

    #[test]
    fn a_text_keeps_its_first_whole_lines() {
        for (text, most, kept) in [
            ("a\nb\n", 6, "a\nb\n"),
            ("a\nb\n", 5, "a"),
            ("a\nb\nc", 6, "a\nb"),
            ("\u{1}\n", 7, ""),
            ("long", 3, ""),
        ] {
            assert_eq!(fit(text, most), kept, "{text:?} in {most}");
        }
    }

    #[test]
    fn the_size_is_that_of_json() {
        let text = "\"\\\n\r\t\u{8}\u{c}\u{1}\u{7f}é\u{2028}";
        let json = serde_json::to_string(text).unwrap();
        assert_eq!(wire_bytes(text), json.len() - 2);
    }
}
