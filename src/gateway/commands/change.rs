//! `/undo` and `/title`: they change the chat of the person.

use serde::Deserialize;
use serde_json::{Value, json};

use super::command::{Place, Step, args, is_a, text, whole_number};
use crate::gateway::rules::{Answer, Call, HermesError, Rule, live::Live};

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_undo_command",
        &[],
        |call| {
            Box::pin(
                async move { Some(Answer::result(undo(&call, &Place::of_event(&call)?).await)) },
            )
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_title_command",
        &[],
        |call| {
            Box::pin(
                async move { Some(Answer::result(title(&call, &Place::of_event(&call)?).await)) },
            )
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._reset_titled_header",
        &[],
        |call| {
            Box::pin(async move {
                let (header, id) = (call.get("header")?, call.get("session_id")?);
                Some(Answer::result(
                    titled_header(&call, header, id, call.get("title_arg")?).await,
                ))
            })
        },
    ),
];

/// The longest part of a message that `/undo` shows, in characters.
const PREVIEW: usize = 200;

/// Takes back the last messages of the person, with their answers.
async fn undo(call: &Call, place: &Place<'_>) -> Step<String> {
    #[derive(Deserialize)]
    struct Undone {
        #[serde(rename = "turns_undone")]
        turns: Value,
        rewound_count: Value,
        target_text: String,
        #[serde(default)]
        undo_since: Value,
    }
    let args = args(call).await?;
    let turns = match args.split_whitespace().next() {
        None => 1,
        Some(count) => match whole_number(count) {
            Some(turns) => turns.max(1),
            None => {
                return place
                    .text("gateway.undo.invalid_count", json!({"arg": count}))
                    .await;
            }
        },
    };
    let chat = place.chat().await?;
    let undone: Option<Undone> = place
        .ask(
            "async_session_store.rewind_session",
            json!([chat.id, turns]),
        )
        .await?;
    let Some(undone) = undone else {
        return place.text("gateway.undo.nothing", json!({})).await;
    };
    chat.entry.set("last_prompt_tokens", 0).await?;
    let turns = undone.turns.as_i64().filter(|turns| *turns != 0);
    place
        .ask::<Value>(
            "_record_model_friction",
            json!(["undo", place.source, chat.id, turns.unwrap_or(1)]),
        )
        .await?;
    // The agent in memory still knows the old messages.
    let forgotten = async {
        let key = place.chat_key().await?;
        place
            .ask::<Value>("_evict_cached_agent", json!([key]))
            .await
    };
    if let Err(error) = forgotten.await {
        tracing::debug!(%error, "/undo could not drop the agent of the chat");
    }
    let mut preview: String = undone.target_text.chars().take(PREVIEW).collect();
    if preview.len() < undone.target_text.len() {
        preview += "...";
    }
    let values = json!({
        "turns": undone.turns, "count": undone.rewound_count, "preview": preview,
    });
    let mut answer = place.text("gateway.undo.removed", values).await?;
    if let Some(hint) = changed_files(place, &undone.undo_since).await? {
        answer = answer + "\n" + &hint;
    }
    Ok(answer)
}

/// The line about the files that the agent changed since then. `/undo` does not change them back.
async fn changed_files(place: &Place<'_>, since: &Value) -> Step<Option<String>> {
    let manager = place
        .gateway
        .make("_checkpoint_manager", json!([place.source]), json!({}))
        .await?;
    let Some(manager) = manager else {
        return Ok(None);
    };
    let folder: Value = place.ask("_terminal_cwd", json!([])).await?;
    let find = place
        .gateway
        .other("agent.checkpoints.undo_hint:undo_changed_files");
    let files: Value = place
        .off_loop(json!([find, manager, folder, since]))
        .await?;
    let hint: Option<String> = place
        .function(
            "agent.checkpoints.undo_hint:format_undo_rollback_hint",
            json!([files]),
        )
        .await?;
    Ok(hint.filter(|hint| !hint.is_empty()))
}

