//! What the server gives with each answer: new messages, rooms and invitations.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::HERE;
use crate::gateway::{
    apps::things::fields,
    commands::{
        function,
        step::{Step, except},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._absorb_sync",
        |call| {
            let is_first: bool = call.get("initial")?;
            take(&Live::argument(&call, "self"), is_first).await
        }
    )
    .keeps(&["sync_data"]),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._warn_encrypted_drops",
        |call| { warn_about_lost_messages(&Live::argument(&call, "self")).await }
    )
    .keeps(&["rooms_join"]),
    function!(
        "plugins.platforms.matrix.adapter_sync:_is_permanent_matrix_auth_error",
        |call| {
            let error = fields(&Live::argument(&call, "exc"), &["errcode", "http_status"]).await;
            error.map(|error| is_refused_for_good(&error[0], &error[1]))
        }
    ),
    function!(
        "plugins.platforms.matrix.session_proxy:matrix_redaction_proxy",
        |call| {
            let (proxy, server): (Option<String>, Value) =
                (call.get("proxy_url")?, call.get("homeserver")?);
            let any = Live::name(
                &call,
                "plugins.platforms.matrix.session_proxy:gateway_trust_env",
            );
            async {
                const FILE: &str = "plugins.platforms.matrix.session_proxy:";
                if let Some(proxy) = proxy.filter(|proxy| !proxy.is_empty()) {
                    let kind = proxy.split("://").next().unwrap_or_default();
                    let is_used = !kind.to_lowercase().starts_with("socks")
                        || !any
                            .function::<bool>(&format!("{FILE}_socks_connector_missing"), ())
                            .await?;
                    if is_used {
                        return Ok(json!(proxy));
                    }
                }
                let named = json!({"trust_env": any.call::<bool>("", ()).await?});
                let read = any.other(&format!("{FILE}env_proxy_for_redaction"));
                Step::Ok(read.call_named::<Value>("", [server], named).await?)
            }
            .await
        }
    ),
];

/// Whether the login itself is wrong, so that another try is of no use. A server with a problem has another number.
fn is_refused_for_good(reason: &Value, status: &Value) -> bool {
    const REASONS: [&str; 3] = ["m_unknown_token", "m_missing_token", "m_forbidden"];
    let has_reason = reason
        .as_str()
        .is_some_and(|reason| REASONS.contains(&strip(reason).to_lowercase().as_str()));
    has_reason || [401, 403].iter().any(|refused| status == refused)
}

/// Takes one answer of the server. The first one has the state of all rooms.
async fn take(me: &Live<'_>, is_first: bool) -> Step<Value> {
    let (client, data) = (me.given("client"), me.given("sync_data"));
    let now: Value = me.function(&format!("{HERE}time.time"), ()).await?;
    me.set("_last_sync_ts", now).await?;
    let empty = json!({});
    let rooms = data.part_of("get", ("rooms", &empty)).await?;
    let joined = rooms.part_of("get", ("join", &empty)).await?;
    if is_first || joined.is_true().await? {
        me.call::<IgnoredAny>("_joined_rooms.update", [&joined])
            .await?;
        me.call::<IgnoredAny>("_invalidate_room_identities", ())
            .await?;
    }
    me.call::<IgnoredAny>("_warn_encrypted_drops", (&joined, &client))
        .await?;
    let next: Value = data.call("get", ["next_batch"]).await?;
    if is_true(&next) {
        client
            .call::<IgnoredAny>("sync_store.put_next_batch", [&next])
            .await?;
    }
    if is_first {
        let count = me.given("self._joined_rooms").length().await?;
        tracing::info!("Matrix: initial sync complete, joined {count} rooms");
        me.call::<IgnoredAny>("_refresh_dm_cache", ()).await?;
    }
    if let Err(error) = except(me.call::<IgnoredAny>("_dispatch_sync", [&data]).await)? {
        let what = if is_first {
            "initial sync event dispatch error"
        } else {
            "sync event dispatch error"
        };
        tracing::warn!("Matrix: {what}: {}", error.text());
    }
    me.call::<IgnoredAny>("_schedule_pending_invite_joins", [data])
        .await?;
    Ok(next)
}

/// Says one time for each room that the bot cannot read its encrypted messages. The library removes them without a
/// word, and then the bot looks connected but it never answers.
async fn warn_about_lost_messages(me: &Live<'_>) -> Step<()> {
    if me.given("client").child("crypto").await?.is_some() {
        return Ok(());
    }
    let rooms: Map<String, Value> = me.given("rooms_join").field("").await?;
    let is_encrypted = |data: &Value| {
        let events = data["timeline"]["events"].as_array();
        events.is_some_and(|events| {
            events
                .iter()
                .any(|event| event["type"] == "m.room.encrypted")
        })
    };
    for (room, _) in rooms.iter().filter(|(_, data)| is_encrypted(data)) {
        const TOLD: &str = "_warned_encrypted_drop_rooms";
        if me
            .call::<bool>(&format!("{TOLD}.__contains__"), [room])
            .await?
        {
            continue;
        }
        me.call::<IgnoredAny>(&format!("{TOLD}.add"), [room])
            .await?;
        let mode: Value = me.field("_e2ee_mode").await?;
        let why = if mode == "off" {
            let hint: String = me
                .other(&format!("{HERE}_E2EE_INSTALL_HINT"))
                .field("")
                .await?;
            format!("{hint}, then set MATRIX_E2EE_MODE=optional (or required)")
        } else {
            format!(
                "E2EE mode is {} but the decryptor was not set up at connect; see the earlier Matrix E2EE warning for \
                 the cause",
                str_of(&mode)
            )
        };
        tracing::warn!(
            "Matrix: dropping encrypted messages in {room} — this process has no E2EE decryptor. {why}. Without it, \
             messages in encrypted rooms never reach the agent."
        );
    }
    Ok(())
}
