//! What the gateway does for a chat after it starts again: it goes on with a turn that the restart stopped, and it
//! says "restarted" to the person who asked for it. It is all of `gateway/run_restored_delivery.py` and all of
//! `gateway/run_notifications_restart.py` of Hermes.

use std::{fs, path::Path, time::UNIX_EPOCH};

use serde_json::{Value, json};

use super::{
    Result, caught,
    failures::waits_for_connection,
    objects::{error_of, fields_of, is_refused, shown, translated},
    values::is_true,
};
use crate::gateway::{
    python::parse,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Dict, HermesPath, Set, Tuple},
    },
};

/// After this time, nobody gets an answer to a `/restart` any more.
const OLDEST_NOTICE: u64 = 30 * 60;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_restored_delivery:resume_pending_candidates",
        &[],
        |call, platform: Value| async {
            let runner = Live::argument(call, "runner");
            let stopped = match caught(stopped_chats(&runner, &platform).await)? {
                Ok(stopped) => stopped,
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("Failed to enumerate resume-pending sessions: {error}");
                    return Ok(None);
                }
            };
            let is_loop = !stopped.is_empty() && is_in_loop(&runner).await?;
            Ok((!is_loop).then_some(stopped))
        }
    ),
    flow!(
        "gateway.run_restored_delivery:resumable",
        &[],
        |call, window: Value, recheck: bool| async {
            let runner = Live::argument(call, "runner");
            let entry = Live::argument(call, "entry");
            can_go_on(&runner, &entry, window, recheck).await
        }
    ),
    flow!(
        "gateway.run_restored_delivery:resume_interruption_token",
        &[],
        |call| async { interruption(&Live::argument(call, "entry")).await }
    ),
    flow!(
        "gateway.run_restored_delivery:startup_resume_superseded",
        &[],
        |call, session_key: String| async {
            let runner = Live::argument(call, "runner");
            let event = Live::argument(call, "event");
            is_too_late(&runner, &event, &session_key).await
        }
    ),
    plain!(
        "gateway.run_notifications_restart:_notice_expired",
        &[":time.time()"],
        |call, path: HermesPath| is_too_old(&path.path, call.need(":time.time()")?)
    ),
    flow!(
        "gateway.run_notifications_restart:GatewayRestartNoticeMixin._note_restart_notice_boot",
        &[],
        |call| async { note_start(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.run_notifications_restart:GatewayRestartNoticeMixin._send_restart_notification",
        &[],
        |call, replay: bool| async { say_restarted(&Live::argument(call, "self"), replay).await }
    ),
    flow!(
        "gateway.run_notifications_restart:GatewayRestartNoticeMixin._deliver_restart_notification",
        &[],
        |call, data: Dict| async {
            let (target, is_kept) = send_restarted(&Live::argument(call, "self"), &data).await?;
            Ok(Tuple {
                items: (target, is_kept),
            })
        }
    ),
    flow!(
        "gateway.run_notifications_restart:GatewayRestartNoticeMixin._replay_restart_notices",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let again = json!({"replay": true});
            let _: Value = this
                .call_named("_send_restart_notification", (), again)
                .await?;
            let planned = "_replay_pending_planned_restart_notification";
            this.call::<Value>(planned, ()).await.map(drop)
        }
    ),
    flow!(
        "gateway.run_notifications_restart:GatewayRestartNoticeMixin._schedule_restart_notice_replay",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            // Before the first look at the notes they belong to the start, and while this program ends, they belong
            // to the next one.
            let Some(context) = this.child("_restart_notice_context").await? else {
                return Ok(());
            };
            if this.is_on("_restart_requested").await? || this.is_on("_draining").await? {
                return Ok(());
            }
            let is_waiting = this.other("gateway.run:_restart_notification_pending");
            let is_planned = this.other("gateway.run:_planned_restart_notification_pending");
            if !is_waiting.says("", ()).await? && !is_planned.says("", ()).await? {
                return Ok(());
            }
            // Not in the context of this call, which can belong to one profile.
            let context = json!({"context": context.make("copy", ()).await?});
            let work = this.make("_replay_restart_notices", ()).await?;
            let asyncio = this.other("gateway.run_notifications_restart:asyncio");
            let task = asyncio
                .part_of("get_running_loop", ())
                .await?
                .make_named("create_task", [work], context)
                .await?;
            let task = this.part_of("_retain_background_task", [task]).await?;
            let failed = ["restart notification replay failed"];
            let failed = this.make("_late_failure_callback", failed).await?;
            task.call::<Value>("add_done_callback", [failed])
                .await
                .map(drop)
        }
    ),
];

