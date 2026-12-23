//! The commands that change a setting: `/sethome`, `/mute`, `/busy`, `/verbose`, `/footer`, `/autoprune`, `/memory` and
//! `/skills`.

use serde_json::{Value, json};

use super::{
    agents::{change_setting, keep, settings, settings_file},
    command::{Place, execute},
    loose::text,
    step::{Step, except},
};
use crate::gateway::{
    python::words,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_autoprune_command",
        autoprune
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_set_home_command",
        set_home
    ),
    function!("gateway.slash_commands:_home_thread_from_source", |call| {
        let source = Live::argument(&call, "source");
        home_thread(&source).await
    }),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_mute_command",
        mute
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._mute_drops",
        |call| {
            let gateway = Live::argument(&call, "self");
            let event = Live::argument(&call, "event");
            is_muted(&gateway, &event).await
        }
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_busy_command",
        busy
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_verbose_command",
        verbose
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_footer_command",
        footer
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_memory_command",
        memory
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_skills_command",
        skills
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._write_approval_setter.<locals>._set_approval",
        |call| {
            let gateway = Live::argument(&call, "self");
            let is_on = is_true(&call.get("enabled")?);
            let (key, file) = (call.get("session_key")?, call.get("config_path")?);
            let section: String = call.get("section")?;
            let set = set_review(&gateway, &section, is_on, key, file).await;
            set.map(|()| Value::Null)
        }
    ),
];

/// Whether Hermes can delete old files when the disk is full.
async fn autoprune(place: &Place<'_>) -> Step<Value> {
    let args: Value = place.event().call("get_command_args", ()).await?;
    let reply = execute(&place.gateway, "autoprune", json!({"args": args})).await?;
    let answer = reply.field("text").await?;
    // A change that could not be saved, or a question, leaves the notice there.
    if !place.args().await?.is_empty()
        && place
            .function("hermes_cli.prune_advisor:answered", ())
            .await?
    {
        let clear = "gateway.run_housekeeping_disk:clear_local_auto_prune_notice";
        let args = (&place.gateway, &place.source);
        place.function::<Value>(clear, args).await?;
    }
    Ok(answer)
}

/// Makes this chat the one that gets the messages without a chat, such as those of planned work.
async fn set_home(place: &Place<'_>) -> Step<String> {
    let failed = async |problem: Value| {
        let values = json!({"error": problem});
        place.text("gateway.set_home.save_failed", values).await
    };
    let problem = async |key| {
        let problem = place.text(key, json!({})).await?;
        failed(problem.into()).await
    };
    let (gateway, source) = (&place.gateway, &place.from);
    let Some(app) = &source.platform else {
        return problem("gateway.set_home.err_missing_platform").await;
    };
    let is_by_relay = source.delivered_via_upstream_relay;
    if is_by_relay && !relay_knows(place).await? {
        return problem("gateway.set_home.err_relay_unauthenticated").await;
    }
    let known = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let chat = source.chat_id.as_deref().unwrap_or("None");
    let name = known(&source.chat_name).or_else(|| source.chat_id.clone());
    let thread: Option<String> = place
        .function(
            "gateway.slash_commands:_home_thread_from_source",
            [&place.source],
        )
        .await?;
    let home = json!({
        "platform": app, "chat_id": chat, "name": name, "thread_id": thread,
        "user_id": known(&source.user_id), "scope_id": known(&source.scope_id),
    });
    let home = gateway
        .other("gateway.config:HomeChannel")
        .part_of_named("", (), home)
        .await?;
    // The file with the settings can keep more about the chat than the variables below.
    let saved = gateway
        .other("gateway.slash_commands:persist_home_channel")
        .call_named::<Value>("", [&home], json!({"enabled_if_new": !is_by_relay}))
        .await;
    if let Err(error) = except(saved)? {
        return failed(json!(error)).await;
    }
    let values = [
        ("gateway.run:_home_target_env_var", chat),
        (
            "gateway.run:_home_thread_env_var",
            thread.as_deref().unwrap_or_default(),
        ),
    ];
    let save = async {
        for (name, value) in values {
            let name: Value = place.function(name, [&app.value]).await?;
            let save = "hermes_cli.config:save_env_value";
            place.function::<Value>(save, (name, value)).await?;
        }
        Ok(())
    };
    if let Err(error) = except(save.await)? {
        let error = error.text();
        tracing::warn!("Home config saved but legacy env persistence failed: {error}");
    }
    // The gateway tells this chat about a restart before it reads the file again.
    let settings = gateway
        .other("gateway.config:PlatformConfig")
        .part_of_named("", (), json!({"enabled": !is_by_relay}))
        .await?;
    gateway
        .part_of("config.platforms.setdefault", (app, &settings))
        .await?
        .set("home_channel", &home)
        .await?;
    let values = json!({"name": name, "chat_id": source.chat_id});
    place.text("gateway.set_home.success", values).await
}

