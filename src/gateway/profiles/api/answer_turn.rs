//! The turn that a request to the Responses API asks for: the chat before it, its message and its model.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    content::is_visible,
    database::without_tuples,
    media::have_sound,
    repeats::{Named, Store, part, with_chat_name},
    reply::refused,
    requests::{Choice, OWN_NAME, given_history, input_messages},
    sessions::gate,
};
use crate::gateway::{
    profiles::http::{Halt, ask, or_python, part_of},
    python::{is_true, str_of},
    rules::{
        Call,
        live::Live,
        values::{Object, Plain, PlainRef, Tuple},
    },
};

/// The turn that a request asks for.
pub(super) struct Turn {
    pub(super) session: Value,
    pub(super) message: Value,
    pub(super) before: Vec<Value>,
    pub(super) instructions: Value,
    /// The function of Python that runs the turn, and its arguments.
    pub(super) work: Value,
    pub(super) named: Map<String, Value>,
    /// The turn is over, and the client gets its end.
    pub(super) is_replay: bool,
}

impl Turn {
    /// A turn that the queue of the gateway has already.
    async fn admitted(turn: &Live<'_>) -> Result<Self, Halt> {
        let get = async |name: &str| -> Result<Value, Halt> {
            let value: Value = turn.call("get", json!([name])).await?;
            or_python(without_tuples(value))
        };
        let before = get("conversation_history").await?;
        Ok(Self {
            session: get("session_id").await?,
            message: get("user_message").await?,
            before: before.as_array().cloned().unwrap_or_default(),
            instructions: get("instructions").await?,
            work: part(turn, "run_agent"),
            named: Map::new(),
            is_replay: is_true(&get("terminal_replay").await?),
        })
    }

    /// `gateway.platforms.api_server_response_admissions:prepare_context` of Hermes.
    pub(super) async fn of(
        call: &Call,
        body: &Value,
        key: &Value,
        named: Option<&Named>,
    ) -> Result<Self, Halt> {
        let own = Object::argument("self");
        if let Some(named) = named {
            let args = json!([own, named.for_python(), named.request()]);
            let find = Live::name(call, &admissions("find_admission"));
            if let Some(found) = find.make("", args).await? {
                let read = Live::name(call, &admissions("admitted_context"));
                let turn = read.make_named("", json!([found]), json!({"replay": true}));
                return Self::admitted(&or_python(turn.await?)?).await;
            }
        }
        let Asked {
            message,
            before,
            instructions,
            chain,
            messages,
        } = Asked::of(call, body, named).await?;
        let is_continued = is_true(&chain.session);
        let session = if is_continued {
            chain.session.clone()
        } else {
            new_session(call, key, named).await?
        };
        let model = body.get("model").cloned().unwrap_or_default();
        let choice = Choice::read(call, body, &[session.clone(), key.clone()], &model).await?;
        if have_sound(&messages) {
            let own_key = if is_true(key) { key } else { &session };
            let run = gate(call).await?.child("to_thread").await?;
            if !choice.hears(own_key, &or_python(run)?).await? {
                input_messages(&body["input"], false)?;
            }
        }
        let named_turn = json!({
            "user_message": PlainRef(&message), "conversation_history": Plain(before.clone().into()),
            "ephemeral_system_prompt": PlainRef(&instructions), "session_id": session, "gateway_session_key": key,
            "bind_declared_conversation": !is_continued && is_true(key),
        });
        let mut turn = choice.turn(body, named_turn);
        let has_moved = is_continued && chain.session != chain.start;
        if has_moved {
            // The saved chat is gone, and its next part goes on.
            turn.insert("walked_from".to_owned(), chain.start);
        }
        if let Some(named) = named {
            let own_name: Value = or_python(call.need(OWN_NAME))?;
            let sum = with_chat_name(&named.sum, key);
            let model = body.get("model").unwrap_or(&own_name);
            let args = json!([
                own,
                named.for_python(),
                named.request(),
                sum,
                turn,
                PlainRef(model)
            ]);
            let admit = Live::name(call, &admissions("_admit"));
            let turn = admit.make("", args).await?;
            return Self::admitted(&or_python(turn)?).await;
        }
        if has_moved {
            let bind = admissions("_bind_successor");
            ask::<Value>(call, &bind, json!([own, session, turn])).await?;
        }
        Ok(Self {
            session,
            message,
            before,
            instructions,
            work: part_of(&own, "_run_agent"),
            named: turn,
            is_replay: false,
        })
    }
}