const RELAY: &str = "relay";

/// The chats with a turn that the restart stopped. A chat that still gets a saved answer is not one of them, because
/// it would get a second one.
async fn stopped_chats<'a>(runner: &Live<'a>, platform: &Value) -> Result<Vec<Live<'a>>> {
    // The relay stands for more apps.
    let relay = if platform["v"] == RELAY {
        let adapters = runner.part_of("_primary_adapters", ()).await?;
        adapters.make("get", [platform]).await?
    } else {
        None
    };
    let stands_for = match relay {
        Some(relay) => relay.method("fronts_platform").await?,
        None => None,
    };
    let store = runner.part("session_store").await?;
    store.call::<Value>("_ensure_loaded", ()).await?;
    let is_on = runner.other("gateway.delivery_ledger:ledger_enabled");
    let owed = if is_on.says("", ()).await? {
        let owed = "gateway.delivery_ledger:pending_resume_sessions";
        runner.function::<Set<Value>>(owed, ()).await?.items
    } else {
        Vec::new()
    };
    let find = async {
        let entries = store.part_of("_entries.values", ()).await?;
        let entries = runner.made_by("builtins:list", [entries]).await?;
        let entries = entries.ok_or_else(|| HermesError::new("builtins:TypeError", "no chats"))?;
        let names = [
            "resume_pending",
            "suspended",
            "resume_reason",
            "session_key",
        ];
        let mut stopped = Vec::new();
        let fields = fields_of::<(Value, Value, Value, Value)>(&entries, &names).await?;
        for (index, (is_stopped, is_paused, reason, chat)) in fields.into_iter().enumerate() {
            if !is_true(&is_stopped) || is_true(&is_paused) || owed.contains(&chat) {
                continue;
            }
            let (Some(entry), reasons) = (entries.item(index).await?, "_AUTO_RESUME_REASONS")
            else {
                continue;
            };
            let Some(origin) = entry.child("origin").await? else {
                continue;
            };
            if !runner
                .says(&format!("{reasons}.__contains__"), [reason])
                .await?
            {
                continue;
            }
            if !platform.is_null() {
                let app: Value = origin.field("platform").await?;
                let is_it = app == *platform
                    || match &stands_for {
                        Some(stands_for) => stands_for.says("", [app]).await?,
                        None => false,
                    };
                if !is_it {
                    continue;
                }
            }
            stopped.push(entry);
        }
        Ok(stopped)
    };
    store.hold("_lock", find).await
}

/// Whether the gateway started too often in a short time. One program counts as one start.
async fn is_in_loop(runner: &Live<'_>) -> Result<bool> {
    let name = "_restart_loop_tripped";
    let known: Value = runner.call("__dict__.get", [name]).await?;
    if !known.is_null() {
        return Ok(is_true(&known));
    }
    let look = async {
        let Tuple {
            items: (most, window, gap),
        }: Tuple<(Value, Value, Value)> = runner.call("_restart_loop_guard_config", ()).await?;
        let guard = runner.other("gateway.restart_loop_guard:check_and_record");
        let gap = json!({"max_gap_seconds": gap});
        guard.call_named::<Value>("", (most, window), gap).await
    };
    let is_loop = caught(look.await)?.unwrap_or_else(|error| {
        tracing::debug!("Restart-loop guard check skipped: {}", error.text());
        false.into()
    });
    runner.set(name, &is_loop).await?;
    Ok(is_true(&is_loop))
}

