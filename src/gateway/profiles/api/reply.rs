//! The refusals of the HTTP interface, in the form of `OpenAI`.

use serde_json::{Value, json};

use super::chat::REFUSED;
use crate::gateway::{
    profiles::http::{Made, Reply, finish, is_a, tell},
    rules::{Answer, Call, HermesError, Rule, values::Object},
};

const HIDE: &str = "gateway.platforms.api_server:redact_sensitive_text";
const PLAIN: &str = "invalid_request_error";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:_redact_api_error_text",
        &[],
        |call| {
            Box::pin(async move {
                let limit: Option<usize> = call.get("limit")?;
                let text = without_secrets(&call, "value").await;
                Some(Answer::result(text.map(|text| match limit {
                    Some(limit) => text.chars().take(limit).collect(),
                    None => text,
                })))
            })
        },
    ),
    Rule::flow("gateway.platforms.api_server:_openai_error", &[], |call| {
        Box::pin(async move { Some(Answer::result(envelope(&call).await)) })
    }),
    Rule::flow(
        "gateway.platforms.api_server:_error_response",
        &[],
        |call| {
            Box::pin(async move {
                let status: u16 = call.get("status")?;
                let headers: Value = call.get("headers")?;
                finish(envelope(&call).await.map_err(Into::into).map(|body| {
                    Answer::from(json!(Made::by(
                        "aiohttp.web:json_response",
                        [body],
                        json!({"status": status, "headers": headers}),
                    )))
                }))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server:_invalid_request",
        &[],
        |call| {
            let message: String = call.get("message")?;
            Some(invalid(&message).into())
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_multimodal_validation_error",
        &[],
        |call| {
            Box::pin(async move {
                let param: String = call.get("param")?;
                let text: Result<String, HermesError> =
                    tell(&call, "exc", "__str__", json!([])).await;
                finish(match text {
                    Ok(text) => Ok(WrongContent(text).answer(&param)),
                    Err(error) => Err(error.into()),
                })
            })
        },
    ),
];

/// The text of an argument without secrets. It can be an error too.
async fn without_secrets(call: &Call, name: &str) -> Result<String, HermesError> {
    let text: String = match call.get(name) {
        Some(text) => text,
        None => tell(call, name, "__str__", json!([])).await?,
    };
    call.python(
        &Object::name(HIDE),
        "",
        json!([text]),
        json!({"force": true}),
    )
    .await
}

async fn envelope(call: &Call) -> Result<Value, HermesError> {
    let message = without_secrets(call, "message").await?;
    let get = |name| call.get::<Value>(name).unwrap_or_default();
    Ok(json!({"error": {
        "message": message, "type": get("err_type"), "param": get("param"), "code": get("code"),
    }}))
}

/// A refusal of a request that nobody can understand.
pub(super) fn invalid(message: &str) -> Reply {
    Reply::new(400, json!({"error": {"message": message, "type": PLAIN}}))
}

/// The answer to a client after the storage refused the work. The client can try again if the storage only does not
/// answer now.
pub(super) async fn store_refused(call: &Call, error: &HermesError) -> Value {
    let reason = if is_a(call, error, Object::name(REFUSED)).await {
        error.field("reason").as_str().unwrap_or_default()
    } else {
        "storage_unavailable"
    };
    if reason == "admission_queued" {
        // The next owner does the work, so it must not come a second time.
        let headers = json!({"x-should-retry": "false"});
        let named = json!({"err_type": "server_error", "code": reason, "headers": headers});
        return refused(503, &error.text(), named);
    }
    let status = match reason {
        "invalid_params" => 400,
        "runtime_draining" | "storage_unavailable" | "chain_moved" => 503,
        _ => 409,
    };
    let headers = (status == 503).then(|| json!({"Retry-After": "1"}));
    refused(status, reason, json!({"code": reason, "headers": headers}))
}

/// A refusal. Python makes it, because it also hides the secrets in the message.
pub(super) fn refused(status: u16, message: &str, named: Value) -> Value {
    json!(Made::by(
        "gateway.platforms.api_server:_error_response",
        (message, status),
        named,
    ))
}

/// Why the content of a message is refused. The text starts with a code: `invalid_image_url:Image parts must ...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WrongContent(pub(super) String);

impl WrongContent {
    pub(super) fn new(code: &str, message: &str) -> Self {
        Self(format!("{code}:{message}"))
    }

    pub(super) fn answer(&self, param: &str) -> Value {
        let (code, message) = match self.0.split_once(':') {
            Some((code, message)) if !message.is_empty() => (code, message),
            _ => ("invalid_content_part", self.0.as_str()),
        };
        refused(400, message, json!({"code": code, "param": param}))
    }
}

impl From<WrongContent> for HermesError {
    fn from(WrongContent(text): WrongContent) -> Self {
        Self::new("builtins:ValueError", text)
    }
}
