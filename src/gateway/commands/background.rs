//! Work next to the chat: `/bg` starts an agent of its own, `/btw` asks a question on the side, and `/kanban` uses the
//! board with the tasks.

use std::sync::LazyLock;

use chrono::Local;
use regex::Regex;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    command::{Place, preview},
    loose::text,
    quoting,
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::{pattern, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_background_command",
        background
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_btw_command",
        ask_aside
    ),
    function!(ASIDE, |call| {
        let app = Live::optional(&call, "adapter");
        let answer = Live::argument(&call, "answer");
        let question: String = call.get("preview")?;
        let to = (call.get("chat_id")?, call.get("metadata")?);
        let done = answer_aside(&answer, app.as_ref(), &question, to).await;
        done.map(|()| Value::Null)
    })
    .in_step(),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_kanban_command",
        kanban
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._kanban_auto_subscribe",
        |call| {
            let place = Place::of_event(&call).await?;
            let (task, board) = (call.get("task_id")?, call.get("requested_board")?);
            follow_task(&place, task, board).await
        }
    )
    .in_step(),
    function!(FOLLOW, |call| {
        let any = Live::argument(&call, "self");
        let followed = add_follower(&any, call.get("board")?, call.get("follower")?);
        followed.await
    }),
];

const ASIDE: &str = "gateway.slash_commands:GatewaySlashCommandsMixin._handle_btw_command.<locals>._run_side_question";
const FOLLOW: &str =
    "gateway.slash_commands:GatewaySlashCommandsMixin._kanban_auto_subscribe.<locals>._sub";

/// Gives a task to a new agent. Its answer comes to the same chat, but the chat does not remember it.
async fn background(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let task = place.args().await?;
    if task.is_empty() {
        return place.text("gateway.background.usage", json!({})).await;
    }
    let random = &Uuid::new_v4().simple().to_string()[..6];
    let id = format!("bg_{}_{random}", Local::now().format("%H%M%S"));
    let event = place.event();
    let files = async |field| match event.field::<Option<Vec<Value>>>(field).await {
        Ok(files) => Ok(files.unwrap_or_default()),
        Err(error) => Err(error),
    };
    let named = json!({
        "event_message_id":
            place.ask::<Value>("_reply_anchor_for_event", [&event]).await?,
        "media_urls": files("media_urls").await?, "media_types": files("media_types").await?,
    });
    let args = (&task, &place.source, &id);
    let work = gateway
        .later_named("_run_background_task", args, named)
        .await?;
    place.ask::<Value>("_track_background_task", [work]).await?;
    let values = json!({"preview": preview(&task), "task_id": id});
    place.text("gateway.background.started", values).await
}

/// Answers a question with what the chat knows, while the agent goes on. The chat does not remember it.
async fn ask_aside(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let say = async |key| Ok(place.text(key, json!({})).await?.into());
    let question = place.args().await?;
    if question.is_empty() {
        return say("gateway.btw.usage").await;
    }
    let chat = place.chat().await?;
    let messages = gateway
        .make("async_session_store.load_transcript", [&chat.id])
        .await;
    let messages = match except(messages)? {
        Ok(messages) => messages,
        Err(error) => {
            let unreadable = "gateway.session_transcript:TranscriptReadError";
            if is_a(gateway, &error, &[unreadable]).await? {
                let answer = "gateway.slash_commands_status:history_unreadable";
                return place.function(answer, ()).await;
            }
            return Err(error);
        }
    };
    let messages = match messages {
        Some(messages) if messages.is_true().await? => messages,
        _ => return say("gateway.btw.no_history").await,
    };
    let route = gateway.part_of_named(
        "_resolve_session_agent_runtime",
        (),
        json!({"source": place.source}),
    );
    let route = async {
        let route = route.await?;
        let provider = route.item(1).await?;
        Ok((route.value::<Value>(0).await?, provider))
    };
    let (model, provider) = except(route.await)?.unwrap_or_default();
    let get = async |name| match &provider {
        Some(provider) => provider.call::<Value>("get", [name]).await,
        None => Ok(Value::Null),
    };
    if !is_true(&get("api_key").await?) {
        return say("gateway.btw.no_provider").await;
    }
    let runtime = json!({
        "model": model, "provider": get("provider").await?, "base_url": get("base_url").await?,
        "api_key": get("api_key").await?, "api_mode": get("api_mode").await?, "session_id": chat.id,
    });
    let messages = gateway.made_by("builtins:list", [messages]).await?;
    // With the agent of the chat the model does not read the whole chat again, which costs less.
    let agent = async {
        let key = place.chat_key().await?;
        gateway.make("_cached_agent_for", [key]).await
    };
    let agent = except(agent.await)?.unwrap_or_default();
    let named = json!({"parent_agent": agent, "main_runtime": runtime});
    let answer = gateway.other("agent.side_question:answer_side_question");
    let answer = gateway
        .other("functools:partial")
        .part_of_named("", (answer, &question, messages), named)
        .await?;
    let metadata: Value = place.ask("_reply_metadata", [place.event()]).await?;
    let preview = preview(&question);
    let known = json!({
        "answer": answer, "adapter": place.app().await?, "chat_id": place.from.chat_id,
        "metadata": metadata, "preview": preview,
    });
    let work = match gateway.callback(ASIDE, known, &[]).await? {
        Some(work) => work.later("", ()).await?,
        None => None,
    };
    place.ask::<Value>("_track_background_task", [work]).await?;
    let started = place.text("gateway.btw.started", json!({"preview": preview}));
    Ok(started.await?.into())
}

