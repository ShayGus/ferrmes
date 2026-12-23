//! `/restart` and `/update`: the gateway starts again, with the old or with a new version of Hermes.

use std::{
    io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    command::Place,
    loose::to_text,
    quoting::quote,
    step::{Step, except},
};
use crate::gateway::{
    python::json_dumps,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_restart_command",
        restart
    ),
    function!("gateway.slash_commands:_restart_notify_payload", |call| {
        let event = Live::argument(&call, "event");
        requester(&event).await
    }),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_update_command",
        update
    ),
    function!("gateway.slash_commands:_spawn_detached_update", |call| {
        let any = Live::name(&call, "sys:platform");
        let hermes: Vec<String> = call.get("hermes_cmd")?;
        let [output, code] = ["output_path", "exit_code_path"].map(|name| call.get(name));
        let (output, code): (HermesPath, HermesPath) = (output?, code?);
        if is_windows(&any).await.ok()? {
            return None;
        }
        start_update(&any, &hermes, &output.path, &code.path)
            .await
            .map(|()| Value::Null)
    }),
];

/// Starts the gateway again after the work that runs now.
async fn restart(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let event = place.event();
    // An app can send the command again when the old gateway ended before it said that it has it. Without this check
    // each new gateway would start again.
    if place.ask("_is_stale_restart_redelivery", [&event]).await? {
        let app = place.from.platform.as_ref().map_or("?", |app| &app.value);
        let number: Value = event.field("platform_update_id").await?;
        tracing::info!(
            "Ignoring redelivered /restart (platform={app}, update_id={number}) — already processed by a previous \
             gateway instance."
        );
        return Ok("".into());
    }
    let field = async |name| {
        gateway
            .field::<Value>(name)
            .await
            .map(|value| is_true(&value))
    };
    if field("_restart_requested").await? || field("_draining").await? {
        let count: i64 = place.ask("_running_agent_count", ()).await?;
        if count != 0 {
            let values = json!({"count": count});
            return Ok(place.text("gateway.draining", values).await?.into());
        }
        return place
            .brief_text("gateway.restart.in_progress", json!({}))
            .await;
    }
    let is_by_service = place
        .function("gateway.restart:is_gateway_supervisor_process", ())
        .await?
        || place
            .function("gateway.restart:is_container_restart_context", ())
            .await?;
    if !is_by_service && let Some(problem) = cannot_start(gateway).await? {
        return Ok(problem);
    }
    // The new gateway tells the person that it is there. The second file stays, because the app can send the command
    // again much later.
    let requester = async {
        let requester: Value = place
            .function("gateway.slash_commands:_restart_notify_payload", [&event])
            .await?;
        remember_source(place).await?;
        Ok(requester)
    };
    write_note(place, ".restart_notify.json", requester, "notify file").await?;
    let command = this_command(place);
    let file = ".restart_last_processed.json";
    write_note(place, file, command, "dedup marker").await?;
    let count: i64 = place.ask("_running_agent_count", ()).await?;
    let (answer, is_sent) = if count == 0 {
        // The end comes at once, so the answer must go first.
        let answer = place
            .brief_text("gateway.restart.restarting", json!({}))
            .await?;
        let tell = "gateway.restart_ack:send_restart_ack";
        let args = (gateway, place.app().await?, &event, &answer);
        let sent: Value = place.function(tell, args).await?;
        (answer, is_true(&sent))
    } else {
        let values = json!({"count": count});
        let answer = place.text("gateway.draining", values).await?;
        (answer.into(), false)
    };
    // A service such as systemd starts the gateway again. Without one, a helper does it.
    let named = json!({"detached": !is_by_service, "via_service": is_by_service});
    gateway
        .call_named::<Value>("request_restart", (), named)
        .await?;
    Ok(if is_sent { Value::Null } else { answer })
}

/// Why no new gateway can start. An update can delete the program while the gateway runs. Then the old one goes on.
async fn cannot_start(gateway: &Live<'_>) -> Step<Option<Value>> {
    let mut answer = None;
    let plan = async {
        // First the text, because later its module can be gone too.
        let text = "gateway.restart_launch:restart_abort_message";
        answer = gateway.other(text).child("").await?;
        let program: Value = gateway
            .function("gateway.run:_resolve_hermes_bin", ())
            .await?;
        let named = json!({"windows": is_windows(gateway).await?});
        gateway
            .other("gateway.restart_launch:plan_detached_restart")
            .make_named("", [program], named)
            .await
    };
    match except(plan.await)? {
        Ok(Some(_)) => return Ok(None),
        Ok(None) => {}
        Err(_) => tracing::warn!("Could not verify a detached restart command for /restart"),
    }
    tracing::warn!(
        "Aborted /restart: no live Hermes interpreter or launcher is reachable (the install was likely updated or \
         moved while the gateway was running); the gateway keeps running"
    );
    match answer {
        Some(answer) => answer.call("", ()).await.map(Some),
        None => Ok(Some(
            "⚠️ /restart was not started: this install could not verify a working copy of Hermes to relaunch itself \
             with. The gateway is still up and serving."
                .into(),
        )),
    }
}

