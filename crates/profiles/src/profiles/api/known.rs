//! A client can send the same request two times, and the agent must work on it only once. The key of the request leads
//! to the row in the list of the work.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple},
    },
    turn::tools::{all_of, each_of, given, inside, made_with, refusal, set_all, tell},
};

use super::steps::store_of;

macro_rules! known {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_response_admissions:", $name)
    };
}
macro_rules! routes {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_openai_routes:", $name)
    };
}

const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";
const DELTA: &str = routes!("OpenAICompatRoutesMixin._spawn_stream_agent.<locals>._on_delta");
const REASONING: &str =
    routes!("OpenAICompatRoutesMixin._spawn_stream_agent.<locals>._on_reasoning");
const STATUS: &str = routes!("OpenAICompatRoutesMixin._spawn_stream_agent.<locals>._on_status");
const END: &str = routes!("OpenAICompatRoutesMixin._spawn_stream_agent.<locals>._done");

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(known!("_lookup_admission"), |call| async {
        find(&Live::argument(call, "authority")).await
    }),
    flow!(known!("_restore_admitted"), |call| async {
        if let Some(found) = Live::optional(call, "found") {
            restore(&found).await?;
        }
        Ok::<_, HermesError>(given("found"))
    })
    .keeps(&["found"]),
    flow!(known!("_lookup_call"), |call| async {
        let adapter = Live::argument(call, "adapter");
        let open = store_of(&adapter);
        let owner = "gateway.session_authorities:require_active_authority";
        let owner = adapter
            .other(owner)
            .make("", (given("adapter.gateway_runner"), open))
            .await?;
        let store = adapter.make("_current_response_store", ()).await?;
        let find = Object::name(known!("_lookup_admission"));
        let items = (
            find,
            owner,
            &store,
            given("durable_key"),
            given("request_id"),
        );
        Ok::<_, HermesError>(json!(Tuple {
            items: (&store, Tuple { items })
        }))
    }),
    flow!(known!("find_admission"), |call| async {
        let near = Live::argument(call, "adapter");
        let args = (&near, given("durable_key"), given("request_id"));
        let look = near.other(known!("_lookup_call")).part_of("", args).await?;
        let store = must(look.item(0).await?)?;
        let args = each_of(&must(look.item(1).await?)?).await?;
        let found = store.make("off_loop", args).await?;
        near.made_by(known!("_restore_admitted"), [found]).await
    }),
    flow!(known!("admitted_context"), |call, replay: Value| async {
        context(&Live::argument(call, "admitted"), is_true(&replay)).await
    }),
    flow!(known!("_admit"), |call| async {
        let near = Live::argument(call, "adapter");
        let names = [
            "adapter",
            "durable_key",
            "request_id",
            "binding",
            "run_kwargs",
            "model",
        ];
        let steps = made(known!("_admit_steps"), &names.map(given));
        let admit = near.other("gateway.session_api_turn:admit_api_turn_async");
        let done = admit.part_of("", (&near, steps)).await?;
        let last = done.length().await?.saturating_sub(1);
        let first = made("operator:itemgetter", &[made("builtins:slice", &(0, last))]);
        let admitted = made("builtins:tuple", &[made("operator:call", &(first, &done))]);
        let named = json!({"replay": done.item(last).await?});
        near.other(known!("admitted_context"))
            .make_named("", [admitted], named)
            .await
    }),
    flow!(known!("_stored_owner"), |call, session_id: Value| async {
        let adapter = Live::argument(call, "adapter");
        if !is_true(&session_id) {
            return Ok(session_id);
        }
        let owner = "gateway.session_authorities:active_authority";
        match adapter
            .made_by(owner, [given("adapter.gateway_runner")])
            .await?
        {
            Some(owner) => owner.call("logical_owner", [session_id]).await,
            None => Ok(session_id),
        }
    }),
    flow!(known!("_bind_successor"), |call, session_id: Value| async {
        bind(&Live::argument(call, "adapter"), &session_id).await
    }),
    flow!(routes!("_matching_replay"), |call| async {
        let store = Live::argument(call, "store");
        let is_same: Value = store
            .call("request_key_matches", (given("key"), given("binding")))
            .await?;
        let row = if is_true(&is_same) {
            store.make("get", [given("key")]).await?
        } else {
            None
        };
        Ok::<_, HermesError>(json!(Tuple {
            items: (is_true(&is_same), row)
        }))
    }),
    flow!(routes!("_transformed_notice"), |call| async {
        let say = Live::name(call, routes!("t"));
        say.call::<Value>("", ["platform.api_server.transformed_notice"])
            .await
    }),
    Rule::plain(routes!("_reasoning_item"), &[], |call| {
        let id = Uuid::new_v4().simple().to_string();
        let summary = json!([{"type": "summary_text", "text": call.get::<Value>("text")?}]);
        let id = format!("rs_{}", &id[..24]);
        Some(
            json!({"id": id, "type": "reasoning", "status": "completed", "summary": summary})
                .into(),
        )
    }),
    flow!(routes!("_ResponsesStream.__init__"), |call| async {
        start_stream(&Live::argument(call, "self")).await
    }),
    flow!(routes!("_ResponsesStream.emit_created"), |call| async {
        let this = Live::argument(call, "self");
        let answer = this.part_of("envelope", ["in_progress"]).await?;
        answer.put("", "output", json!([])).await?;
        if !is_true(&this.field("terminal_replay").await?) {
            // A client that gets the id can read the answer at once, so the answer is in the database first.
            tell(&this, "persist_snapshot", [&answer]).await?;
        }
        let event = json!({"type": "response.created", "response": answer});
        tell(&this, "write_event", ("response.created", event)).await
    }),
    flow!(
        routes!("OpenAICompatRoutesMixin._spawn_stream_agent"),
        |call| async {
            let named = all_of(call, "run_kwargs").await?;
            start_agent(&Live::argument(call, "self"), named).await
        }
    ),
    inner!(DELTA, |call| async {
        let queue = Live::argument(call, "queue");
        // For the agent, nothing means that a box of the terminal ends. It is not the end of the answer.
        match queue.given_or_none("delta") {
            Some(delta) => tell(&queue, "put_threadsafe", [delta]).await,
            None => Ok(()),
        }
    }),
    inner!(REASONING, |call, text: Value| async {
        let queue = Live::argument(call, "queue");
        if !is_true(&text) {
            return Ok(());
        }
        // The mark keeps the thoughts apart from the text of the answer.
        tell(
            &queue,
            "put_threadsafe",
            [Tuple {
                items: ("__reasoning__", text),
            }],
        )
        .await
    }),
    inner!(STATUS, |call| async {
        let queue = Live::argument(call, "queue");
        let kind: Value = call.get("kind").unwrap_or_default();
        let text = call.get::<Value>("message").filter(|text| !text.is_null());
        let text = text
            .or_else(|| Some(kind.clone()).filter(is_true))
            .unwrap_or_else(|| "".into());
        let clean = "gateway.platforms.api_server:_redact_api_error_text";
        let text: String = queue.function(clean, [text]).await?;
        let text = strip(&text);
        if text.is_empty() {
            return Ok(());
        }
        let status = json!({"kind": str_of(&kind), "text": text});
        tell(
            &queue,
            "put_threadsafe",
            [Tuple {
                items: ("__status__", status),
            }],
        )
        .await
    }),
    inner!(END, |call| async {
        let queue = Live::argument(call, "queue");
        let done = match queue.given_or_none("on_done") {
            Some(done) => except(tell(&done, "", [given("fut")]).await),
            None => Ok(Ok(())),
        };
        if let Ok(Err(error)) = &done {
            tracing::debug!("[api_server] stream on_done hook failed: {error}");
        }
        tell(&queue, "put_nowait", [Value::Null]).await?;
        done.map(drop)
    }),
];