/// Shows the title of the chat, or gives it a new one.
async fn title(call: &Call, place: &Place<'_>) -> Step<String> {
    let chat = place.chat().await?;
    let Some(store) = place.gateway.child("persistence").await? else {
        return place.no_database().await;
    };
    let id = &chat.id;
    let read_title = || store.call::<Value>("aio.sessions.get_title", json!([id]), json!({}));
    if read_title().await?.is_null() {
        // A new chat is not in the database yet. The place goes there too, so that `/resume` can later see whose
        // chat it is. It is no problem when the chat is there already.
        let chat = place.from.new_chat(id);
        if let Ok(chat) = store
            .other("persistence.conversation.sessions:NewSession")
            .make("", json!([]), chat)
            .await
        {
            store
                .call::<Value>("aio.sessions.create", json!([chat]), json!({}))
                .await
                .ok();
        }
    }
    let wanted = args(call).await?;
    if wanted.is_empty() {
        let title = read_title().await?;
        let (key, values) = if title.as_str().is_some_and(|title| !title.is_empty()) {
            (
                "gateway.title.current_with_title",
                json!({"session_id": id, "title": title}),
            )
        } else {
            ("gateway.title.current_no_title", json!({"session_id": id}))
        };
        return place.text(key, values).await;
    }
    let title = match clean_title(&store, &wanted).await? {
        Ok(Some(title)) => title,
        Ok(None) => {
            return place
                .text("gateway.title.empty_after_clean", json!({}))
                .await;
        }
        Err(problem) => {
            return place
                .text("gateway.shared.warn_passthrough", json!({"error": problem}))
                .await;
        }
    };
    let saved: Step<bool> = store
        .call("aio.sessions.set_title", json!([id, title]), json!({}))
        .await;
    match saved {
        Ok(true) => {}
        Ok(false) => return place.text("gateway.title.not_found", json!({})).await,
        Err(error) if is_a(&store, &error, "builtins:ValueError").await? => {
            return place
                .text("gateway.shared.warn_passthrough", json!({"error": error}))
                .await;
        }
        Err(error) => return Err(error),
    }
    // A topic of Telegram gets the same name.
    let rename = place
        .gateway
        .child("_schedule_telegram_topic_title_rename")
        .await?;
    let args = json!([rename, place.source, id, title]);
    if let Err(error) = place.off_loop::<Value>(args).await {
        tracing::debug!(%error, "/title could not rename the topic of Telegram");
    }
    place
        .text("gateway.title.set_to", json!({"title": title}))
        .await
}

/// The title without signs that cannot be shown, or what is wrong with it.
async fn clean_title(any: &Live<'_>, title: &str) -> Step<Result<Option<String>, HermesError>> {
    let title: Step<Option<String>> = any
        .other("persistence.conversation.sessions:sanitize_title")
        .call("", json!([title]), json!({}))
        .await;
    match title {
        Ok(title) => Ok(Ok(title.filter(|title| !title.is_empty()))),
        Err(error) if is_a(any, &error, "builtins:ValueError").await? => Ok(Err(error)),
        Err(error) => Err(error),
    }
}

/// The first line after `/new TITLE`: with the title, or with the reason why the new chat has none.
async fn titled_header(call: &Call, header: String, id: Value, title: String) -> Step<String> {
    let gateway = Live::argument(call, "self");
    let problem = |key, error| async move {
        let error: String = Live::name(call, "builtins:str")
            .call("", json!([error]), json!({}))
            .await?;
        text(&Live::argument(call, "self"), key, json!({"error": error})).await
    };
    let note = match clean_title(&gateway, &title).await? {
        Ok(Some(title)) => {
            let saved: Step<Value> = gateway
                .call(
                    "persistence.aio.sessions.set_title",
                    json!([id, title]),
                    json!({}),
                )
                .await;
            match saved {
                Ok(_) => {
                    return text(
                        &gateway,
                        "gateway.reset.header_titled",
                        json!({"title": title}),
                    )
                    .await;
                }
                Err(error) if is_a(&gateway, &error, "builtins:ValueError").await? => {
                    problem("gateway.reset.title_error_untitled", error).await?
                }
                Err(_) => String::new(),
            }
        }
        Ok(None) => text(&gateway, "gateway.reset.title_empty_untitled", json!({})).await?,
        Err(error) => problem("gateway.reset.title_rejected", error).await?,
    };
    Ok(header + &note)
}