async fn is_windows(any: &Live<'_>) -> Step<bool> {
    let system: String = any.other("sys:platform").field("").await?;
    Ok(system == "win32")
}

/// Writes a file for the next gateway. The restart goes on without it.
async fn write_note(
    place: &Place<'_>,
    name: &str,
    content: impl Future<Output = Step<Value>>,
    label: &str,
) -> Step<()> {
    let write = async {
        let content = content.await?;
        let home: HermesPath = place
            .gateway
            .other("gateway.run:_hermes_home")
            .field("")
            .await?;
        let path = home.path.join(name);
        let write = place
            .gateway
            .other("gateway.slash_commands:atomic_json_write");
        place
            .gateway
            .other("asyncio:to_thread")
            .call_named::<Value>(
                "",
                (write, HermesPath { path }, content),
                json!({"indent": null}),
            )
            .await
    };
    if let Err(error) = except(write.await)? {
        tracing::debug!("Failed to write restart {label}: {}", error.text());
    }
    Ok(())
}

/// The gateway keeps the source of the command, with the message that the later notice answers.
async fn remember_source(place: &Place<'_>) -> Step<()> {
    let (gateway, source) = (&place.gateway, &place.source);
    let message: Value = place.event().field("message_id").await?;
    let message: Value = if message.is_null() {
        source.field("message_id").await?
    } else {
        to_text(&message).into()
    };
    let copy = gateway
        .other("dataclasses:replace")
        .make_named("", [source], json!({"message_id": message}))
        .await;
    let copy = except(copy)?.ok().flatten();
    let copy = copy.as_ref().unwrap_or(source);
    gateway.set("_restart_command_source", copy).await
}

/// Who wrote the command, and where.
async fn requester(event: &Live<'_>) -> Step<Value> {
    let source = event.part("source").await?;
    let field = async |name| Step::Ok(source.known_field::<Value>(name).await?.unwrap_or_default());
    let app = field("platform").await?;
    let mut data = json!({
        "platform": app.get("v"), "chat_id": field("chat_id").await?,
        "chat_type": field("chat_type").await?,
    });
    let mut names = vec!["thread_id", "message_id", "profile"];
    if field("delivered_via_upstream_relay").await? == Value::Bool(true) {
        data["delivered_via_upstream_relay"] = true.into();
        names.splice(0..0, ["user_id", "scope_id"]);
    }
    for name in names {
        let value = match name {
            "message_id" => event.field(name).await?,
            name => field(name).await?,
        };
        if is_true(&value) {
            data[name] = value;
        }
    }
    Ok(data)
}

/// What tells this command from the next one: the bot that got it, and its number in the app.
async fn this_command(place: &Place<'_>) -> Step<Value> {
    let time: Value = place.function("time:time", ()).await?;
    let app = place.from.platform.as_ref().map(|app| &app.value);
    let mut data = json!({"platform": app, "requested_at": time});
    let bot = "gateway.session_identity:transport_profile_of";
    let bot: Value = place.function(bot, [&place.source]).await?;
    let number: Value = place.event().field("platform_update_id").await?;
    for (name, value) in [("transport_profile", bot), ("update_id", number)] {
        if !value.is_null() {
            data[name] = value;
        }
    }
    Ok(data)
}