/// Waits for the answer and sends it. `to` has the chat and the thread.
async fn answer_aside(
    answer: &Live<'_>,
    app: Option<&Live<'_>>,
    question: &str,
    to: (Value, Value),
) -> Step<()> {
    let say = async |key, name: &str, value: Value| {
        let values = json!({"preview": question, name: value});
        super::command::text(answer, key, values).await
    };
    let given = async {
        let given: Value = answer.function("asyncio:to_thread", [answer]).await?;
        say("gateway.btw.answer", "answer", text(&given).into()).await
    };
    let reply = match except(given.await)? {
        Ok(reply) => reply,
        Err(error) => {
            tracing::warn!("/btw side question failed: {}", error.text());
            say("gateway.btw.failed", "error", json!(error)).await?
        }
    };
    if let Some(app) = app {
        let (chat, metadata) = to;
        app.call_named::<Value>("send", (chat, reply), json!({"metadata": metadata}))
            .await?;
    }
    Ok(())
}

/// Runs a command of the board. The chat hears of a task that it makes.
async fn kanban(place: &Place<'_>) -> Step<String> {
    /// What the board writes about a new task.
    static CREATED: LazyLock<Regex> = LazyLock::new(|| pattern(r"Created\s+(t_[0-9a-f]+)\b"));
    const LONGEST: usize = 3800;
    let written: Option<String> = place.event().field("text").await?;
    let written = written.unwrap_or_default();
    let command = strip(&written).trim_start_matches('/');
    let command = match command.strip_prefix("kanban") {
        Some(rest) => strip(rest),
        None => command,
    };
    let words = quoting::split(command)
        .map_err(|problem| HermesError::new("builtins:ValueError", problem.to_string()))?;
    let mut words = words.into_iter();
    let (mut board, mut action) = (None, None);
    while let Some(word) = words.next() {
        if word == "--board" {
            board = words.next().or(board);
        } else if let Some(name) = word.strip_prefix("--board=") {
            board = Some(name.to_owned());
        } else {
            action = Some(word);
            break;
        }
    }
    let run = place.gateway.other("hermes_cli.kanban:run_slash");
    let mut output: String = match except(place.off_loop((run, command)).await)? {
        Ok(output) => output,
        Err(error) => {
            let values = json!({"error": error});
            return place.text("gateway.kanban.error_prefix", values).await;
        }
    };
    let created = CREATED.captures(&output).map(|found| found[1].to_owned());
    if let Some(task) = created.filter(|_| action.as_deref() == Some("create")) {
        let follow = async {
            let args = (place.event(), &task, board);
            if place.ask::<bool>("_kanban_auto_subscribe", args).await? {
                let values = json!({"task_id": task});
                let line = place.text("gateway.kanban.subscribed_suffix", values);
                return Ok(Some(line.await?));
            }
            Step::Ok(None)
        };
        match follow.await {
            Ok(Some(line)) => {
                output.truncate(output.trim_end().len());
                output = output + "\n" + &line;
            }
            Ok(None) => {}
            // The board can also end the work of Python when its settings cannot be read. The task is there.
            Err(error)
                if !error.is_cancel() || error.class_name() == "ConfigBackendUnavailable" =>
            {
                let error = error.text();
                tracing::warn!("kanban create auto-subscribe failed: {error}");
            }
            Err(error) => return Err(error),
        }
    }
    if let Some((end, _)) = output.char_indices().nth(LONGEST) {
        output.truncate(end);
        let more = place.text("gateway.kanban.truncated_suffix", json!({}));
        output = output + "\n" + &more.await?;
    }
    if output.is_empty() {
        return place.text("gateway.kanban.no_output", json!({})).await;
    }
    Ok(output)
}

