//! The saved answers of the Responses API, and a request that the client sends again.

use serde_json::{Value, json};

use super::{
    completions::{client, has_authority, with_headers},
    content::fingerprint,
    database::without_tuples,
    events::Events,
    requests::HEADERS,
};
use crate::gateway::{
    profiles::{
        headers::Headers,
        http::{Halt, Made, or_python, part_of},
    },
    python::is_true,
    rules::{
        Call, HermesError,
        live::Live,
        values::{Object, Tuple},
    },
};

/// The fields that make a request the same one.
pub(super) fn identity(body: &Value) -> Vec<&'static str> {
    let mut names = vec![
        "input",
        "instructions",
        "previous_response_id",
        "conversation",
        "conversation_history",
        "model",
        "provider",
        "model_options",
        "tools",
    ];
    // Hermes learned this field later, and an older check sum does not have it.
    if body.get("truncation").is_some_and(|value| !value.is_null()) {
        names.push("truncation");
    }
    names
}

/// The check sum of a request with the name that the client gave to its chat.
pub(super) fn with_chat_name(sum: &str, name: &Value) -> String {
    let both = json!({"request": sum, "declared_session_key": name});
    fingerprint(&both, &["request", "declared_session_key"])
}

/// The saved answers of the profile in the address.
pub(super) struct Store<'a>(pub(super) Live<'a>);

impl<'a> Store<'a> {
    pub(super) async fn of(call: &'a Call) -> Result<Self, HermesError> {
        let own = Live::argument(call, "self");
        let store = own.make("_current_response_store", json!([]));
        let nothing = || HermesError::new("builtins:TypeError", "there is no store");
        Ok(Self(store.await?.ok_or_else(nothing)?))
    }

    /// Runs a function in another thread that holds the lock of the store. The result stays in Python.
    pub(super) async fn run(
        &self,
        function: Value,
        args: Vec<Value>,
    ) -> Result<Option<Live<'a>>, HermesError> {
        let args = std::iter::once(function).chain(args);
        self.0.make("off_loop", args.collect::<Vec<_>>()).await
    }

    /// Calls a method of the store in the same way.
    pub(super) async fn call(&self, method: &str, args: Vec<Value>) -> Result<Value, HermesError> {
        let method = std::iter::once(part_of(&self.0, method));
        self.0
            .call("off_loop", method.chain(args).collect::<Vec<_>>())
            .await
    }
}

/// `object[name]`, as an argument for Python.
pub(super) fn part(object: &Live<'_>, name: &str) -> Value {
    json!(Made::by(
        "operator:getitem",
        json!([object, name]),
        json!({})
    ))
}

/// A request with an `Idempotency-Key`.
pub(super) struct Named {
    /// The profile and the key of the client.
    pub(super) client: String,
    pub(super) name: String,
    /// The name in the store.
    pub(super) key: String,
    pub(super) sum: String,
}

impl Named {
    pub(super) async fn of(call: &Call, body: &Value) -> Result<Option<Self>, Halt> {
        let headers: Headers = or_python(call.need(HEADERS))?;
        let Some(name) = headers
            .filled("Idempotency-Key")
            .filter(|_| has_authority(call))
        else {
            return Ok(None);
        };
        let name = or_python(name.text())?;
        let client = client(call).await?;
        Ok(Some(Self {
            key: format!("idem:{client}:{name}"),
            name: name.to_owned(),
            client,
            sum: fingerprint(body, &identity(body)),
        }))
    }

    /// The key in the form of Hermes.
    pub(super) fn for_python(&self) -> Value {
        let items = [&self.key, &self.sum];
        json!(Tuple {
            items: items.to_vec()
        })
    }

    /// The name of the message in the queue of the gateway.
    pub(super) fn request(&self) -> String {
        format!("responses:{}:{}", self.client, self.name)
    }

    /// The answer that this request got before. It comes before each look at the chat, because the chat went on since
    /// then.
    /// `gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._responses_durable_replay` of Hermes.
    pub(super) async fn answered(
        &self,
        call: &Call,
        chat_name: &Value,
        is_stream: bool,
    ) -> Result<Option<Value>, Halt> {
        let conflict = |code: &str| {
            let refusal = "gateway.platforms.api_server:_openai_error";
            let body = Made::by(refusal, [code], json!({"code": code}));
            json!(Made::by(
                "aiohttp.web:json_response",
                [body],
                json!({"status": 409})
            ))
        };
        let store = Store::of(call).await?;
        let find = "gateway.platforms.api_server_openai_routes:_matching_replay";
        let sum = with_chat_name(&self.sum, chat_name);
        let args = vec![json!(store.0), json!(self.key), json!(sum)];
        let found = store.run(json!(Object::name(find)), args).await?;
        let found = or_python(found)?;
        if !found.value::<bool>(0).await? {
            return Err(conflict("admission_conflict").into());
        }
        let saved = found.value::<Value>(1).await?;
        let saved = or_python(without_tuples(saved))?;
        if saved.is_null() {
            return Ok(None);
        }
        if saved.get("fingerprint").and_then(Value::as_str) != Some(&self.sum) {
            return Err(conflict("admission_conflict").into());
        }
        if !is_settled(&saved) {
            // The turn can have run already, so it does not run again.
            return Err(conflict("unknown_execution").into());
        }
        if is_stream {
            return Ok(Some(replay(call, &saved).await?));
        }
        Ok(Some(answer_again(&saved)))
    }
}

/// Whether a saved request has its answer. An older Hermes saved the request before the turn.
/// `gateway.platforms.api_server_openai_routes:_settled` of Hermes.
pub(super) fn is_settled(saved: &Value) -> bool {
    saved
        .get("response")
        .is_some_and(|answer| !answer.is_null())
}

pub(super) fn answer_again(saved: &Value) -> Value {
    let headers = saved.get("headers").filter(|headers| is_true(headers));
    let headers = headers.cloned().unwrap_or_else(|| json!({}));
    with_headers(&saved["response"], 200, &headers)
}

/// Sends the events of an answer again. An answer that had no events gets its first and its last one.
/// `gateway.platforms.api_server_openai_routes:OpenAICompatRoutesMixin._replay_sse_responses` of Hermes.
async fn replay(call: &Call, saved: &Value) -> Result<Value, HermesError> {
    let header = |name| saved.get("headers").and_then(|headers| headers.get(name));
    let [session, key] = ["X-Hermes-Session-Id", "X-Hermes-Session-Key"]
        .map(|name| header(name).cloned().unwrap_or_default());
    let events = Events::open(call, &session, &key, true).await?;
    let answer = &saved["response"];
    let kept = saved.get("events").and_then(Value::as_array);
    let kept = kept.filter(|kept| !kept.is_empty()).map(|kept| {
        let read = |event: &Value| serde_json::from_value(event.clone()).ok();
        kept.iter()
            .filter_map(read)
            .collect::<Vec<(String, Value)>>()
    });
    let frames = kept.unwrap_or_else(|| {
            let created = json!({
                "id": answer["id"], "object": answer["object"], "created_at": answer["created_at"],
                "model": answer["model"], "status": "in_progress", "output": [],
            });
            let end = format!("response.{}", answer["status"].as_str().unwrap_or_default());
            let event = |name: &str, answer: &Value, number: u8| json!({"type": name, "response": answer, "sequence_number": number});
            let first = "response.created";
            vec![
                (first.to_owned(), event(first, &created, 0)),
                (end.clone(), event(&end, answer, 1)),
            ]
    });
    for (name, data) in &frames {
        events.send(name, data).await?;
    }
    Ok(json!(events.response()))
}