/// Whether the relay says who wrote the message, and speaks for this app.
async fn relay_knows(place: &Place<'_>) -> Step<bool> {
    let (gateway, source) = (&place.gateway, &place.from);
    let relay = match gateway.child("_intake_adapter_for").await? {
        Some(find) => find.make("", [&place.source]).await?,
        None => None,
    };
    let speaks_for = match &relay {
        Some(relay) => relay.child("fronts_platform").await?,
        None => None,
    };
    let is_known = source.user_id.as_ref().is_some_and(|id| !id.is_empty());
    match speaks_for {
        Some(speaks_for) if is_known && !["local", "relay"].contains(&source.app()) => {
            let answer: Value = speaks_for.call("", [&source.platform]).await?;
            Ok(is_true(&answer))
        }
        _ => Ok(false),
    }
}

/// The thread that belongs to the home. In Slack a message outside of a thread has its own id as its thread, and
/// that is no place where a later message can go.
async fn home_thread(source: &Live<'_>) -> Step<Option<String>> {
    let field = async |name| Step::Ok(source.known_field::<Value>(name).await?.unwrap_or_default());
    let thread = text(&field("thread_id").await?);
    if thread.is_empty() {
        return Ok(None);
    }
    let app = field("platform").await?;
    let is_slack = app["v"] == "slack" && app["$enum"] == "gateway.config:Platform";
    let is_own = is_slack && text(&field("message_id").await?) == thread;
    Ok((!is_own).then_some(thread))
}

/// Switches off the answers in this chat, for a while or until the next `/mute`. The commands still work.
async fn mute(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let key: Value = place.ask("_voice_key_for_source", [&place.source]).await?;
    let at: Value = place.event().field("_received_at").await?;
    let wanted = place.args().await?.to_lowercase();
    send_waiting_text(place, &key).await?;
    let at = json!({"at": at});
    if wanted.is_empty()
        && gateway
            .other("gateway.chat_mute:clear_chat_mute")
            .call_named("", [&key], at.clone())
            .await?
    {
        return place.text("gateway.mute.unmuted", json!({})).await;
    }
    let time = gateway.other("gateway.chat_mute:parse_mute_duration");
    let time = time.part_of("", [&wanted]).await?;
    if !time.value::<bool>(0).await? {
        return place.text("gateway.mute.usage", json!({})).await;
    }
    let seconds: Value = time.value(1).await?;
    let entry: Value = gateway
        .other("gateway.chat_mute:set_chat_mute")
        .call_named("", (&key, &seconds), at)
        .await?;
    if seconds.is_null() {
        return place.text("gateway.mute.muted_indefinite", json!({})).await;
    }
    let remaining: Value = place
        .function("gateway.chat_mute:format_remaining", [entry])
        .await?;
    let values = json!({"remaining": remaining});
    place.text("gateway.mute.muted_timed", values).await
}

/// The app collects the parts of a long text before it gives them to the agent. What came before `/mute` goes to the
/// agent now, and what comes after it is new.
async fn send_waiting_text(place: &Place<'_>, key: &Value) -> Step<()> {
    let app = place
        .gateway
        .make("_intake_adapter_for", [&place.source])
        .await?;
    let Some(app) = app else { return Ok(()) };
    let class = "gateway.platforms.base:BasePlatformAdapter";
    if !app.is_one_of(&[class]).await? {
        return Ok(());
    }
    let waiting = app.part_of("_pending_text_batches.items", ()).await?;
    let waiting = app.other("builtins:list").part_of("", [waiting]).await?;
    for index in 0..waiting.length().await? {
        let batch = waiting.item(index).await?;
        let Some(batch) = batch else { continue };
        let (name, event) = (batch.value::<Value>(0).await?, batch.item(1).await?);
        let Some(event) = event else { continue };
        let source = event.child("source").await?;
        if place
            .ask::<Value>("_voice_key_for_source", [source])
            .await?
            != *key
        {
            continue;
        }
        // It runs on its own, because it can wait for the same chat that `/mute` holds.
        let send = app.later("_flush_text_batch_now", [name]).await?;
        let task = app.other("asyncio:ensure_future");
        keep(&app, task.later("", [send]).await?.as_ref()).await?;
    }
    Ok(())
}

