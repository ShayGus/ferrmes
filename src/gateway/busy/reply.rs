//! The answer to a message that comes while the chat has a turn.

use serde_json::{Value, json};

use crate::gateway::rules::{Answer, Call, HermesError, Rule, values::Object};

pub(super) const RULES: &[Rule] = &[Rule::flow(
    "gateway.run_busy:GatewayBusySessionMixin._send_busy_reply",
    &[MAY_NOTIFY],
    |call| Box::pin(async move { Some(Answer::result(send_reply(&call).await?)) }),
)];

const MAY_NOTIFY: &str = "gateway.bot_peer_notices:automatic_notices_allowed";

/// Answers a message of a busy chat. A bot gets no answer, because it would answer that again.
async fn send_reply(call: &Call) -> Option<Result<Value, HermesError>> {
    let may_notify: Object = call.need(MAY_NOTIFY)?;
    let is_plain: bool = call.get("plain_anchor")?;
    let content: String = call.get("content")?;
    let [gateway, adapter, event, source] =
        ["self", "adapter", "event", "event.source"].map(Object::argument);
    let send = async {
        if !call
            .python(&may_notify, "", json!([source]), json!({}))
            .await?
        {
            tracing::debug!("a bot does not get a notice about the busy chat");
            return Ok(Value::Null);
        }
        let anchor: Value = call
            .python(
                &gateway,
                "_reply_anchor_for_event",
                json!([event]),
                json!({}),
            )
            .await?;
        let reply_to = if is_plain {
            anchor.clone()
        } else {
            call.python(
                &gateway,
                "_busy_reply_to",
                json!([event, anchor]),
                json!({}),
            )
            .await?
        };
        let metadata: Value = call
            .python(
                &gateway,
                "_thread_metadata_for_source",
                json!([source, anchor]),
                json!({}),
            )
            .await?;
        let message = json!({
            "chat_id": Object::argument("event.source.chat_id"), "content": content,
            "reply_to": reply_to, "metadata": metadata,
        });
        call.python::<Value>(&adapter, "_send_with_retry", json!([]), message)
            .await
    };
    Some(send.await.map(|_| Value::Null))
}
