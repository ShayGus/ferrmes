//! The runs that the owner of all chats has accepted. Its table says who may stop a run or answer its questions, so
//! no state of the HTTP interface can give this right.

use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    chat::REFUSED, database::without_tuples, reply::store_refused, results::fields,
    run_state::status_of,
};
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, or_python, part_of, refusal},
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Member, Object, Plain, PlainRef, Tuple},
    },
};

const CANCELLED: &str = "asyncio.exceptions:CancelledError";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:store_error_response",
        &[],
        |call| {
            Box::pin(async move {
                let error: HermesError = call.get("exc")?;
                Some(Answer::result(Ok(store_refused(&call, &error).await)))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:continued_session",
        &[],
        |call| Box::pin(async move { finish(continued(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:run_admission",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let owner = Live::argument(&call, "adapter");
                let found = Admission::of(&call, &owner, &id).await;
                Some(Answer::result(found.map(|found| {
                    found.map_or(Value::Null, |found| {
                        let row = Made::by("operator:getitem", json!([found.rows, 0]), json!({}));
                        let row = Made::by("dataclasses:asdict", [row], json!({}));
                        json!(Tuple {
                            items: (found.authority, row)
                        })
                    })
                })))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:run_projection",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let owner = Live::argument(&call, "adapter");
                finish(show(&call, &owner, &id).await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:respond_run",
        &[],
        |call| Box::pin(async move { finish(respond(&call).await) }),
    )
    .with_end(),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:stop_run",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                finish(stop(&call, &Live::argument(&call, "adapter"), &id).await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_authority_runs:resolve_unknown_run",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("run_id")?;
                let Plain(body) = call.get("body")?;
                finish(accept_loss(&call, &Live::argument(&call, "adapter"), &id, &body).await)
            })
        },
    ),
];

fn wrong_object() -> HermesError {
    HermesError::new(
        "builtins:TypeError",
        "the owner of the chats gave no object",
    )
}

/// The newest part of a chat for a client that continues it, or the refusal of the storage.
async fn continued(call: &Call) -> Result<Answer, Halt> {
    let chat = Object::argument("session_id");
    let args = json!([
        Object::name("gateway.session_api:continued_api_session"),
        Object::argument("adapter.gateway_runner"),
        chat,
        Object::argument("request_id"),
    ]);
    let error = match ask::<Value>(call, "asyncio:to_thread", args).await {
        Ok(chat) => {
            return or_python(Answer::of(&Tuple {
                items: (chat, Value::Null),
            }));
        }
        Err(error) => error,
    };
    let known = [
        REFUSED,
        "sqlite3:Error",
        "builtins:OSError",
        "persistence:STORE_FAILURES",
    ];
    let items = known.map(Object::name).to_vec();
    if !is_a(call, &error, Tuple { items }).await {
        return Err(error.into());
    }
    let items = (chat, store_refused(call, &error).await);
    or_python(Answer::of(&Tuple { items }))
}

/// The id, the chat, the state, the number of the turn and its end.
type Columns = (String, String, Word, Value, Option<Word>);

/// A word from a list of words that the table can have.
#[derive(Deserialize)]
#[serde(untagged)]
enum Word {
    Member(Member<String>),
    Text(String),
}

impl Word {
    fn text(self) -> String {
        match self {
            Self::Member(member) => member.value,
            Self::Text(text) => text,
        }
    }
}

/// A run in the table of the owner.
pub(super) struct Admission<'a> {
    pub(super) authority: Live<'a>,
    /// The table row, in a list of one.
    rows: Live<'a>,
    /// Its id in the table.
    id: String,
    pub(super) chat: String,
    status: String,
    pub(super) generation: Value,
    outcome: Option<String>,
}

impl<'a> Admission<'a> {
    /// `owner` is the HTTP interface.
    pub(super) async fn of(
        call: &'a Call,
        owner: &Live<'a>,
        run: &str,
    ) -> Result<Option<Self>, HermesError> {
        let find = Live::name(call, "gateway.session_authorities:active_authority");
        let runner = json!([part_of(owner, "gateway_runner")]);
        // The request has entered the scope of its profile already.
        let Some(authority) = find.make("", runner, json!({})).await? else {
            return Ok(None);
        };
        // The answer of a chat request has another id for the client.
        let name = owner.call("_run_admission_aliases.get", json!([run]), json!({}));
        let name: Option<String> = match name.await {
            Err(error) if error.is("builtins:AttributeError") => None,
            name => name?,
        };
        let named = match name.filter(|name| !name.is_empty()) {
            Some(name) => json!({"principal_id": "api", "admission_id": name}),
            None => json!({"principal_id": "api", "request_id": run}),
        };
        let find = part_of(store_of(&authority), "admissions.match");
        let rows = Live::name(call, "operator:call");
        let rows = rows.make("", json!([find]), named).await?;
        let rows = rows.ok_or_else(wrong_object)?;
        let columns = [
            "admission_id",
            "target_session_id",
            "status",
            "generation",
            "outcome",
        ];
        let read = Made::by("operator:attrgetter", columns, json!({}));
        let read = json!([Made::by("builtins:map", json!([read, rows]), json!({}))]);
        let mut found: Vec<Tuple<Columns>> = ask(call, "builtins:list", read).await?;
        if found.len() > 1 {
            return Err(refusal("admission_conflict", None, None));
        }
        let Some(Tuple { items }) = found.pop() else {
            return Ok(None);
        };
        let (id, chat, status, generation, outcome) = items;
        Ok(Some(Self {
            authority,
            rows,
            id,
            chat,
            status: status.text(),
            generation,
            outcome: outcome.map(Word::text),
        }))
    }

    /// The run, or the refusal if the owner does not know it.
    async fn known(call: &'a Call, owner: &Live<'a>, run: &str) -> Result<Self, HermesError> {
        let found = Self::of(call, owner, run).await?;
        found.ok_or_else(|| refusal("not_found", None, None))
    }

    /// Gives a hint to the turn. The second value says that the turn keeps it until its agent is there. Without an
    /// agent, the turn is over.
    pub(super) async fn steer(
        &self,
        call: &'a Call,
        text: &str,
    ) -> Result<(Option<Live<'a>>, bool), HermesError> {
        let own = &self.authority;
        let steer = json!([
            part_of(own, "steer_agent"),
            self.chat_ref(),
            self.generation,
            text
        ]);
        let steer = Made::by("functools:partial", steer, json!({}));
        let args = json!([self.chat, self.generation, steer]);
        let given = own.make("with_running_generation_async", args, json!({}));
        match given.await {
            Ok(Some(given)) => Ok((given.item(0).await?, given.value(1).await?)),
            Ok(None) => Ok((None, false)),
            Err(error) => {
                let items = ["builtins:KeyError", REFUSED].map(Object::name).to_vec();
                if is_a(call, &error, Tuple { items }).await {
                    Ok((None, false))
                } else {
                    Err(error)
                }
            }
        }
    }

    /// The turn has the words of a person in it now.
    pub(super) async fn has_person(&self, call: &Call) -> Result<(), HermesError> {
        let mark = "gateway.session_busy_controls:person_input_joined";
        match ask::<Value>(call, mark, json!([self.authority, self.chat_ref()])).await {
            // The chat can be gone already.
            Err(error) if !error.is("builtins:KeyError") => Err(error),
            _ => Ok(()),
        }
    }

    /// Whoever waits for the end of the turn goes on.
    async fn release_waiter(&self) -> Result<(), HermesError> {
        let args = json!([self.id, null]);
        let Some(waiter) = self.authority.task("waiters.pop", args).await? else {
            return Ok(());
        };
        if !waiter.call::<bool>("done", json!([]), json!({})).await? {
            waiter
                .call::<Value>("set_result", json!([null]), json!({}))
                .await?;
        }
        Ok(())
    }

    /// The chat as the owner names it.
    pub(super) fn chat_ref(&self) -> Value {
        let profile = part_of(&self.authority, "profile_id");
        json!(Made::by(
            "gateway.session_contract:SessionRef",
            json!([profile, self.chat]),
            json!({}),
        ))
    }

    /// The client with these rights and no more.
    fn actor(&self, rights: &[&str], name: &str) -> Value {
        let profile = part_of(&self.authority, "profile_id");
        let rights = Made::by("builtins:frozenset", [rights], json!({}));
        let args = json!(["api", profile, rights, name]);
        json!(Made::by(
            "gateway.session_contract:SessionActor",
            args,
            json!({})
        ))
    }
}

/// The storage of an owner, as an argument for Python.
fn store_of(authority: &Live<'_>) -> Value {
    json!(Made::by(
        "gateway.platforms.api_server_store:authority_store",
        [authority],
        json!({})
    ))
}

/// The state of a run for its client. It is `null` for a run that the owner does not know.
pub(super) async fn show(call: &Call, owner: &Live<'_>, run: &str) -> Result<Value, Halt> {
    let Some(found) = Admission::of(call, owner, run).await? else {
        return Ok(Value::Null);
    };
    let args = json!([store_of(&found.authority), found.id]);
    let saved: Value = ask(call, "gateway.session_results:admission_result", args).await?;
    let saved = or_python(without_tuples(saved))?;
    let part = |name| saved.get(name).cloned().unwrap_or_else(|| json!({}));
    let result = part("result");
    let is = |name| result.get(name).is_some_and(is_true);
    let end = found.outcome.as_deref();
    let mut status: Value = match found.status.as_str() {
        "queued" => "queued".into(),
        "started" => "running".into(),
        // The next turns wait until the client accepts the loss, so this is no end.
        "unknown" => "unknown".into(),
        "terminal" if is("interrupted") || end == Some("interrupted") => "cancelled".into(),
        "terminal" if is("failed") || is("error") => "failed".into(),
        "terminal" if end == Some("completed") && is_true(&saved) => status_of(&result).0.into(),
        "terminal" => end.into(),
        _ => Value::Null,
    };
    let (mut state, mut questions) = (json!({}), json!([]));
    let sessions = found.authority.child("sessions").await?;
    let live = match sessions {
        Some(sessions) => sessions.make("get", json!([found.chat]), json!({})).await?,
        None => None,
    };
    if let Some(live) = live.filter(|_| found.status == "started") {
        let generation = &found.generation;
        let steps = live.call("event_stream.progress_for", json!([generation]), json!({}));
        state = or_python(without_tuples(steps.await?))?;
        let open = live.make(
            "controls.snapshot",
            json!([found.chat, generation]),
            json!({}),
        );
        let open = json!([open.await?.ok_or_else(wrong_object)?]);
        questions = or_python(without_tuples(ask(call, "builtins:list", open).await?))?;
        let mut all = questions.as_array().into_iter().flatten();
        if all.any(|question| question["kind"] == "approval") {
            status = "waiting_for_approval".into();
        }
    }
    let mut state = fields(state);
    let text = result.get("final_response").cloned();
    state.extend(fields(json!({
        "pending_controls": questions, "run_id": run, "status": status, "session_id": found.chat,
        "admission_id": found.id, "execution_generation": found.generation,
        "output": text.unwrap_or_else(|| "".into()), "usage": part("usage"),
    })));
    Ok(state.into())
}

/// Gives the answer of the client to a question of the run.
async fn respond(call: &Call) -> Result<Value, Halt> {
    let run: String = or_python(call.get("run_id"))?;
    let kind: String = or_python(call.get("kind"))?;
    let Plain(body) = or_python(call.get("body"))?;
    let body = or_python(body.as_object())?;
    let owner = Live::argument(call, "adapter");
    let found = Admission::known(call, &owner, &run).await?;
    let refused = |reason| Halt::from(refusal(reason, None, None));
    let field = if kind == "approval" {
        "choice"
    } else {
        "answer"
    };
    let (Some(id), Some(generation), Some(answer), 3) = (
        body.get("request_id"),
        body.get("execution_generation"),
        body.get(field),
        body.len(),
    ) else {
        return Err(refused("invalid_params"));
    };
    let is_whole = generation.is_i64() || generation.is_u64();
    if found.status != "started" || !is_whole || *generation != found.generation {
        return Err(refused("stale_generation"));
    }
    let name = format!("api-control:{}", Uuid::new_v4().simple());
    let actor = found.actor(
        &["session:read", "session:approve", "session:respond"],
        &name,
    );
    let named = json!({"history": false});
    let chat = found.chat_ref();
    let view = found.authority.make("attach", json!([actor, chat]), named);
    let view = view.await?.ok_or_else(wrong_object)?;
    let give = async {
        let open: Vec<Value> =
            ask(call, "builtins:list", json!([part_of(&view, "prompts")])).await?;
        let mut open = open.iter();
        if !open.any(|question| question["prompt_id"] == *id && question["kind"] == kind) {
            return Err(refused("approval_not_pending"));
        }
        let args = json!([actor, chat, generation, id, {field: Plain(answer.clone())}]);
        let named = json!({"kind": kind});
        Ok(found.authority.call("respond", args, named).await?)
    };
    let given = tokio::select! {
        given = give => given,
        () = call.cancelled() => Err(HermesError::new(CANCELLED, "").into()),
    };
    let leave = json!([actor, part_of(&view, "subscription_id")]);
    found
        .authority
        .call::<Value>("detach", leave, json!({}))
        .await?;
    given
}

/// Ends a run: it leaves the queue, or its turn stops.
pub(super) async fn stop(call: &Call, owner: &Live<'_>, run: &str) -> Result<Value, Halt> {
    let mut found = Admission::known(call, owner, run).await?;
    let name = format!("api-run:{run}");
    let rights = ["session:submit", "session:control"];
    let mark = async || {
        let add = owner.call::<Value>("_stopping_run_ids.add", json!([run]), json!({}));
        add.await.map(drop)
    };
    if found.status == "queued" {
        let args = json!([found.actor(&rights, &name), found.chat_ref(), found.id]);
        let cancel = found
            .authority
            .call::<Value>("cancel_queued", args, json!({}));
        match cancel.await {
            Ok(_) => {
                mark().await?;
                found.release_waiter().await?;
                return show(call, owner, run).await;
            }
            // The turn started since then, so this turn must stop.
            Err(error) if *error.field("reason") == "stale_generation" => {
                found = Admission::known(call, owner, run).await?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    match found.status.as_str() {
        "started" => {
            let args = json!([
                found.actor(&rights, &name),
                found.chat_ref(),
                found.generation
            ]);
            let stop = found.authority.call::<Value>("interrupt", args, json!({}));
            stop.await?;
            mark().await?;
            Ok(json!({"run_id": run, "status": "stopping", "admission_id": found.id}))
        }
        "unknown" => Err(refusal("unknown_execution", None, None).into()),
        _ => show(call, owner, run).await,
    }
}

/// The client accepts that nobody knows how the run ended. Then the next turns of the chat can start.
pub(super) async fn accept_loss(
    call: &Call,
    owner: &Live<'_>,
    run: &str,
    body: &Value,
) -> Result<Value, Halt> {
    let found = Admission::known(call, owner, run).await?;
    let get = |name| body.get(name);
    let (Some(id), Some(generation), Some(2)) = (
        get("admission_id"),
        get("execution_generation"),
        body.as_object().map(serde_json::Map::len),
    ) else {
        return Err(refusal("invalid_params", None, None).into());
    };
    if *id != found.id {
        return Err(refusal("not_found", None, None).into());
    }
    let rights = ["session:submit", "session:control"];
    let actor = found.actor(&rights, &format!("api-run:{run}"));
    let args = json!([actor, found.chat_ref(), found.id, PlainRef(generation)]);
    let receipt = found.authority.make("resolve_unknown", args, json!({}));
    let receipt = json!([receipt.await?.ok_or_else(wrong_object)?]);
    // The state is a word from a list, and Python must get it back as that.
    Ok(ask(call, "dataclasses:asdict", receipt).await?)
}
