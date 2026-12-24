//! How `/v1/responses` saves an answer that goes out as events. The Python program does this itself.

use serde_json::{Value, json};

use super::repeats::is_settled;
use crate::{
    profiles::http::part_of,
    python::is_true,
    rules::{Call, HermesError, Rule, live::Live, macros::flow},
    turn::tools::{given, tell},
};

macro_rules! stream {
    ($name:literal) => {
        concat!(
            "gateway.platforms.api_server_openai_routes:_ResponsesStream.",
            $name
        )
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(stream!("persist_snapshot"), |call| async {
        let this = Live::argument(call, "self");
        if !is_true(&this.field("store").await?) {
            return Ok(());
        }
        let save = part_of(given("self"), "_persist_snapshot");
        let args = (
            save,
            given("response_env"),
            given("history"),
            given("session_id"),
        );
        tell(&this, "response_store.off_loop", args).await
    }),
    // The lock of the database is held from here on, so no other client of this answer saves between these steps.
    flow!(stream!("_persist_snapshot"), |call| async {
        save(call).await
    }),
    flow!(stream!("_commit_terminal"), |call| async {
        let this = Live::argument(call, "self");
        if is_true(&this.field("store").await?) {
            let args = (given("env"), given("full_history"), given("session_id"));
            tell(&this, "_persist_snapshot", args).await?;
        }
        if !is_true(&this.field("durable_key").await?) {
            return Ok(None);
        }
        let key: Value = this.call("durable_key.__getitem__", [0]).await?;
        if this.given_or_none("record").is_some() {
            tell(&this, "response_store.put", (&key, given("record"))).await?;
        }
        this.make("response_store.get", [key]).await
    }),
];

async fn save(call: &Call) -> Result<(), HermesError> {
    let this = Live::argument(call, "self");
    let envelope = Live::argument(call, "response_env");
    if is_true(&this.field("durable_key").await?) {
        let key: Value = this.call("durable_key.__getitem__", [0]).await?;
        // Another client of this answer saved its end.
        if is_settled(&this.call("response_store.get", [key]).await?) {
            return Ok(());
        }
    }
    let status: Value = envelope.call("get", ["status"]).await?;
    if status == "incomplete" && is_true(&this.field("terminal_snapshot_persisted").await?) {
        // The end was saved, although nobody waited for it any more.
        return Ok(());
    }
    let id: Value = this.field("response_id").await?;
    let conversation: Value = this.field("conversation").await?;
    let is_next = is_true(&conversation)
        && (!is_true(&this.field("terminal_replay").await?) || {
            let last: Value = this
                .call("response_store.get_conversation", [&conversation])
                .await?;
            last.is_null() || last == id
        });
    let session: Value = match this.given_or_none("session_id") {
        Some(session) if session.is_true().await? => json!(session),
        _ => json!(given("self.session_id")),
    };
    let saved = json!({
        "response": envelope,
        "conversation_history": given("history"),
        "instructions": given("self.instructions"),
        "session_id": session,
    });
    tell(&this, "response_store.put", (&id, saved)).await?;
    if is_next {
        tell(
            &this,
            "response_store.set_conversation",
            (&conversation, &id),
        )
        .await?;
    }
    if status != "in_progress" {
        this.set("terminal_snapshot_persisted", true).await?;
    }
    Ok(())
}