fn admissions(name: &str) -> String {
    format!("gateway.platforms.api_server_response_admissions:{name}")
}

/// What a request asks, with the chat before it.
struct Asked {
    message: Value,
    before: Vec<Value>,
    instructions: Value,
    chain: Chain,
    /// All messages in the request.
    messages: Vec<Value>,
}

impl Asked {
    async fn of(call: &Call, body: &Value, named: Option<&Named>) -> Result<Self, Halt> {
        let refused = |status, text: &str| Halt::from(refused(status, text, json!({})));
        let store = Store::of(call).await?;
        let get = |name| body.get(name).filter(|value| is_true(value));
        let mut previous = get("previous_response_id").cloned();
        if let Some(name) = get("conversation") {
            let found = store.call("get_conversation", vec![json!(PlainRef(name))]);
            previous = Some(found.await?).filter(is_true);
        }
        let input = body.get("input").unwrap_or_default();
        let mut messages = input_messages(input, true)?;
        let whole = messages.clone();
        let mut before = match get("conversation_history") {
            Some(history) => given_history(history)?,
            None => Vec::new(),
        };
        let mut instructions = body.get("instructions").cloned().unwrap_or_default();
        let mut chain = Chain::default();
        if let Some(previous) = previous.filter(|_| before.is_empty()) {
            let saved = store.call("get", vec![json!(PlainRef(&previous))]).await?;
            let saved = or_python(without_tuples(saved))?;
            if saved.is_null() {
                let previous = str_of(&previous);
                let text = format!("Previous response not found: {previous}");
                return Err(refused(404, &text));
            }
            let history = saved.get("conversation_history").and_then(Value::as_array);
            before = history.cloned().unwrap_or_default();
            chain = Chain::of(call, saved.get("session_id"), named).await?;
            if instructions.is_null() {
                instructions = saved.get("instructions").cloned().unwrap_or_default();
            }
        }
        let last = messages.pop();
        before.append(&mut messages);
        let message = last.and_then(|last| last.get("content").cloned());
        let message = message.unwrap_or_else(|| "".into());
        if !is_visible(&message) {
            return Err(refused(400, "No user message found in input"));
        }
        if body.get("truncation").is_some_and(|how| how == "auto") {
            let cut = "gateway.platforms.api_server:_auto_truncate_response_history";
            let cut: Plain = ask(call, cut, json!([Plain(before.into())])).await?;
            before = cut.0.as_array().cloned().unwrap_or_default();
        }
        Ok(Self {
            message,
            before,
            instructions,
            chain,
            messages: whole,
        })
    }
}

/// The chat of the answer that the request continues.
#[derive(Default)]
struct Chain {
    /// The chat when it began.
    start: Value,
    /// Its newest part.
    session: Value,
}

impl Chain {
    async fn of(call: &Call, session: Option<&Value>, named: Option<&Named>) -> Result<Self, Halt> {
        let own = Object::argument("self");
        let owner = Object::name(&admissions("_stored_owner"));
        let args = json!([owner, own, session]);
        let start: Value = gate(call).await?.call("to_thread", args).await?;
        let find = "gateway.platforms.api_server_authority_runs:continued_session";
        let request = named.map(Named::request);
        let Tuple {
            items: (session, refusal),
        } = ask::<Tuple<(Value, Value)>>(call, find, json!([own, start, request])).await?;
        if refusal.is_null() {
            Ok(Self { start, session })
        } else {
            Err(refusal.into())
        }
    }
}

/// The id of a chat that no answer has yet.
async fn new_session(call: &Call, key: &Value, named: Option<&Named>) -> Result<Value, Halt> {
    if is_true(key) {
        let find = part_of(Object::argument("self"), "_declared_conversation_session");
        let gate = gate(call).await?;
        let found: Value = gate.call("to_thread", json!([find, key])).await?;
        if is_true(&found) {
            return Ok(found);
        }
    } else if let Some(Named { client, name, .. }) = named {
        let sum = Sha256::digest(format!("{client}\0{name}"));
        return Ok(format!("response-{}", lower::encode_string(&sum)).into());
    }
    Ok(Uuid::new_v4().to_string().into())
}