/// Starts `hermes update`. The program goes on when it ends the gateway, and its files tell the next gateway what
/// came out of it.
async fn update(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let say = async |key| place.text(key, json!({})).await;
    if !can_update(place).await? {
        return say("gateway.update.platform_not_messaging").await;
    }
    if place.function("hermes_cli.config:is_managed", ()).await? {
        let action = say("gateway.update.managed_action").await?;
        let text = "hermes_cli.config:format_managed_message";
        let text: String = place.function(text, [action]).await?;
        return Ok(format!("✗ {text}"));
    }
    let folder: String = place
        .function("gateway.slash_commands:project_root_str", ())
        .await?;
    let folder = PathBuf::from(folder);
    // Another program can own this copy of Hermes, such as Docker. The text says how that one makes an update.
    if let Some((method, command)) = except(other_way(place, &folder).await)?.unwrap_or_default() {
        let values = json!({"method": method, "command": command});
        return place.text("gateway.update.not_applicable", values).await;
    }
    if !folder.join(".git").exists() {
        return say("gateway.update.not_git_repo").await;
    }
    let hermes: Value = place
        .function("gateway.run:_resolve_hermes_bin", ())
        .await?;
    if !is_true(&hermes) {
        return say("gateway.update.hermes_cmd_not_found").await;
    }
    // Before the file changes, because it names the person who can answer the questions of the update.
    if place.ask("_update_in_flight", ()).await? {
        return say("gateway.update.already_running").await;
    }
    let home: HermesPath = gateway.other("gateway.run:_hermes_home").field("").await?;
    let [waiting, output, code] = [
        ".update_pending.json",
        ".update_output.txt",
        ".update_exit_code",
    ]
    .map(|name| home.path.join(name));
    let note = update_note(place).await?;
    let write = || {
        let new = waiting.with_extension("tmp");
        std::fs::write(&new, json_dumps(&note)?)?;
        std::fs::rename(new, &waiting)?;
        remove(&code)
    };
    write().map_err(|error| HermesError::os(&error))?;
    let paths = [&output, &code].map(|path| HermesPath { path: path.clone() });
    let started = place
        .function::<Value>(
            "gateway.slash_commands:_spawn_detached_update",
            (hermes, &paths[0], &paths[1]),
        )
        .await;
    if let Err(error) = except(started)? {
        for file in [&waiting, &code] {
            remove(file).map_err(|error| HermesError::os(&error))?;
        }
        let values = json!({"error": error});
        return place.text("gateway.update.start_failed", values).await;
    }
    place
        .ask::<Value>("_schedule_update_notification_watch", ())
        .await?;
    say("gateway.update.starting").await
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Whether the message comes from an app for chats. A plugin can say so for its own app.
async fn can_update(place: &Place<'_>) -> Step<bool> {
    let (gateway, source) = (&place.gateway, &place.source);
    let app = &place.from.platform;
    if place
        .ask("_UPDATE_ALLOWED_PLATFORMS.__contains__", [app])
        .await?
    {
        return Ok(true);
    }
    let entry = async {
        let partial = gateway.other("functools:partial");
        // The profile of the bot has the plugin. That of the chat can be another one.
        let find = "gateway.platform_registry:platform_registry.get";
        let name = app.as_ref().map(|app| &app.value);
        let find = partial.make("", (gateway.other(find), name)).await?;
        let there = gateway.child("_under_authorization_profile").await?;
        let find = partial.make("", (there, source, find)).await?;
        let entry = gateway
            .make("_authorize_source_prepared", (source, find))
            .await?;
        match entry {
            Some(entry) if entry.is_true().await? => entry.field("allow_update_command").await,
            _ => Ok(Value::Null),
        }
    };
    Ok(is_true(&except(entry.await)?.unwrap_or_default()))
}

/// The program that made this copy of Hermes, and its command for an update. `None` is a copy made with git.
async fn other_way(place: &Place<'_>, folder: &Path) -> Step<Option<(String, Value)>> {
    let path = folder.to_owned();
    let method: String = place
        .function(
            "hermes_cli.config:detect_install_method",
            [HermesPath { path }],
        )
        .await?;
    if method == "git" || method == "unknown" {
        return Ok(None);
    }
    let command = "hermes_cli.config:recommended_update_command_for_method";
    let command = place.function(command, [&method]).await?;
    Ok(Some((method, command)))
}

/// Who started the update, for the gateway that runs after it.
async fn update_note(place: &Place<'_>) -> Step<Value> {
    let source = &place.from;
    let now = place
        .gateway
        .other("gateway.slash_commands:datetime")
        .part_of("now", ())
        .await?;
    let mut note = json!({
        "platform": source.platform.as_ref().map(|app| &app.value), "chat_id": source.chat_id,
        "chat_type": source.chat_type, "user_id": source.user_id,
        "session_key": place.chat_key().await?,
        "timestamp": now.call::<Value>("isoformat", ()).await?,
        "authority": place
            .function::<Value>("gateway.approval_actor:opener_authority", [place.event()])
            .await?,
    });
    let bot = "gateway.session_identity:transport_profile_of";
    for (name, value) in [
        ("thread_id", json!(source.thread_id)),
        ("message_id", place.event().field("message_id").await?),
        ("profile", json!(source.profile)),
        (
            "transport_profile",
            place.function(bot, [&place.source]).await?,
        ),
    ] {
        if is_true(&value) {
            note[name] = value;
        }
    }
    Ok(note)
}

/// Starts the program of the update in a session of its own, so that it does not end with the gateway.
async fn start_update(any: &Live<'_>, hermes: &[String], output: &Path, code: &Path) -> Step<()> {
    // An old process can have an old module without this function.
    let watch = any
        .other("hermes_cli._subprocess_compat:reap_in_background")
        .child("")
        .await?;
    let hermes: Vec<_> = hermes.iter().map(|word| quote(word)).collect();
    let (hermes, output) = (hermes.join(" "), quote(&output.to_string_lossy()));
    let new = quote(&format!("{}.tmp", code.display()));
    let code = quote(&code.to_string_lossy());
    // The gateway reads the number at the end while it waits, so the file must appear with its content.
    let command = format!(
        "PYTHONUNBUFFERED=1 {hermes} update --gateway > {output} 2>&1; rc=$?; printf '%s' \"$rc\" > {new} && mv -f \
         {new} {code}"
    );
    let setsid: Option<String> = any.function("shutil:which", ["setsid"]).await?;
    let mut words: Vec<_> = setsid.into_iter().collect();
    words.extend(["bash".to_owned(), "-c".to_owned(), command]);
    let nothing = any.other("subprocess:DEVNULL");
    let named = json!({"stdout": nothing, "stderr": nothing, "start_new_session": true});
    let program = any
        .other("subprocess:Popen")
        .make_named("", [words], named)
        .await?;
    if let Some(watch) = watch {
        watch.call::<Value>("", [program]).await?;
    }
    Ok(())
}