/// Whether `/mute` drops a message. A message that the gateway took before is not looked at again.
async fn is_muted(gateway: &Live<'_>, event: &Live<'_>) -> Step<bool> {
    let taken = gateway
        .other("gateway.session_ingress:executing_admission")
        .make("get", ())
        .await?;
    if let Some(taken) = taken
        && taken.is_true().await?
    {
        return Ok(false);
    }
    if !gateway
        .function("gateway.slash_commands:any_mutes", ())
        .await?
    {
        return Ok(false);
    }
    // The key belongs to the bot that got the message, as for `/voice`.
    let source = event.child("source").await?;
    let key: Value = gateway.call("_voice_key_for_source", [source]).await?;
    gateway
        .function("gateway.slash_commands:event_muted", (event, key))
        .await
}

/// The chat in the terminal or in the desktop app that the message comes from. A chat app has none.
async fn local<'a>(place: &Place<'a>) -> Step<Option<Live<'a>>> {
    let find = "gateway.session_setting_commands:local_live";
    let args = (&place.gateway, &place.source);
    place.gateway.made_by(find, args).await
}

/// What a message does while the agent works: it waits, it goes to the agent, or it stops the agent.
async fn busy(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let wanted = place.args().await?.to_lowercase();
    let local = local(place).await?;
    let about = async |mode: &str, form| {
        let key = format!("gateway.busy.behavior_{mode}_{form}");
        place.text(&key, json!({})).await
    };
    let is_mode = |mode| ["queue", "steer", "interrupt"].contains(&mode);
    if wanted.is_empty() || wanted == "status" {
        let mode: String = if let Some(local) = &local {
            let find = "gateway.session_setting_commands:session_busy_mode";
            place.function(find, (gateway, local)).await?
        } else {
            let source = [&place.source];
            place.ask("_effective_busy_input_mode", source).await?
        };
        let known = if is_mode(&mode) { &mode } else { "interrupt" };
        let values = json!({"mode": mode, "behavior": about(known, "short").await?});
        return place.brief_text("gateway.busy.status", values).await;
    }
    if !is_mode(&wanted) {
        let values = json!({"arg": wanted});
        return place.brief_text("gateway.busy.unknown_mode", values).await;
    }
    let saved: Value = place
        .function(
            "cli:save_config_value",
            ("display.busy_input_mode", &wanted),
        )
        .await?;
    if !is_true(&saved) {
        return place
            .brief_text("gateway.busy.save_failed", json!({}))
            .await;
    }
    if let Some(local) = &local {
        local.set("busy_input_mode", &wanted).await?;
    }
    let profile: Value = place
        .ask("_busy_profile_name_for_source", [&place.source])
        .await?;
    if is_true(&profile) {
        let args = (profile, settings(place).await?);
        place
            .ask::<Value>("_snapshot_profile_busy_modes", args)
            .await?;
    } else {
        gateway.set("_busy_input_mode", &wanted).await?;
        // The way of a text comes from it.
        let mode: Value = place.ask("_load_busy_text_mode", ()).await?;
        gateway.set("_busy_text_mode", mode).await?;
    }
    if let Some(app) = place.app().await? {
        let source = [&place.source];
        let mode: Value = place.ask("_effective_busy_text_mode", source).await?;
        app.set("_busy_text_mode", mode).await?;
    }
    let values = json!({"mode": wanted, "behavior": about(&wanted, "long").await?});
    place.brief_text("gateway.busy.set", values).await
}

/// The file with the settings, and the name of the chat app in it.
async fn display(place: &Place<'_>) -> Step<(Value, String)> {
    let file = settings_file(&place.gateway).await?;
    let app = "gateway.run:_platform_config_key";
    let app = place.function(app, [&place.from.platform]).await?;
    Ok((file, app))
}

