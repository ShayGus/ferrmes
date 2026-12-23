//! `/topic`: gives each topic of a private chat in Telegram a conversation of its own.

use serde_json::{Map, Value, json};

use super::{
    command::Place,
    loose::text as text_of,
    step::{Step, except},
};
use crate::gateway::rules::{Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[command!(
    "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_topic_command",
    topic
)];

async fn topic(place: &Place<'_>) -> Step<Value> {
    let (gateway, source, from) = (&place.gateway, &place.source, &place.from);
    let answer = async |key: &str, values| {
        let key = format!("gateway.topic.{key}");
        place.text(&key, values).await.map(Value::from)
    };
    if from.app() != "telegram" || from.chat_type.as_deref() != Some("dm") {
        return answer("not_telegram_dm", json!({})).await;
    }
    let Some(store) = gateway.child("persistence").await? else {
        return place.no_database().await.map(Value::from);
    };
    let may_write = place.ask::<Value>("_authorize_source_prepared", [source]);
    match except(may_write.await)? {
        Ok(may_write) if !is_true(&may_write) => {
            return answer("unauthorized", json!({})).await;
        }
        Ok(_) => {}
        Err(_) => tracing::debug!("Topic auth check failed"),
    }
    let args = place.args().await?;
    let has_thread = from.thread_id.as_ref().is_some_and(|id| !id.is_empty());
    match args.to_lowercase().as_str() {
        "" => {}
        "help" | "?" | "-h" | "--help" => return place.ask("_telegram_topic_help_text", ()).await,
        "off" | "disable" | "stop" => {
            let stop = "_disable_telegram_topic_mode_for_chat";
            return place.ask(stop, [source]).await;
        }
        _ if !has_thread => return answer("restore_needs_topic", json!({})).await,
        _ => {
            let restore = "_restore_telegram_topic_session";
            return place.ask(restore, (place.event(), args)).await;
        }
    }
    let can: Map<String, Value> = place
        .ask("_get_telegram_topic_capabilities", [source])
        .await?;
    let part = |name: &str| can.get(name).cloned().unwrap_or_default();
    if is_true(&part("checked")) {
        let missing = if part("has_topics_enabled") == false {
            Some("topics_disabled")
        } else if part("allows_users_to_create_topics") == false {
            Some("topics_user_disallowed")
        } else {
            None
        };
        if let Some(missing) = missing {
            // The picture shows where the switch is. It does not come each time.
            let can_show: Value = place
                .ask("_should_send_telegram_capability_hint", [source])
                .await?;
            if is_true(&can_show) {
                let show = "_send_telegram_topic_setup_image";
                place.ask::<Value>(show, [source]).await?;
            }
            return answer(missing, json!({})).await;
        }
    }
    let profile: Value = place.ask("_telegram_topic_profile_name", [source]).await?;
    let name = |id: &Option<String>| id.clone().unwrap_or_else(|| "None".to_owned());
    let named = json!({
        "chat_id": name(&from.chat_id), "user_id": name(&from.user_id), "profile_name": profile,
        "has_topics_enabled": part("has_topics_enabled"),
        "allows_users_to_create_topics": part("allows_users_to_create_topics"),
    });
    let start = store.call_named::<Value>("aio.routing.enable_topic_mode", (), named);
    if let Err(error) = except(start.await)? {
        tracing::error!("Failed to enable Telegram topic mode: {}", error.text());
        return answer("enable_failed", json!({"error": error})).await;
    }
    if !has_thread {
        let status = "_telegram_topic_root_status_message";
        return place.ask(status, [source]).await;
    }
    let named = json!({
        "chat_id": name(&from.chat_id), "thread_id": from.thread_id, "profile_name": profile,
    });
    let id = linked(&store, named).await?;
    let Some(id) = id else {
        return answer("thread_ready", json!({})).await;
    };
    let title = store.call::<Value>("aio.sessions.get_title", [&id]).await;
    let title = except(title)?.unwrap_or_default();
    let title = if is_true(&title) {
        title
    } else {
        answer("untitled_session", json!({})).await?
    };
    answer("bound_status", json!({"label": title, "session_id": id})).await
}

/// The id of the conversation that belongs to the topic. It is empty when the row has none.
async fn linked(store: &Live<'_>, topic: Value) -> Step<Option<String>> {
    let find = store.make_named("aio.routing.get_topic_binding", (), topic);
    match except(find.await)? {
        Ok(Some(row)) if row.is_true().await? => Ok(Some(text_of(&row.field("session_id").await?))),
        Ok(_) => Ok(None),
        Err(_) => {
            tracing::debug!("Failed to read Telegram topic binding");
            Ok(None)
        }
    }
}
