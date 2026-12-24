//! The events of a run for the clients that read them. A client that comes back gets the ones that it missed.

use serde_json::{Map, Value, json};

use crate::{
    access::{
        ask::{Done, must, things},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{attributes, fields, given, inside, made_with, tell},
};

macro_rules! runs {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_runs:", $name)
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(runs!("_call_id"), &[], |call| {
        let more: Dictionary = call.get("kw")?;
        let id = more.some("tool_call_id");
        Some(
            id.map_or_else(|| json!({}), |id| json!({"tool_call_id": id}))
                .into(),
        )
    }),
    Rule::plain(runs!("_RunStream.__init__"), &[], |_| {
        let longest = json!({"maxlen": given("self.BACKLOG_LIMIT")});
        fields(&[
            ("subscribers", made("builtins:set", &NONE)),
            ("backlog", made_with("collections:deque", &NONE, longest)),
            ("next_seq", 0.into()),
            ("terminal", false.into()),
        ])
    }),
    flow!(runs!("_RunStream.put_nowait"), |call| async {
        put(&Live::argument(call, "self")).await
    })
    .keeps(&["event"]),
    flow!(runs!("_RunStream.attach"), |call, last_seq: i64| async {
        let this = Live::argument(call, "self");
        let mut missed = Vec::new();
        for row in things(&this, given("self.backlog")).await? {
            if row.value::<i64>(0).await? > last_seq {
                missed.push(row);
            }
        }
        let most: usize = this.field("SUBSCRIBER_QUEUE_LIMIT").await?;
        // New events can come while the client still gets the old ones.
        let named = json!({"maxsize": most + missed.len()});
        let queue = this
            .other("asyncio:Queue")
            .part_of_named("", (), named)
            .await?;
        tell(&this, "subscribers.add", [&queue]).await?;
        Ok::<_, HermesError>(json!(Tuple {
            items: (queue, missed)
        }))
    }),
    flow!(runs!("_RunStream.detach"), |call| async {
        tell(
            &Live::argument(call, "self"),
            "subscribers.discard",
            [given("queue")],
        )
        .await
    }),
    Rule::plain(
        runs!("_idempotency_capabilities"),
        &[
            "_run_idempotency_store.durable",
            ".store_type.RETENTION_SECONDS",
        ],
        |call| {
            let is_durable: Value = call.need("_run_idempotency_store.durable")?;
            let seconds: Value = call.need(".store_type.RETENTION_SECONDS")?;
            Some(
                json!({"supported": true, "durable": is_durable, "retention_seconds": seconds})
                    .into(),
            )
        },
    ),
    flow!(runs!("_resolve_chained_history"), |call| async {
        history(&Live::argument(call, "self")).await
    }),
    Rule::plain(
        runs!("_RunLaunch.approval_session_key"),
        &["run_id"],
        |call| Some(call.need::<Value>("run_id")?.into()),
    ),
    flow!(runs!("_RunLaunch.put_event"), |call| async {
        let this = Live::argument(call, "self");
        let id: Value = this.field("run_id").await?;
        let queue = this.part("queue").await?;
        // A run that ended can still have a late event.
        if let Some(now) = this.make("owner._run_streams.get", [id]).await?
            && now.same(&queue).await?
        {
            tell(&queue, "put_nowait", [given("event")]).await?;
        }
        Ok::<_, HermesError>(())
    })
    .keeps(&["event"]),
    flow!(
        runs!("_run_idempotency_identity"),
        |call, idempotency_key: Value, gateway_session_key: Value| async {
            let nothing = Tuple {
                items: (String::new().into(), String::new()),
            };
            if !is_true(&idempotency_key) {
                return Ok(Some(nothing));
            }
            let this = Live::argument(call, "self");
            let who: Value = this
                .call("_run_idempotency_scope", [given("request")])
                .await?;
            let key = Some(gateway_session_key)
                .filter(is_true)
                .unwrap_or_else(|| "".into());
            let body = json!({"body": given("body"), "gateway_session_key": key});
            let how = json!({"sort_keys": true, "separators": Tuple { items: (",", ":") }, "ensure_ascii": false});
            let text = made_with("json:dumps", &[body], how);
            let bytes = made(
                "operator:call",
                &(made("operator:methodcaller", &["encode"]), text),
            );
            let sum = this.other("hashlib:sha256").part_of("", [bytes]).await?;
            let sum: String = sum.call("hexdigest", ()).await?;
            Ok(Some(Tuple { items: (who, sum) }))
        }
    ),
    flow!(runs!("_run_usage"), |call| async {
        const ROWS: [(&str, &str); 5] = [
            ("input_tokens", "session_prompt_tokens"),
            ("output_tokens", "session_completion_tokens"),
            ("total_tokens", "session_total_tokens"),
            ("cache_read_tokens", "session_cache_read_tokens"),
            ("cache_write_tokens", "session_cache_write_tokens"),
        ];
        let counts =
            attributes(&Live::argument(call, "agent"), ROWS.map(|(_, field)| field)).await?;
        #[expect(clippy::cast_possible_truncation, reason = "it is `int(count)`")]
        let whole = |count: &Value| match count.as_f64() {
            Some(count) if count.is_finite() => count.trunc() as i64,
            _ => 0,
        };
        let rows = ROWS.iter().zip(&counts);
        let rows = rows.map(|((key, _), count)| ((*key).to_owned(), whole(count).into()));
        Ok::<_, HermesError>(rows.collect::<Map<String, Value>>())
    }),
    flow!(runs!("_served_runtime"), |call| async {
        let agent = Live::argument(call, "agent");
        let [provider, model] = attributes(&agent, ["provider", "model"]).await?;
        let [provider, model] =
            [provider, model].map(|name| name.as_str().unwrap_or("").to_owned());
        Ok::<_, HermesError>(json!({"provider": provider, "model": model}))
    }),
    Rule::plain(runs!("_steer_refused"), &[], |call| {
        let run = str_of(&call.get("run_id")?);
        let text = format!("Run is not currently accepting steer input: {run}");
        let named = json!({"code": "run_not_accepting_steer", "status": 409});
        Some(made_with(runs!("_json_error"), &(given("_openai_error"), text), named).into())
    }),
    flow!(runs!("_person_steer_joined"), |call| async {
        let owned = Live::argument(call, "owned");
        let [owner, row] = [must(owned.item(0).await?)?, must(owned.item(1).await?)?];
        let work = async {
            let chat = made("operator:getitem", &(&row, "target_session_id"));
            let chat = (inside(&owner, "profile_id"), chat);
            let chat = made("gateway.session_contract:SessionRef", &chat);
            let join = "gateway.session_busy_controls:person_input_joined";
            owned.function::<()>(join, (&owner, chat)).await
        };
        match work.await {
            Err(error) if error.is("builtins:KeyError") => Ok(()), // the chat is not open any more
            done => done,
        }
    }),
];

/// Gives an event to all clients. A client that is too slow loses its events and sees that it lost them.
async fn put(this: &Live<'_>) -> Done<()> {
    if this.field("terminal").await? {
        return Ok(());
    }
    let number: i64 = this.field("next_seq").await?;
    this.set("next_seq", number + 1).await?;
    let row = Tuple {
        items: (number, given("event")),
    };
    tell(this, "backlog.append", [&row]).await?;
    if this.given_or_none("event").is_none() {
        this.set("terminal", true).await?;
    }
    for queue in things(this, given("self.subscribers")).await? {
        match tell(&queue, "put_nowait", [&row]).await {
            Err(error) if error.class_name() == "QueueFull" => {
                tell(this, "detach", [&queue]).await?;
                while !queue.call::<bool>("empty", ()).await? {
                    tell(&queue, "get_nowait", ()).await?;
                }
                let lost = Object::name(runs!("_RUN_STREAM_SUBSCRIBER_OVERFLOW"));
                tell(
                    &queue,
                    "put_nowait",
                    [Tuple {
                        items: (number, lost),
                    }],
                )
                .await?;
            }
            done => done?,
        }
    }
    Ok(())
}

/// The conversation that a request goes on with. The last part is the chat that the chain left behind, if it moved.
async fn history(this: &Live<'_>) -> Done<Value> {
    let gate = this
        .other(runs!("api_server_drain.drain_gate"))
        .part_of("", [this])
        .await?;
    let read = Object::name(runs!("_resolve_conversation_history"));
    let named = json!({"_openai_error": given("_openai_error")});
    let args = (read, this, given("body"), given("raw_input"));
    let found = gate.part_of_named("to_thread", args, named).await?;
    let part = |place: usize| made("operator:getitem", &(&found, place));
    let first: Value = found.value(2).await?;
    let mut now = first.clone();
    let mut refusal = part(3);
    if found.item(3).await?.is_none() {
        let next = this.other("gateway.platforms.api_server_authority_runs:continued_session");
        let next = next.part_of("", (this, &first)).await?;
        now = next.value(0).await?;
        refusal = json!(next.item(1).await?);
    }
    let left = (is_true(&now) && now != first).then_some(&first);
    let items = json!((part(0), part(1), now, refusal, left));
    Ok(made("builtins:tuple", &[items]))
}