/// Whether the new session code of Hermes holds a message of this chat. Then that code decides.
async fn is_held(runner: &Live<'_>, session: &Value) -> Result<bool> {
    let all = "gateway.session_authorities:all_authorities";
    let Some(all) = runner.made_by(all, [runner]).await? else {
        return Ok(false);
    };
    let holds = runner.other("gateway.session_authorities:holds_admission");
    for authority in all.items().await? {
        if holds.says("", (authority, session)).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The place and the adapter for a turn that can go on now.
async fn can_go_on<'a>(
    runner: &Live<'a>,
    entry: &Live<'a>,
    window: Value,
    is_later: bool,
) -> Result<Option<Tuple<(Live<'a>, Live<'a>)>>> {
    let key: Value = entry.field("session_key").await?;
    let session: Value = entry.field("session_id").await?;
    if is_later {
        // The chat can have an answer or a new start since the first look.
        let now = "session_store.lookup_by_session_key";
        let Some(now) = runner.make(now, [&key]).await? else {
            return Ok(None);
        };
        if now.field::<Value>("session_id").await? != session
            || !now.is_on("resume_pending").await?
            || now.is_on("suspended").await?
        {
            return Ok(None);
        }
    }
    if is_held(runner, &session).await? {
        return Ok(None);
    }
    let is_fresh = runner.other("gateway.run:_is_fresh_gateway_interruption");
    let window = json!({"window_secs": window});
    let is_fresh: Value = is_fresh
        .call_named("", [stopped_at(entry).await?], window)
        .await?;
    if !is_true(&is_fresh) || runner.says("_is_session_running", [&key]).await? {
        return Ok(None);
    }
    let source = runner.part_of("_restored_source", [entry]).await?;
    let Some(adapter) = runner.make("_delivery_adapter_for", [&source]).await? else {
        let app = match source.known_field::<Value>("platform.value").await? {
            Some(app) => app,
            None => source.field("platform").await?,
        };
        let (key, app) = (shown(&key), shown(&app));
        tracing::debug!("Skipping auto-resume for {key}: adapter not ready for {app}");
        return Ok(None);
    };
    Ok(Some(Tuple {
        items: (source, adapter),
    }))
}

/// `entry.last_resume_marked_at or entry.updated_at`.
async fn stopped_at(entry: &Live<'_>) -> Result<Value> {
    let marked: Value = entry.field("last_resume_marked_at").await?;
    if is_true(&marked) {
        return Ok(marked);
    }
    entry.field("updated_at").await
}

/// The name of one interruption. It has the time when the chat started, because a compression changes the name of the
/// session.
async fn interruption(entry: &Live<'_>) -> Result<Tuple<(Value, Value)>> {
    let is_known = entry.is_on("created_at").await?;
    let chat = if is_known {
        entry.call("created_at.isoformat", ()).await?
    } else {
        entry.field("session_id").await?
    };
    Ok(Tuple {
        items: (chat, stopped_at(entry).await?),
    })
}

/// Whether something else happened in the chat since the gateway planned to go on with its turn.
async fn is_too_late(runner: &Live<'_>, event: &Live<'_>, key: &str) -> Result<bool> {
    let about: Option<Dict> = event.field("metadata").await?;
    let about = about.unwrap_or_default().0;
    let known = |name: &str| about.get(name).filter(|value| !value.is_null());
    let Some(planned) = known("resume_interruption") else {
        return Ok(false);
    };
    let store = runner.part("session_store").await?;
    let look = async {
        let Some(entry) = store.make("_entries.get", [key]).await? else {
            return Ok((None, false, false));
        };
        let now = json!(interruption(&entry).await?);
        let session: Value = entry.field("session_id").await?;
        let is_valid = entry.is_on("resume_pending").await?
            && !entry.is_on("suspended").await?
            && known("resume_session_id").is_none_or(|expected| *expected == session);
        Ok((Some(session), is_valid, now == *planned))
    };
    let (session, is_valid, is_same) = store.hold("_lock", look).await?;
    let is_admitted = match &session {
        Some(session) => is_held(runner, session).await?,
        None => false,
    };
    let is_person_waiting = is_person_waiting(runner, key).await?;
    let is_ours = match runner.make("_peek_session_state", [key]).await? {
        Some(state) => {
            let waiting = runner.other("gateway.run:_AGENT_PENDING_SENTINEL");
            let agent = state.child("turn.agent").await?;
            let is_waiting = match agent {
                Some(agent) => agent.same(&waiting).await?,
                None => false,
            };
            is_waiting
                && match known("resume_claim_ts") {
                    Some(time) => state.field::<Value>("turn.started_ts").await? == *time,
                    None => true,
                }
        }
        None => false,
    };
    if is_valid && is_same && !is_admitted && !is_person_waiting && is_ours {
        return Ok(false);
    }
    let shown = |is_it: bool| if is_it { "True" } else { "False" };
    tracing::info!(
        "Skipping superseded startup resume for {key} (valid={} same_interruption={} admitted={} human_waiting={} \
         slot_ours={})",
        shown(is_valid),
        shown(is_same),
        shown(is_admitted),
        shown(is_person_waiting),
        shown(is_ours),
    );
    Ok(true)
}

/// Whether a person wrote in this chat while the gateway started.
async fn is_person_waiting(runner: &Live<'_>, key: &str) -> Result<bool> {
    let Some(queue) = runner.child("_startup_restore_queue").await? else {
        return Ok(false);
    };
    let check = runner.method("_is_user_authorized_for_source").await?;
    for message in queue.items().await? {
        if message.is_on("internal").await? {
            continue;
        }
        let source = message.part("source").await?;
        let chat: Value = runner.call("_session_key_for_source", [&source]).await?;
        if chat != *key {
            continue;
        }
        let may_write = match &check {
            Some(check) => check.says("", [source]).await?,
            None => true,
        };
        if may_write {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_too_old(path: &Path, now: f64) -> bool {
    let changed = fs::metadata(path).and_then(|about| about.modified());
    let Ok(changed) = changed else { return true };
    let changed = changed.duration_since(UNIX_EPOCH).unwrap_or_default();
    now - changed.as_secs_f64() > std::time::Duration::from_secs(OLDEST_NOTICE).as_secs_f64()
}

/// From now on, a new connection can send the notes that are left, in the context of this moment.
async fn note_start(this: &Live<'_>) -> Result<()> {
    let name = "_restart_notice_context";
    if this.child(name).await?.is_some() {
        return Ok(());
    }
    let copy = this.other("gateway.run_notifications_restart:contextvars");
    this.set(name, copy.make("copy_context", ()).await?).await
}

/// Tells the chat that asked for the restart that the gateway is back. The note about it goes away when the chat has
/// the message, or when it can never get it. `is_again` answers only the note that the start of this program read: a
/// newer one belongs to the next restart.
async fn say_restarted(this: &Live<'_>, is_again: bool) -> Result<Option<Value>> {
    if this.child("_restart_notice_lock").await?.is_none() {
        let asyncio = this.other("gateway.run_notifications_restart:asyncio");
        let lock = asyncio.make("Lock", ()).await?;
        this.set("_restart_notice_lock", lock).await?;
    }
    if !is_again {
        this.call::<Value>("_note_restart_notice_boot", ()).await?;
    }
    let home: HermesPath = this.other("gateway.run:_hermes_home").field("").await?;
    let path = home.path.join(".restart_notify.json");
    let work = async {
        if !path.exists() {
            return Ok(None);
        }
        let (result, is_kept) = match answer_note(this, &path, is_again).await {
            // A stop in the middle does not show that the chat has the message.
            Err(error) if error.is_cancel() => (Err(error), true),
            Err(_) => {
                tracing::warn!("Restart notification failed");
                (Ok(None), false)
            }
            Ok((target, is_kept)) => (Ok(target), is_kept),
        };
        if !is_kept {
            remove(&path)?;
        }
        result
    };
    this.hold("_restart_notice_lock", work).await
}

/// `path.unlink(missing_ok=True)`.
pub(super) fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(()),
    }
}

/// `path.read_text(encoding="utf-8-sig")`.
pub(super) fn read_text(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path).map_err(|error| HermesError::os(&error))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// `json.loads(text)`.
pub(super) fn read_json(text: &str) -> Result<Value> {
    parse(text).map_err(|_| HermesError::new("json.decoder:JSONDecodeError", "it is no JSON"))
}

async fn answer_note(
    this: &Live<'_>,
    path: &Path,
    is_again: bool,
) -> Result<(Option<Value>, bool)> {
    let text = read_text(path)?;
    if !is_again {
        this.set("_restart_notice_claimed", &text).await?;
    } else if this
        .field::<Option<String>>("_restart_notice_claimed")
        .await?
        != Some(text.clone())
    {
        return Ok((None, true));
    }
    let now = this.other("gateway.run_notifications_restart:time");
    if is_too_old(path, now.call("time", ()).await?) {
        let minutes = OLDEST_NOTICE / 60;
        tracing::warn!("Restart notification dropped: still undelivered after {minutes} minutes");
        return Ok((None, false));
    }
    let note: Dict = serde_json::from_value(read_json(&text)?)
        .map_err(|error| HermesError::new("builtins:AttributeError", error.to_string()))?;
    let (target, is_kept) = send_restarted(this, &note).await?;
    Ok((target.map(|target| json!(target)), is_kept))
}

type Target = Tuple<(String, String, Option<String>)>;

/// Sends the message once. The second value says whether the note stays for a later try.
async fn send_restarted(this: &Live<'_>, note: &Dict) -> Result<(Option<Target>, bool)> {
    let known = |name: &str| note.0.get(name).filter(|value| is_true(value));
    let (Some(app), Some(chat)) = (known("platform"), known("chat_id")) else {
        return Ok((None, false));
    };
    let platform = this.other("gateway.config:Platform");
    let platform = platform.part_of("", [app]).await?;
    let (app, chat) = (shown(app), shown(chat));
    let config = this.part("config").await?;
    let settings = config.make("platforms.get", [&platform]).await?;
    if let Some(settings) = settings
        && !settings.is_on("gateway_restart_notification").await?
    {
        tracing::info!(
            "Restart notification suppressed: {app} has gateway_restart_notification=false"
        );
        return Ok((None, false));
    }
    // The bot of the profile that asked, and not the one of the main profile.
    let profile: Value = this.call("_marker_profile", [&note.0]).await?;
    let adapters = this.make("_adapters_for_profile", [profile]).await?;
    let transport = "gateway.delivery:resolve_delivery_transport";
    let transport = this.made_by(transport, (&platform, config, adapters));
    let Some(transport) = transport.await? else {
        tracing::info!("Restart notification pending: no live transport for {app} yet");
        return Ok((None, true));
    };
    let adapter = transport.child("adapter").await?;
    let to = (&platform, &note.0["chat_id"], &note.0, adapter);
    let mut metadata: Value = this.call("_pending_marker_metadata", to).await?;
    if note.0.get("delivered_via_upstream_relay") == Some(&true.into()) {
        let mut more = metadata.as_object().cloned().unwrap_or_default();
        for name in ["user_id", "scope_id"] {
            if let Some(value) = known(name) {
                more.insert(name.to_owned(), shown(value).into());
            }
        }
        metadata = more.into();
    }
    let mark = this.other("gateway.run:_non_conversational_metadata");
    let metadata: Value = mark
        .call_named("", [metadata], json!({"platform": platform}))
        .await?;
    let text = translated(this, "gateway.startup.restarted", json!({})).await?;
    let result = transport
        .make_named(
            "send",
            (&platform, &chat, text),
            json!({"metadata": metadata}),
        )
        .await?;
    if let Some(result) = &result
        && is_refused(Some(result)).await?
    {
        let error = error_of(result).await?;
        // Only a new connection helps for this error. The other ones stay, such as "chat not found".
        let is_kept = waits_for_connection(&error);
        let later = if is_kept {
            " (kept; retried when the platform's send path is ready)"
        } else {
            ""
        };
        tracing::warn!("Restart notification to {app}:{chat} was not delivered: {error}{later}");
        return Ok((None, is_kept));
    }
    tracing::info!("Sent restart notification to {app}:{chat}");
    let topic = known("thread_id").map(shown);
    Ok((
        Some(Tuple {
            items: (app, chat, topic),
        }),
        false,
    ))
}
