//! The desktop app carries messages between bots on different computers. It reads and writes them here.

use serde_json::{Value, json};

use super::door::{home_of, may, must_serve};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{refusal, storage},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[flow!(
    "gateway.session_bot:relay_operation",
    |call, operation: String, params: Dictionary| async {
        run(&Live::argument(call, "connection"), &operation, &params).await
    }
)
.keeps(&["connection"])];

async fn run(link: &Live<'_>, operation: &str, params: &Dictionary) -> Done<Value> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    must_serve(&owner).await?;
    let store = storage(&owner).await?;
    let home: Value = store.field("scope.profile_dir").await?;
    let find = "gateway.session_authorities:served_profile_name";
    let name: Value = owner.function(find, [&home]).await?;
    home_of(&owner, &actor, &name).await?;
    if !may(&actor, "session:control").await? {
        return Err(refusal("permission_denied"));
    }
    let known: &[&str] = match operation {
        "roster" => &["agents", "desktop"],
        "outbox" => &["desktop"],
        "reply" => &["id", "reply", "error", "reason"],
        other => return Err(HermesError::new("builtins:KeyError", other)),
    };
    let is_known = |key: &Value| key.as_str().is_some_and(|key| known.contains(&key));
    if !params.0.iter().all(|(key, _)| is_known(key)) {
        return Err(refusal("invalid_params"));
    }
    let desktop = params.value("desktop");
    let done = match operation {
        "roster" => {
            let write = "bots.relay:write_remote_roster";
            let args = (&home, params.value("agents"), desktop);
            let count = owner.function::<Value>(write, args).await;
            count.map(|count| json!({"count": count}))
        }
        "outbox" => {
            let take = "bots.relay:claim_pending_envelopes";
            let all = owner.function::<Value>(take, (&home, desktop)).await;
            all.map(|all| json!({"envelopes": all}))
        }
        _ => return reply(&owner, &home, params).await,
    };
    match done {
        // The app asks again.
        Err(error) if is_a(&owner, &error, &["bots.relay:MailboxBusyError"]).await? => {
            let busy = refusal("relay_busy").with("detail", error.text());
            Err(busy.because(&error))
        }
        done => done,
    }
}

async fn reply(owner: &Live<'_>, home: &Value, params: &Dictionary) -> Done<Value> {
    let text = |key: &str| params.named(key).cloned().unwrap_or_else(|| "".into());
    let named = json!({
        "reply": text("reply"), "error": text("error"), "reason": text("reason"),
    });
    let write = owner.other("bots.relay:write_reply");
    match write
        .make_named("", (home, params.value("id")), named)
        .await
    {
        Err(error) if is_a(owner, &error, &["builtins:ValueError"]).await? => {
            Err(refusal("admission_conflict").because(&error))
        }
        done => done.map(|_| json!({"ok": true})),
    }
}