/// How much the person sees of the tools that the agent uses. Without an argument it goes to the next step.
async fn verbose(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let (file, app) = display(place).await?;
    let local = local(place).await?;
    let read = async {
        let settings = settings(place).await?;
        let path = (&settings, "display", "tool_progress_command");
        let is_open: Value = place
            .function("gateway.slash_commands:cfg_get", path)
            .await?;
        let is_open: bool = gateway
            .other("utils:is_truthy_value")
            .call_named("", [is_open], json!({"default": false}))
            .await?;
        Ok((Some(settings), is_open))
    };
    let (settings, is_open) = except(read.await)?.unwrap_or_default();
    // In a chat app the user must allow it first.
    if !is_open && local.is_none() {
        return place.text("gateway.verbose.not_enabled", json!({})).await;
    }
    let mut steps = vec!["off", "new", "all", "verbose"];
    if local.is_none() {
        // The tools go to a file and not to the chat.
        steps.push("log");
    }
    let now: Option<Value> = match &local {
        Some(local) => local.known_field("tool_progress_mode").await?,
        None => None,
    };
    let now = if let Some(now) = now.filter(is_true) {
        now
    } else {
        let settings = settings.map_or(json!({}), |settings| json!(settings));
        let args = (settings, &app, "tool_progress", "all");
        place
            .function("gateway.display_config:resolve_display_setting", args)
            .await?
    };
    let wanted = place.args().await?.to_lowercase();
    if !wanted.is_empty() && !steps.contains(&wanted.as_str()) {
        let values = json!({"modes": steps.join("|")});
        return place.text("gateway.verbose.usage", values).await;
    }
    let step = if wanted.is_empty() {
        let all = 2;
        let now = steps.iter().position(|step| now == **step).unwrap_or(all);
        steps[(now + 1) % steps.len()]
    } else {
        &wanted
    };
    if let Some(local) = &local {
        local.set("tool_progress_mode", step).await?;
    }
    let about = format!("gateway.verbose.mode_{step}");
    let about = place.text(&about, json!({})).await?;
    let path = ["display", "platforms", &app, "tool_progress"];
    let end = match except(change_setting(gateway, &file, &path, step).await)? {
        Ok(()) => {
            let values = json!({"platform": app});
            place.text("gateway.verbose.saved_suffix", values).await?
        }
        Err(error) => {
            tracing::warn!("Failed to save tool_progress mode: {}", error.text());
            let values = json!({"error": error});
            place.text("gateway.verbose.save_failed", values).await?
        }
    };
    Ok(about + "\n" + &end)
}

/// Switches the line under each answer that shows the model and how full its memory is.
async fn footer(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let (file, app) = display(place).await?;
    let wanted = place.args().await?.to_lowercase();
    let settings = match except(settings(place).await)? {
        Ok(settings) => settings,
        Err(error) => {
            let values = json!({"error": error});
            return place.text("gateway.config_read_failed", values).await;
        }
    };
    let now = gateway
        .other("gateway.runtime_footer:resolve_footer_config")
        .part_of("", (&settings, &app))
        .await?;
    let is_on = is_true(&now.call("__getitem__", ["enabled"]).await?);
    let state = async |is_on| {
        let state = if is_on { "on" } else { "off" };
        let key = format!("gateway.footer.state_{state}");
        place.text(&key, json!({})).await
    };
    let fields: Option<Vec<String>> = now.call("get", ["fields"]).await?;
    let fields = fields.unwrap_or_default();
    let is_on = match wanted.as_str() {
        "status" | "?" => {
            let fields = fields.join(", ");
            let values = json!({"state": state(is_on).await?, "fields": fields, "platform": app});
            return place.text("gateway.footer.status", values).await;
        }
        "" => !is_on,
        "on" | "enable" | "true" | "1" => true,
        "off" | "disable" | "false" | "0" => false,
        _ => return place.text("gateway.footer.usage", json!({})).await,
    };
    // All chats on this computer have one setting. A chat app changes the one for all apps.
    let mut path = vec!["display"];
    if place.from.app() == "local" {
        path.extend(["platforms", &app]);
    }
    path.extend(["runtime_footer", "enabled"]);
    if let Err(error) = except(change_setting(gateway, &file, &path, is_on).await)? {
        let text = error.text();
        tracing::warn!("Failed to save runtime_footer.enabled: {text}");
        let values = json!({"error": error});
        return place.text("gateway.config_save_failed", values).await;
    }
    let mut example = String::new();
    if is_on {
        let line = footer_line(place, &settings, fields).await?;
        if is_true(&line) {
            let values = json!({"preview": line});
            example = place.text("gateway.footer.example_line", values).await?;
        }
    }
    let values = json!({"state": state(is_on).await?, "example": example});
    place.text("gateway.footer.saved", values).await
}