/// Looks for the row of a request that came before. A thread does this, because the database can be busy.
///
/// The place of the request comes from the login and from the key, and never from the name of a chat in the request.
async fn find(owner: &Live<'_>) -> Done<Option<Value>> {
    let conflict = || refusal("admission_conflict");
    let store = owner.given("store");
    let find = "gateway.platforms.api_server_store:authority_store";
    let list = owner
        .other(find)
        .part_of("", [owner])
        .await?
        .part("admissions")
        .await?;
    let key = made("operator:getitem", &(given("durable_key"), 0));
    let request = given("request_id");
    let known: Value = store.call("request_admission", [&key]).await?;
    let row = if is_true(&known) {
        // Without a row, the request is so old that the list forgot it. Its key is used, so this is no new request.
        list.make_named("get", (), json!({"admission_id": known}))
            .await?
            .ok_or_else(conflict)?
    } else {
        let named = json!({"principal_id": "api", "request_id": request, "include_retired": true});
        let rows = list.part_of_named("match", (), named).await?;
        match rows.length().await? {
            0 => return Ok(None),
            1 => must(rows.item(0).await?)?,
            _ => return Err(conflict()),
        }
    };
    let row = owner.other("dataclasses:asdict").part_of("", [row]).await?;
    let part = |name: &str| made("operator:getitem", &(&row, name));
    let is_same = made("operator:eq", &(part("request_id"), &request));
    let is_ours = made("operator:eq", &(part("principal_id"), "api"));
    if !owner
        .function::<bool>("operator:and_", (is_same, is_ours))
        .await?
    {
        return Err(refusal("permission_denied"));
    }
    if store
        .call::<Value>("request_created_at", [&key])
        .await?
        .is_null()
    {
        // An old row does not say what the request was. So a changed request with the same key does not get through.
        return Err(conflict());
    }
    tell(
        &store,
        "bind_request_admission",
        (key, part("admission_id")),
    )
    .await?;
    let chat = (inside(owner, "profile_id"), part("target_session_id"));
    let chat = made("gateway.session_contract:SessionRef", &chat);
    Ok(Some(json!(Tuple {
        items: (owner, chat, &row)
    })))
}