/// The chat gets a message when the task changes, and the agent of the chat goes on then. `false` means that the
/// user switched this off, or that the message has no chat.
async fn follow_task(place: &Place<'_>, task: Value, board: Value) -> Step<bool> {
    let source = &place.source;
    let field = async |name: &str| {
        let value: Option<AnyText> = source.known_field(name).await?;
        Step::Ok(value.map(|text| text.0).filter(|text| !text.is_empty()))
    };
    let app: Value = source.known_field("platform").await?.unwrap_or_default();
    let app = app.get("v").map_or_else(|| text(&app), text).to_lowercase();
    let (chat, kind) = (field("chat_id").await?, field("chat_type").await?);
    let mut metadata: Value = place.ask("_reply_metadata", [place.event()]).await?;
    if !is_true(&metadata) {
        metadata = Value::Null;
    }
    if let (Value::Object(metadata), Some(kind)) = (&mut metadata, &kind) {
        metadata
            .entry("chat_type")
            .or_insert_with(|| kind.as_str().into());
    }
    if app.is_empty() || chat.is_none() {
        return Ok(false);
    }
    let profile = if let Some(profile) = field("profile").await? {
        json!(profile)
    } else {
        let known: Option<Value> = place
            .gateway
            .known_field("_kanban_notifier_profile")
            .await?;
        match known.filter(is_true) {
            Some(profile) => profile,
            None => place.ask("_active_profile_name", ()).await?,
        }
    };
    let follower = json!({
        "task_id": task, "platform": app, "chat_id": chat, "chat_type": kind,
        "thread_id": field("thread_id").await?, "user_id": field("user_id").await?,
        // Some apps have a second id that stays the same. The key of the chat has it.
        "user_id_alt": field("user_id_alt").await?,
        "notifier_profile": profile, "delivery_mode": "notify+wake", "delivery_metadata": metadata,
    });
    let known = json!({"self": place.gateway, "board": board, "follower": follower});
    let follow = place.gateway.callback(FOLLOW, known, &[]).await?;
    place.off_loop([follow]).await
}

/// Writes the chat to the board. All of it happens in one thread, because the connection belongs to it.
async fn add_follower(any: &Live<'_>, board: Value, follower: Value) -> Step<bool> {
    let settings = any.made_by("hermes_cli.config:load_config", ()).await?;
    let path = (&settings, "kanban", "auto_subscribe_on_create");
    let is_on: Value = any
        .other("gateway.slash_commands:cfg_get")
        .call_named("", path, json!({"default": true}))
        .await?;
    if !is_true(&is_on) {
        return Ok(false);
    }
    let board = any
        .other("hermes_cli.kanban_db_connect:connect")
        .part_of_named("", (), json!({"board": board}))
        .await?;
    let added = write_follower(&board, follower).await;
    let closed = board.call::<Value>("close", ()).await;
    added.and_then(|()| closed.map(|_| true))
}

async fn write_follower(board: &Live<'_>, follower: Value) -> Step<()> {
    let list = "hermes_cli.kanban_db_notify:list_notify_subs";
    let all: Vec<Value> = board.function(list, (board, &follower["task_id"])).await?;
    // The same command can come again. The person can have changed how the messages come, and that stays.
    let is_there = all.iter().any(|old| {
        old["platform"] == follower["platform"]
            && old["chat_id"] == follower["chat_id"]
            && text(&old["thread_id"]) == text(&follower["thread_id"])
    });
    if !is_there {
        board
            .other("hermes_cli.kanban_db_notify:add_notify_sub")
            .call_named::<Value>("", [board], follower)
            .await?;
    }
    Ok(())
}