/// The line as it looks with the model of the next message.
async fn footer_line(place: &Place<'_>, settings: &Live<'_>, fields: Vec<String>) -> Step<Value> {
    let gateway = &place.gateway;
    let named = json!({"source": place.source, "user_config": settings});
    let route = gateway.part_of_named("_resolve_session_agent_runtime", (), named);
    let model = async { route.await?.value::<Value>(0).await };
    let model = if let Ok(model) = except(model.await)? {
        model
    } else {
        tracing::debug!("Footer preview: session runtime unresolvable");
        let find = "gateway.run:_resolve_gateway_model";
        place.function(find, [settings]).await?
    };
    let fields = if fields.is_empty() {
        ["model", "context_pct", "cwd"].map(str::to_owned).into()
    } else {
        fields
    };
    let named = json!({
        "model": Some(model).filter(is_true), "context_tokens": 0, "context_length": null,
        "fields": fields,
    });
    gateway
        .other("gateway.runtime_footer:format_runtime_footer")
        .call_named("", (), named)
        .await
}

/// The new facts that wait for a yes of the person, and whether the agent must ask before it keeps one.
async fn memory(place: &Place<'_>) -> Step<String> {
    // No agent has the file open here, so it is read new.
    let store = place
        .gateway
        .made_by("tools.memory_tool:load_on_disk_store", ())
        .await?;
    let kind = place.gateway.other("approval.write_approval:MEMORY");
    let args = place.args().await?;
    let named = json!({
        "memory_store": store, "set_mode_fn": review_setter(place, "memory").await?,
    });
    let args = (kind, words(&args).collect::<Vec<_>>());
    let answer: Option<String> = place
        .gateway
        .other("hermes_cli.write_approval_commands:handle_pending_subcommand")
        .call_named("", args, named)
        .await?;
    match answer {
        Some(answer) => Ok(answer),
        None => {
            place
                .text("gateway.memory.unknown_subcommand", json!({}))
                .await
        }
    }
}

/// The new skills that wait for a yes of the person. They can be answered also after the question was switched off.
async fn skills(place: &Place<'_>) -> Step<String> {
    const LONGEST: usize = 3000;
    let gateway = &place.gateway;
    let kind = gateway.other("approval.write_approval:SKILLS");
    let args = place.args().await?;
    let args: Vec<_> = words(&args).collect();
    let action = args.first().map(|word| word.to_lowercase());
    let action = action.unwrap_or_default();
    let is_on: Value = place
        .function("approval.write_approval:write_approval_enabled", [&kind])
        .await?;
    if !is_true(&is_on) && action != "approval" && action != "mode" {
        let count: i64 = place
            .function("approval.write_approval:pending_count", [&kind])
            .await?;
        if count == 0 {
            return place.text("gateway.skills.gate_off", json!({})).await;
        }
    }
    let named = json!({"set_mode_fn": review_setter(place, "skills").await?});
    let answer: Option<String> = gateway
        .other("hermes_cli.write_approval_commands:handle_pending_subcommand")
        .call_named("", (&kind, &args), named)
        .await?;
    let Some(answer) = answer else {
        let key = "gateway.skills.unknown_subcommand";
        return place.text(key, json!({})).await;
    };
    if action == "diff"
        && let Some((end, _)) = answer.char_indices().nth(LONGEST)
    {
        // A chat cannot show all of it. The text says where the file is.
        let id = args.get(1).copied().unwrap_or("<id>");
        let values = json!({"pending_id": id});
        let more = place.text("gateway.skills.diff_truncated", values).await?;
        return Ok(answer[..end].to_owned() + &more);
    }
    Ok(answer)
}

/// The function that switches the question on or off.
async fn review_setter<'a>(place: &Place<'a>, section: &str) -> Step<Option<Live<'a>>> {
    let known = json!({
        "self": place.gateway, "section": section, "session_key": place.chat_key().await?,
        "config_path": settings_file(&place.gateway).await?,
    });
    let name = "gateway.slash_commands:GatewaySlashCommandsMixin._write_approval_setter.<locals>._set_approval";
    place.gateway.callback(name, known, &["enabled"]).await
}

async fn set_review(
    gateway: &Live<'_>,
    section: &str,
    is_on: bool,
    key: Value,
    file: Value,
) -> Step<()> {
    let path = [section, "write_approval"];
    change_setting(gateway, &file, &path, is_on).await?;
    // The next message makes a new agent, which reads the setting.
    gateway.call::<Value>("_evict_cached_agent", [key]).await?;
    Ok(())
}