/// Opens the chat of a request that still waits or works, and checks it.
async fn restore(found: &Live<'_>) -> Done<()> {
    let row = must(found.item(2).await?)?;
    let status: Value = row.call("__getitem__", ["status"]).await?;
    if status != "queued" && status != "started" {
        return Ok(());
    }
    let (owner, chat) = (found.item(0).await?, must(found.item(1).await?)?);
    let open = found.other("gateway.session_api:restore_api_session");
    tell(&open, "", (&owner, inside(&chat, "session_id"))).await?;
    let payload = made("operator:getitem", &(&row, "payload"));
    found
        .function(
            "gateway.session_api_turn:check_api_turn",
            (owner, chat, payload),
        )
        .await
}

/// What the interface needs to follow the work on a request.
async fn context(admitted: &Live<'_>, is_again: bool) -> Done<Value> {
    let (chat, row) = (
        must(admitted.item(1).await?)?,
        must(admitted.item(2).await?)?,
    );
    let payload = row.part_of("__getitem__", ["payload"]).await?;
    let data: Dictionary = payload.call("get", ("api_turn_v1", json!({}))).await?;
    let text = made("operator:call", &(inside(&payload, "get"), "text", ""));
    let images = "gateway.session_api_media:rehydrate_api_images";
    let text = admitted
        .made_by(images, (text, data.value("media")))
        .await?;
    let settings = data
        .named("settings")
        .and_then(Dictionary::of)
        .unwrap_or_default();
    let is_at_end = is_again || row.call::<Value>("__getitem__", ["status"]).await? == "terminal";
    let follow = (
        Object::name("gateway.session_api_turn:observe_api_turn"),
        admitted,
    );
    Ok(json!({
        "session_id": inside(&chat, "session_id"), "user_message": text,
        "conversation_history": data.some("history").cloned().unwrap_or_else(|| json!([])),
        "instructions": settings.value("ephemeral_system_prompt"), "run_kwargs": {},
        "run_agent": made("functools:partial", &follow), "terminal_replay": is_at_end,
    }))
}

/// Binds the chat that a chain moved to, before the answer starts. Later the client has a good status already, and then
/// it does not see that it can try again.
async fn bind(adapter: &Live<'_>, chat: &Value) -> Done<()> {
    let owner = "gateway.session_authorities:active_authority";
    let Some(owner) = adapter
        .made_by(owner, [given("adapter.gateway_runner")])
        .await?
    else {
        return Ok(());
    };
    let more = adapter.given("run_kwargs");
    let part = |name: &str| made("operator:getitem", &(&more, name));
    let named =
        json!({"walked_from": part("walked_from"), "caller_key": part("gateway_session_key")});
    let steps = made_with("gateway.session_api:bind_api_steps", &(&owner, chat), named);
    let run = adapter.other("gateway.session_api:run_steps_off_loop");
    match except(tell(&run, "", (&owner, steps)).await)? {
        Err(error) if !error.is(REFUSAL) => {
            let id = str_of(chat);
            tracing::warn!("pre-stream bind of {id} failed: {error}");
            Err(refusal("storage_unavailable").because(&error))
        }
        done => done,
    }
}

/// The state of an answer that goes to the client in parts.
async fn start_stream(this: &Live<'_>) -> Done<()> {
    const GIVEN: [&str; 13] = [
        "adapter",
        "response",
        "response_id",
        "model",
        "created_at",
        "conversation_history",
        "user_message",
        "instructions",
        "conversation",
        "store",
        "session_id",
        "durable_key",
        "terminal_replay",
    ];
    let given_rows = GIVEN.map(|name| (name, given(name)));
    set_all(this, &given_rows).await?;
    let api = made("importlib:import_module", &["gateway.platforms.api_server"]);
    let [list, dict] = ["builtins:list", "builtins:dict"].map(|kind| made(kind, &NONE));
    let store = made("operator:call", &[given("adapter._current_response_store")]);
    set_all(
        this,
        &[
            ("_api", api),
            // The profile of the request gives this database. A later step, such as the end of the connection, can have
            // another profile.
            ("response_store", store),
            ("final_text_parts", list.clone()),
            ("pending_tool_calls", list.clone()),
            ("emitted_items", list.clone()),
            ("output_index", 0.into()),
            ("call_counter", 0.into()),
            ("sequence_number", 0.into()),
            ("_identity_counts", dict),
            ("_published_output_ids", list.clone()),
            ("_suppress_incremental", false.into()),
        ],
    )
    .await?;
    let usage = json!({"input_tokens": 0, "output_tokens": 0, "total_tokens": 0});
    set_all(
        this,
        &[
            (
                "message_item_id",
                made("operator:call", &(given("self._item_id"), "message")),
            ),
            ("message_output_index", Value::Null),
            ("message_opened", false.into()),
            ("reasoning_item", Value::Null),
            ("final_response_text", "".into()),
            ("transformed_final", "".into()),
            ("agent_error", Value::Null),
            ("usage", usage),
            ("terminal_snapshot_persisted", false.into()),
            ("recorded_events", list.clone()),
            ("result", Value::Null),
            ("_batch_buf", list),
            ("_batch_timer", Value::Null),
            ("_batch_lock", made("asyncio:Lock", &NONE)),
        ],
    )
    .await
}

/// Starts the agent for an answer in parts. The end of its task puts the end of the answer into the queue.
async fn start_agent(this: &Live<'_>, mut named: Dictionary) -> Done<Value> {
    let queue = json!({"queue": given("stream_q")});
    let agent = this
        .other("builtins:list")
        .part_of("", [[Value::Null]])
        .await?;
    for (name, function, parameters) in [
        ("stream_delta_callback", DELTA, &["delta"][..]),
        ("reasoning_callback", REASONING, &["text"]),
        ("status_callback", STATUS, &["kind", "message"]),
    ] {
        named.put(
            name,
            json!(this.callback(function, queue.clone(), parameters).await?),
        );
    }
    named.put("agent_ref", json!(agent));
    let run = match this.given_or_none("run_agent") {
        Some(run) if run.is_true().await? => run,
        _ => this.part("_run_agent").await?,
    };
    let work = run.later_named("", (), named.into()).await?;
    let task = this
        .other("asyncio:ensure_future")
        .later("", [work])
        .await?;
    let known = json!({"queue": given("stream_q"), "on_done": given("on_done")});
    let end = this.callback(END, known, &["fut"]).await?;
    let task = must(task)?;
    tell(&task, "add_done_callback", [end]).await?;
    Ok(json!(Tuple {
        items: (task, agent)
    }))
}
