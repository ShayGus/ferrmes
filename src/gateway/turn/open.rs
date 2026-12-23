//! The steps from the message of a person to the start of the agent. It is the second part of
//! `gateway/run_turn_prepare.py` of Hermes.

use serde_json::{Value, json};
use uuid::Uuid;

use super::tools::{attributes, in_worker, in_worker_named, or_log, or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::{Dictionary, field},
        prompt::title,
        steps::member,
    },
    delivery::objects::{quoted, translated},
    python::{json_dumps, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, members},
    },
};

const NOTE_BY_CLAIM: &str = "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_first_contact_notes.<locals>.\
    first_contact_note";
const SETTINGS: &str = "gateway.run:_load_gateway_config";
const LOCAL: &str = "local";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_resolve_session",
        |call| async {
            let find = Find {
                run: Live::argument(call, "self"),
                event: Live::argument(call, "event"),
            };
            Box::pin(find.session(Live::argument(call, "source"))).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_heal_telegram_topic_binding",
        |call, session_key: Value| async {
            let topic = Topic {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                key: session_key,
            };
            topic.follow(Live::argument(call, "session_entry")).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_open_session",
        |call, session_key: Value| async {
            let [run, entry, source] =
                ["self", "session_entry", "source"].map(|name| Live::argument(call, name));
            open(&run, &entry, &source, &session_key).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_deliver_auto_reset_notice",
        |call| async {
            let [run, entry, source, notes] =
                ["self", "session_entry", "source", "turn_sidecar_notes"]
                    .map(|name| Live::argument(call, name));
            tell_reset(&run, &entry, &source, &notes).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_auto_load_skills",
        |call, _auto: Value, _quick_key: Value, session_key: Value| async {
            let event = Live::argument(call, "event");
            load_skills(&event, &_auto, &_quick_key, &session_key).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_acquire_turn_lease",
        |call, _quick_key: Value, run_generation: Value| async {
            let [run, entry] = ["self", "session_entry"].map(|name| Live::argument(call, name));
            let tokens = Object::argument("_session_env_tokens");
            take_lease(&run, &entry, &_quick_key, &run_generation, tokens).await
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_first_contact_notes",
        |call, internal: Truth| async {
            let history = Live::optional(call, "history");
            let is_old = match &history {
                Some(history) => history.is_true().await?,
                None => false,
            };
            if is_old || internal.0 {
                return Ok(());
            }
            let first = First {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
            };
            first
                .greet(&Live::argument(call, "turn_sidecar_notes"))
                .await
        }
    ),
    inner!(NOTE_BY_CLAIM, |call| async {
        let note = Live::name(call, "agent.onboarding:first_contact_turn_note");
        let work = async {
            let settings: Value = note.function(SETTINGS, ()).await?;
            let home = note.other("gateway.run:_gateway_config_home");
            let file = home.part_of("", ()).await?;
            let file = file.part_of("__truediv__", ["config.yaml"]).await?;
            let named = json!({"session_history_empty": true, "install_has_prior_sessions": false});
            note.call_named::<Value>("", (settings, file), named).await
        };
        let lock = note.other("gateway.run_turn_prepare:_FIRST_CONTACT_CLAIM");
        lock.hold("", work).await
    }),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_apply_message_timestamp",
        |call, message_text: Value| async {
            let event = Live::argument(call, "event");
            let mut times = Times {
                text: message_text,
                saved: Value::Null,
                time: Value::Null,
            };
            if let Err(error) = except(times.apply(&event).await)? {
                let error = error.text();
                tracing::debug!("Message timestamp injection failed (non-fatal): {error}");
            }
            Ok(Tuple {
                items: (times.text, times.saved, times.time),
            })
        }
    ),
    turn!(
        "gateway.run_turn_prepare:GatewayTurnPrepareMixin._hmwa_prepare_turn",
        |call, session_key: Value, _quick_key: Value, run_generation: Value| async {
            let [run, event, source, entry] =
                ["self", "event", "source", "session_entry"].map(|name| Live::argument(call, name));
            let prepare = Prepare {
                run,
                event,
                source,
                entry,
                key: session_key,
                quick_key: _quick_key,
                generation: run_generation,
            };
            let items = Box::pin(prepare.turn()).await?;
            Ok(Tuple { items })
        }
    ),
];

/// `str(value or "").strip()`.
fn trimmed(value: &Value) -> String {
    strip(&or_nothing(value)).to_owned()
}

/// A text as Hermes writes it in the log, where an empty one is `missing`.
fn or_missing(text: &str) -> &str {
    if text.is_empty() { "missing" } else { text }
}

/// The search for the conversation of a message.
struct Find<'a> {
    run: Live<'a>,
    event: Live<'a>,
}

type Session<'a> = Tuple<(Live<'a>, Live<'a>, Value)>;

impl<'a> Find<'a> {
    /// The person, the conversation and its key. `None` means that nobody answers this message.
    async fn session(&self, source: Live<'a>) -> Done<Option<Session<'a>>> {
        let (run, event) = (&self.run, &self.event);
        let [about, is_internal, claim] =
            attributes(event, ["metadata", "internal", "_claimed_owner"]).await?;
        let about = Dictionary::or_empty(Some(&about));
        let wanted = trimmed(&about.value("gateway_session_key"));
        let mut source = source;
        if wanted.is_empty() {
            source = self.recover(source).await?;
        } else {
            let own: Value = run.call("_session_key_for_source", [&source]).await?;
            if own != wanted.as_str() {
                let own = str_of(&own);
                tracing::warn!(
                    "Dropping internally routed event after route recovery: expected session={wanted} derived={own}"
                );
                return Ok(None);
            }
        }
        let is_strict = about.some("gateway_session_strict").is_some();
        let pinned = trimmed(&about.value("gateway_session_id"));
        let entry = if is_strict {
            let find = "async_session_store.lookup_by_session_key";
            let entry = run.make(find, [&wanted]).await?;
            let is_same = match &entry {
                Some(entry) if !pinned.is_empty() => {
                    entry.field::<Value>("session_id").await? == pinned.as_str()
                }
                _ => false,
            };
            let Some(entry) = entry.filter(|_| is_same) else {
                let (id, key) = (or_missing(&pinned), or_missing(&wanted));
                tracing::warn!(
                    "Dropping internally routed event: expected session id={id} is no longer current for key={key}"
                );
                return Ok(None);
            };
            entry
        } else {
            // A message of Hermes itself is no sign that a person is there.
            let named = json!({"touch_activity": !is_true(&is_internal)});
            let find = "async_session_store.get_or_create_session";
            run.part_of_named(find, [&source], named).await?
        };
        let key: Value = entry.field("session_key").await?;
        if !claim.is_null() && self.is_stopped(&entry).await? {
            return Ok(None);
        }
        let entry = if is_strict || pinned.is_empty() {
            entry
        } else {
            let proven = about.some("gateway_proven_session_id").cloned();
            let ids = about.some("gateway_completion_ids").cloned();
            let args = (
                &entry,
                &pinned,
                proven.unwrap_or_else(|| "".into()),
                ids.unwrap_or_else(|| json!({"$tuple": []})),
            );
            match run.make("_resolve_async_delegation_session", args).await? {
                Some(entry) => entry,
                None => return Ok(None),
            }
        };
        tell(run, "_cache_session_source", (&key, &source)).await?;
        let is_topic: Value = in_worker(run, "_is_telegram_topic_lane", [&source]).await?;
        let entry = if is_true(&is_topic) {
            let heal = "_hmwa_heal_telegram_topic_binding";
            run.part_of(heal, (&source, &entry, &key)).await?
        } else {
            entry
        };
        if !self.is_current(&entry).await? {
            return Ok(None);
        }
        let items = (source, entry, key);
        Ok(Some(Tuple { items }))
    }

    /// A message in a chat with topics can come without its topic. Then it belongs to the last topic of the person.
    async fn recover(&self, source: Live<'a>) -> Done<Live<'a>> {
        let find = "_recover_telegram_lobby_thread_id";
        let topic: Value = in_worker(&self.run, find, [&source]).await?;
        if topic.is_null() {
            return Ok(source);
        }
        let fields = ["chat_id", "user_id", "thread_id"];
        let [chat, person, old] = attributes(&source, fields).await?;
        let old = quoted(&source, old).await?;
        let [chat, person, new] = [&chat, &person, &topic].map(str_of);
        tracing::info!("telegram topic recovery: chat={chat} user={person} {old} -> {new}");
        let replace = source.other("dataclasses:replace");
        let named = json!({"thread_id": topic});
        let source = replace.part_of_named("", [&source], named).await?;
        quiet(self.event.set("source", &source).await)?;
        Ok(source)
    }

    /// Whether the person stopped this turn, and the chat then went to another conversation. The turn ends as a
    /// stopped one, and does not run in the new conversation.
    async fn is_stopped(&self, entry: &Live<'_>) -> Done<bool> {
        let run = &self.run;
        let active = "gateway.session_authorities:active_authority";
        let authority = must(run.made_by(active, [run]).await?)?;
        let claim: Tuple<(Value, Value)> = self.event.field("_claimed_owner").await?;
        let (owner, generation) = claim.items;
        let mut is_stopped = false;
        for stops in ["pending_stops.get", "delivered_stops.get"] {
            is_stopped |= authority.call::<Value>(stops, [&owner]).await? == generation;
        }
        if !is_stopped {
            return Ok(false);
        }
        let find = "gateway.session_persistence:authority_persistence";
        let Some(store) = run.made_by(find, [&authority]).await? else {
            let profile = str_of(&authority.field("profile_id").await?);
            return Err(HermesError::new(
                "persistence.core.errors:StoreUnavailable",
                format!("no storage handle for {profile}"),
            ));
        };
        let id: Value = entry.field("session_id").await?;
        let chain: Value = in_worker(&store, "lineage.chain", [&owner]).await?;
        if members(&chain).is_some_and(|chain| chain.contains(&id)) {
            return Ok(false);
        }
        let [owner, id] = [&owner, &id].map(str_of);
        tracing::warn!(
            "Dropping a stopped claimed turn: its route moved from {owner} to {id} before it ran"
        );
        let result = run.other("gateway.session_results:execution_result");
        if let Some(result) = result.make("get", ()).await? {
            let end = json!({"final_response": "", "messages": [], "interrupted": true});
            tell(&result, "__setitem__", ("result", end)).await?;
        }
        Ok(true)
    }

    /// Whether a message that Hermes made itself still belongs to a job that runs.
    async fn is_current(&self, entry: &Live<'_>) -> Done<bool> {
        let (run, event) = (&self.run, &self.event);
        let find = run.other("gateway.run_heartbeat_acceptance:resolve_heartbeat_owner");
        if !find.call::<Truth>("", (run, event, entry)).await?.0 {
            return Ok(false);
        }
        let id: Value = entry.field("session_id").await?;
        let find = run.other("gateway.run_loop_acceptance:loop_tick_is_current");
        if !find.call::<Truth>("", (run, event, id)).await?.0 {
            return Ok(false);
        }
        let find = "_goal_continuation_is_current";
        run.call::<Truth>(find, (event, entry)).await.map(|is| is.0)
    }
}

/// A topic of Telegram that has its own conversation.
struct Topic<'a> {
    run: Live<'a>,
    source: Live<'a>,
    key: Value,
}

impl<'a> Topic<'a> {
    /// The conversation of the topic, as the database knows it. A short copy of a long conversation takes its place.
    async fn follow(&self, entry: Live<'a>) -> Done<Live<'a>> {
        let (run, source) = (&self.run, &self.source);
        let token = "_telegram_topic_publication_token";
        let token = run.make(token, [source]).await?;
        let known = or_log(self.known().await, "Failed to read Telegram topic binding")?;
        let Some(known) = known.flatten() else {
            if !self.is_moved(token.as_ref()).await? {
                self.record(&entry, json!({})).await?;
            }
            return Ok(entry);
        };
        let saved = or_nothing(&known.field("session_id").await?);
        let mut bound = saved.clone();
        if !bound.is_empty()
            && let Some(store) = run.child("persistence").await?
        {
            let line = format!("compression-tip lookup failed for {bound}");
            let last = store.call::<Value>("aio.lineage.tip", [&bound]).await;
            if let Some(last) = or_log(last, &line)?.filter(is_true) {
                bound = str_of(&last);
            }
        }
        let mut entry = entry;
        let id: Value = entry.field("session_id").await?;
        if !bound.is_empty() && id != bound.as_str() {
            if let Some(store) = run.child("persistence").await?
                && let Some(problem) = self.problem(&store, &bound).await?
            {
                let key = str_of(&self.key);
                tracing::warn!(
                    "Telegram topic binding for {key} points at session {bound} with {problem}; keeping the current \
                     session and rebinding"
                );
                // A new binding from another task in this moment wins.
                let named = json!({"expected_session_id": saved});
                self.record(&entry, named).await?;
                return Ok(entry);
            }
            if self.is_moved(token.as_ref()).await? {
                return Ok(entry);
            }
            let named = json!({"expected_session_id": id});
            let switch = "async_session_store.switch_session";
            let args = (&self.key, &bound);
            if let Some(switched) = run.make_named(switch, args, named).await? {
                entry = switched;
            }
        }
        if !bound.is_empty() && bound != saved && !self.is_moved(token.as_ref()).await? {
            let named = json!({"reason": "compression-tip-walk"});
            let sync = "_sync_telegram_topic_binding";
            in_worker_named::<()>(run, sync, (source, &entry), named).await?;
        }
        Ok(entry)
    }

    async fn known(&self) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let Some(store) = run.child("persistence").await? else {
            return Ok(None);
        };
        let [chat, topic] = attributes(&self.source, ["chat_id", "thread_id"]).await?;
        let profile = "_telegram_topic_profile_name";
        let profile: Value = run.call(profile, [&self.source]).await?;
        let named = json!({
            "chat_id": str_of(&chat), "thread_id": str_of(&topic), "profile_name": profile,
        });
        let find = "aio.routing.get_topic_binding";
        store.make_named(find, (), named).await
    }

    /// Whether another task gives the topic a conversation now. That task also writes the binding.
    async fn is_moved(&self, token: Option<&Live<'_>>) -> Done<bool> {
        let moved = "_telegram_topic_publication_moved";
        self.run.says(moved, (&self.source, token)).await
    }

    async fn record(&self, entry: &Live<'_>, named: Value) -> Done<()> {
        let record = "_record_telegram_topic_binding";
        let args = (&self.source, entry);
        let done = in_worker_named::<()>(&self.run, record, args, named).await;
        or_log(done, "Failed to record Telegram topic binding").map(drop)
    }

    /// Why nobody can go on with the conversation of the binding: it is gone, or it belongs to a helper of the agent.
    async fn problem(&self, store: &Live<'_>, id: &str) -> Done<Option<&'static str>> {
        let Some(row) = store.make("aio.sessions.get", [id]).await? else {
            return Ok(Some("no sessions row"));
        };
        let content = row.make("as_session_row", ()).await?;
        let is_helper = row.other("gateway.session_lifecycle:is_delegate_child_row");
        let is_helper = is_helper.says("", [content]).await?;
        Ok(is_helper.then_some("a delegate subagent's row"))
    }
}

/// Starts a new conversation, if this message is its first one. The result says whether Hermes ended the old one by
/// itself, and whether this one is new.
async fn open(
    run: &Live<'_>,
    entry: &Live<'_>,
    source: &Live<'_>,
    key: &Value,
) -> Done<Tuple<(Value, bool)>> {
    let fields = [
        "was_auto_reset",
        "is_fresh_reset",
        "created_at",
        "updated_at",
    ];
    let [was_reset, is_fresh, made, used] = attributes(entry, fields).await?;
    if is_true(&was_reset) {
        // Nothing of the old conversation may go into the new one.
        let named = json!({"reason": "auto_reset"});
        run.call_named::<()>("_clear_conversation_scope", [key], named)
            .await?;
        tell(run, "_evict_cached_agent", [key]).await?;
        entry.set("was_auto_reset", false).await?;
    }
    let is_new = made == used || is_true(&was_reset) || is_true(&is_fresh);
    if is_true(&is_fresh) {
        entry.set("is_fresh_reset", false).await?;
    }
    if is_new {
        let [person, id] = [
            source.field::<Value>("user_id").await?,
            entry.field("session_id").await?,
        ];
        let about = json!({
            "platform": member(source, "platform").await?, "user_id": person, "session_id": id, "session_key": key,
        });
        tell(run, "hooks.emit", ("session:start", about)).await?;
    }
    Ok(Tuple {
        items: (was_reset, is_new),
    })
}

/// Tells the agent and the person that Hermes began a new conversation.
async fn tell_reset(
    run: &Live<'_>,
    entry: &Live<'_>,
    source: &Live<'_>,
    notes: &Live<'_>,
) -> Done<()> {
    const STOPPED: &str = "suspended";
    let reason = entry.known_field("auto_reset_reason").await?;
    let reason = reason.filter(is_true).unwrap_or_else(|| STOPPED.into());
    let texts: Value = run
        .function(
            "builtins:dict",
            [Object::name("gateway.run:_AUTO_RESET_CONTEXT_NOTES")],
        )
        .await?;
    let note = field(&texts, reason.as_str().unwrap_or_default());
    let note = note.or_else(|| field(&texts, STOPPED));
    let mut note = note.map_or_default(str_of);
    let before = "gateway.run_turn_prepare:build_channel_continuity_note";
    let before = quiet(run.function::<Value>(before, (entry, source)).await)?;
    if let Some(before) = before.filter(is_true) {
        note = format!("{note}\n\n{}", str_of(&before));
    }
    tell(notes, "append", [note]).await?;
    if reason == STOPPED
        && let Err(error) = except(send_reset(run, source).await)?
    {
        let error = error.text();
        tracing::debug!("Auto-reset notification failed (non-fatal): {error}");
    }
    entry.set("auto_reset_reason", Value::Null).await
}

async fn send_reset(run: &Live<'_>, source: &Live<'_>) -> Done<()> {
    let may = run.other("gateway.bot_peer_notices:automatic_notices_allowed");
    if !may.says("", [source]).await? {
        return Ok(());
    }
    let Some(adapter) = run.make("_delivery_adapter_for", [source]).await? else {
        return Ok(());
    };
    let mut notice = translated(run, "gateway.session.auto_reset_notice", json!({})).await?;
    let about = in_worker::<Value>(run, "_reset_notice_session_info", [source]).await;
    if let Some(about) = quiet(about)?.filter(is_true) {
        notice = format!("{notice}\n\n{}", str_of(&about));
    }
    let chat: Value = source.field("chat_id").await?;
    let about = "_thread_metadata_for_source";
    let named = json!({"metadata": run.make(about, [source]).await?});
    adapter
        .call_named::<()>("send", (chat, notice), named)
        .await
}

/// Puts the skills of a chat before the first message of a conversation.
async fn load_skills(event: &Live<'_>, skills: &Value, task: &Value, key: &Value) -> Done<()> {
    let names: Vec<Value> = if skills.is_string() {
        vec![skills.clone()]
    } else {
        event.function("builtins:list", [skills]).await?
    };
    if let Err(error) = except(add_skills(event, &names, task, key).await)? {
        let (names, error) = (str_of(&names.into()), error.text());
        tracing::warn!("[Gateway] Failed to auto-load skill(s) {names}: {error}");
    }
    Ok(())
}

async fn add_skills(event: &Live<'_>, skills: &[Value], task: &Value, key: &Value) -> Done<()> {
    let [load, write] = ["_load_skill_payload", "_build_skill_message"]
        .map(|name| event.other(&format!("agent.skill_commands:{name}")));
    let (mut texts, mut loaded) = (Vec::new(), Vec::new());
    for name in skills {
        let named = json!({"task_id": task});
        let skill = load.make_named("", [name], named).await?;
        let Some(skill) = skill else {
            let name = str_of(name);
            tracing::warn!("[Gateway] Auto-skill '{name}' not found");
            continue;
        };
        let shown = str_of(&skill.value(2).await?);
        let note = format!(
            "[IMPORTANT: The \"{shown}\" skill is auto-loaded. Follow its instructions for this session.]"
        );
        let args = (skill.item(0).await?, skill.item(1).await?, note);
        let text: Value = write.call("", args).await?;
        if is_true(&text) {
            texts.push(str_of(&text));
            loaded.push(name.clone());
        }
    }
    if texts.is_empty() {
        return Ok(());
    }
    let text = format!("{}\n\n", texts.join("\n\n"));
    // The memory of the agent must know which part of the message the person wrote.
    let register = "session_rules.turns:register_auto_load_scaffold";
    event.function::<()>(register, [&text]).await?;
    let own = or_nothing(&event.field("text").await?);
    event.set("text", format!("{text}{own}")).await?;
    let (loaded, key) = (str_of(&loaded.into()), str_of(key));
    tracing::info!("[Gateway] Auto-loaded skill(s) {loaded} for session {key}");
    Ok(())
}

/// Only one turn may read and write a conversation at a time. Another chat that uses the same conversation waits.
async fn take_lease(
    run: &Live<'_>,
    entry: &Live<'_>,
    key: &Value,
    generation: &Value,
    tokens: Object,
) -> Done<()> {
    let Some(leases) = run.child("_turn_leases").await? else {
        return Ok(());
    };
    let id: Value = entry.field("session_id").await?;
    let limit = (
        "HERMES_TURN_LEASE_TIMEOUT",
        Object::name("gateway.run_turn_prepare:DEFAULT_LEASE_WAIT"),
    );
    let limit: Value = run.function("gateway.run:_float_env", limit).await?;
    let named = json!({"owner_key": key, "generation": generation, "timeout": limit});
    let lease = match leases.make_named("acquire", [id], named).await {
        Err(error) if is_a(run, &error, &["gateway.turn_lease:TurnLeaseTimeoutError"]).await? => {
            // The normal end of a turn comes too late here for the name of the person in the variables.
            tell(run, "_clear_session_env", [tokens]).await?;
            return Err(error);
        }
        lease => lease?,
    };
    if let Some(lease) = lease {
        let state = run.part_of("_session_state", [key]).await?;
        tell(&state, "turn.lease_tokens.__setitem__", (generation, lease)).await?;
    }
    Ok(())
}

/// The first message of a conversation.
struct First<'a> {
    run: Live<'a>,
    source: Live<'a>,
}

impl First<'_> {
    /// Welcomes a new person, and tells the owner once how to choose the main chat of the app.
    async fn greet(&self, notes: &Live<'_>) -> Done<()> {
        let (run, source) = (&self.run, &self.source);
        let app = member(source, "platform").await?;
        if ["", LOCAL, "webhook"].contains(&app.as_str()) {
            return Ok(());
        }
        if source.field::<Value>("chat_type").await? == "dm"
            && !run.says("async_session_store.has_any_sessions", ()).await?
        {
            let note = run.callback(NOTE_BY_CLAIM, json!({}), &[]).await?;
            let note: Value = run.function("asyncio:to_thread", [note]).await?;
            if is_true(&note) {
                tell(notes, "append", [note]).await?;
            }
        }
        let rights = "gateway.slash_access:policy_for_runner_source";
        let rights = must(run.made_by(rights, (run, source)).await?)?;
        let person: Value = source.field("user_id").await?;
        if !rights.says("can_run", (person, "sethome")).await? || self.has_home(&app).await? {
            return Ok(());
        }
        // Slack knows only one command of Hermes, and all others are words after it.
        let command = if app == "slack" {
            "/hermes sethome"
        } else {
            "/sethome"
        };
        let named = json!({"platform": title(&app), "sethome_cmd": command});
        let notice = translated(run, "gateway.notify.no_home_channel", named).await?;
        tell(run, "_deliver_platform_notice", (source, notice)).await
    }

    /// Whether the app has a main chat, in the variables or in the settings.
    async fn has_home(&self, app: &str) -> Done<bool> {
        let (run, source) = (&self.run, &self.source);
        let variable: Value = run
            .function("gateway.run:_home_target_env_var", [app])
            .await?;
        if is_true(&variable) && !self.secret(&variable).await?.is_empty() {
            return Ok(true);
        }
        let app = source.part("platform").await?;
        if quiet(run.says("config.get_home_channel", [&app]).await)? == Some(true) {
            return Ok(true);
        }
        let profile = source.known_field("profile").await?.unwrap_or_default();
        if matches!(trimmed(&profile).as_str(), "" | "default") {
            return Ok(false);
        }
        let of_profile = async {
            let load = Object::name("gateway.config:load_gateway_config");
            let settings = must(run.made_by("asyncio:to_thread", [load]).await?)?;
            settings.says("get_home_channel", [&app]).await
        };
        Ok(quiet(of_profile.await)? == Some(true))
    }

    /// The variable of the profile. Without profiles it can come from the program.
    async fn secret(&self, name: &Value) -> Done<String> {
        let run = &self.run;
        let read = run.function::<Value>("agent.secret_scope:get_secret", [name]);
        let error = match except(read.await)? {
            Ok(value) => return Ok(trimmed(&value)),
            Err(error) => error,
        };
        if is_a(run, &error, &["agent.secret_scope:UnscopedSecretError"]).await? {
            let value: Value = run.function("os:getenv", [name]).await?;
            return Ok(trimmed(&value));
        }
        let name = str_of(name);
        tracing::debug!("Home-channel secret {name} unreadable; treating it as unset");
        Ok(String::new())
    }
}

/// The text of a message for the agent and for the database, and the time of the message.
struct Times {
    text: Value,
    saved: Value,
    time: Value,
}

impl Times {
    async fn apply(&mut self, event: &Live<'_>) -> Done<()> {
        let zone = event.made_by("hermes_time:get_timezone", ()).await?;
        if !self.text.is_string() || !is_true(&self.text) {
            return Ok(());
        }
        let named = json!({"tz": zone});
        let [read, strip, show] = [
            "coerce_message_timestamp",
            "strip_leading_message_timestamps",
            "render_user_content_with_timestamp",
        ]
        .map(|name| event.other(&format!("gateway.message_timestamps:{name}")));
        let plain: Tuple<(Value, Value)> =
            strip.call_named("", [&self.text], named.clone()).await?;
        let (plain, written) = plain.items;
        let save = "gateway.run_inbound_media:durable_user_text";
        self.saved = event.function(save, (event, &plain)).await?;
        let sent = event.child("timestamp").await?;
        let sent: Value = read.call_named("", [sent], named.clone()).await?;
        self.time = if sent.is_null() { written } else { sent };
        let settings = event.made_by(SETTINGS, ()).await?;
        let shows = event.other("gateway.run:_message_timestamps_enabled");
        self.text = if shows.says("", [settings]).await? {
            show.call_named("", (plain, &self.time), named).await?
        } else {
            plain
        };
        Ok(())
    }
}

/// All steps between the search for the conversation and the start of the agent.
struct Prepare<'a> {
    run: Live<'a>,
    event: Live<'a>,
    source: Live<'a>,
    entry: Live<'a>,
    key: Value,
    quick_key: Value,
    generation: Value,
}

/// The turn, or a text that the person gets in its place, and the variables to restore.
type Prepared<'a> = (Value, Option<Live<'a>>);

impl<'a> Prepare<'a> {
    async fn turn(&self) -> Done<Prepared<'a>> {
        let (run, event, source, entry) = (&self.run, &self.event, &self.source, &self.entry);
        let key = &self.key;
        let opened = run.part_of("_hmwa_open_session", (entry, key, source));
        let opened = opened.await?;
        let [was_reset, is_new] = [opened.value::<Truth>(0).await?, opened.value(1).await?];
        let may_all: Value = entry.field("yolo").await?;
        let restore = "approval.yolo:restore_gateway_yolo";
        run.function::<()>(restore, (key, may_all)).await?;
        let make = run.other("gateway.run_turn_prepare:build_session_context");
        let settings = run.part("config").await?;
        let context = make.make("", (source, settings, entry, event)).await?;
        let tokens = run.make("_set_session_env", [&context]).await?;
        let kind = "gateway.response_filters:display_kind_for_event";
        let kind: Value = run.function(kind, [event]).await?;
        let prompt = self.prompt(context.as_ref()).await?;

        let notes = must(run.made_by("builtins:list", ()).await?)?;
        if was_reset.0 {
            let args = (entry, source, &notes);
            tell(run, "_hmwa_deliver_auto_reset_notice", args).await?;
        }
        let fields = ["text", "auto_skill", "internal"];
        let [title, skills, is_internal] = attributes(event, fields).await?;
        if is_new.0 && is_true(&skills) {
            let args = (event, skills, &self.quick_key, key);
            tell(run, "_hmwa_auto_load_skills", args).await?;
        }
        let lease = (&self.quick_key, &self.generation, entry, &tokens);
        tell(run, "_hmwa_acquire_turn_lease", lease).await?;
        if !self.may_start().await? {
            return self.refuse(tokens).await;
        }
        let history = match self.history().await {
            Err(error) => {
                let class = "gateway.session_transcript:TranscriptReadError";
                if is_a(run, &error, &[class]).await? {
                    return self.refuse(tokens).await;
                }
                return Err(error);
            }
            history => history?,
        };
        let named = json!({"internal": is_internal});
        let args = (source, &history, &notes);
        run.call_named::<()>("_hmwa_first_contact_notes", args, named)
            .await?;
        let voice = "_voice_channel_sidecar_note";
        let voice: Value = run.call(voice, (event, source, key)).await?;
        if is_true(&voice) {
            tell(&notes, "append", [voice]).await?;
        }
        let named =
            json!({"event": event, "source": source, "history": history, "session_key": key});
        let read = "_prepare_profile_scoped_inbound_message_text";
        let text: Value = run.call_named(read, (), named).await?;
        if text.is_null() {
            let refusal = event.known_field("_gateway_turn_refusal").await?;
            return Ok((refusal.unwrap_or_default(), tokens));
        }
        let times = "_hmwa_apply_message_timestamp";
        let times: Tuple<(Value, Value, Value)> = run.call(times, (event, text)).await?;
        let (text, saved, time) = times.items;
        if is_true(key) && notes.is_true().await? {
            tell(run, "_set_pending_turn_sidecar_notes", (key, &notes)).await?;
        }
        event
            .set("_hermes_run_generation", &self.generation)
            .await?;
        let adapter = run.make("_delivery_adapter_for", [source]).await?;
        let args = (adapter, key, &self.generation);
        tell(run, "_bind_adapter_run_generation", args).await?;
        let owner = self.owner().await?;
        let id: Value = entry.field("session_id").await?;
        let args = (history, prompt, text, saved, time, kind, id, owner);
        let named = json!({"title_user_message": some(&title)});
        let turn = run.part_of_named("_PreparedTurn", args, named).await?;
        Ok((json!(turn), tokens))
    }

    /// The part of the prompt that describes the chat. It stays the same for the whole conversation, because each
    /// change makes the next answer slower and more expensive.
    async fn prompt(&self, context: Option<&Live<'_>>) -> Done<Value> {
        let (run, key) = (&self.run, &self.key);
        let hides = async {
            let settings: Option<Value> = run.function(SETTINGS, ()).await?;
            let private = Dictionary::or_empty(settings.as_ref()).part("privacy");
            Ok(private.some("redact_pii").is_some())
        };
        let hides = quiet(hides.await)?.unwrap_or_default();
        let fields = ["internal", "inherit_channel_pin"];
        let [is_internal, inherits] = attributes(&self.event, fields).await?;
        let reuses = if is_true(&is_internal) {
            is_internal
        } else if inherits.is_null() {
            false.into()
        } else {
            inherits
        };
        // The person in front of this computer needs no text about a chat app.
        if member(&self.source, "platform").await? == LOCAL {
            return Ok("".into());
        }
        if is_true(&reuses) && is_true(key) {
            let id: Value = self.entry.field("session_id").await?;
            tell(run, "_rehydrate_prompt_pins", (key, id)).await?;
        }
        let named = json!({"internal": reuses});
        let prompt = "_pinned_session_context_prompt";
        run.call_named(prompt, (context, hides, key), named).await
    }

    /// Marks the turn, so that Hermes goes on with it after a restart. A private answer must never go to the channel
    /// after a restart, so its turn does not start while an old mark stands.
    async fn may_start(&self) -> Done<bool> {
        let (run, event) = (&self.run, &self.event);
        let key: Value = self.entry.field("session_key").await?;
        if run.says("_mark_durable_active_turn", (event, key)).await?
            || !run.says("_reply_is_private", [event]).await?
        {
            return Ok(true);
        }
        let key: Value = self.entry.field("session_key").await?;
        if run.says("_private_turn_may_start", [key]).await? {
            return Ok(true);
        }
        let key = str_of(&self.key);
        tracing::warn!(
            "Not starting a private-reply turn for {key}: its session's restart marker stands"
        );
        Ok(false)
    }

    async fn refuse(&self, tokens: Option<Live<'a>>) -> Done<Prepared<'a>> {
        let run = &self.run;
        tell(run, "_clear_session_env", [&tokens]).await?;
        let text = translated(run, "gateway.errors.history_unavailable", json!({})).await?;
        let record = "gateway.session_results:record_unexecuted_failure";
        Ok((run.function(record, [text]).await?, tokens))
    }

    /// The messages of the conversation. A database that does not answer is an error, and not an empty conversation.
    async fn history(&self) -> Done<Option<Live<'a>>> {
        let (run, entry) = (&self.run, &self.entry);
        let id: Value = entry.field("session_id").await?;
        let load = "async_session_store.load_transcript";
        let load = run.later(load, [id]).await?;
        let args = ("session_load", "session_loaded", load);
        let wait = "gateway.run_turn_prepare:turn_trace_await";
        let history = run.made_by(wait, args).await?;
        let args = (
            &self.event,
            &self.source,
            entry,
            &self.key,
            history,
            &self.quick_key,
            &self.generation,
        );
        run.make("_hmwa_run_session_hygiene", args).await
    }

    /// A name for the message of the person, so that the database saves it only once.
    async fn owner(&self) -> Done<String> {
        let message: Value = self.event.field("message_id").await?;
        if !is_true(&message) {
            return Ok(Uuid::new_v4().to_string());
        }
        let fields = ["profile", "scope_id", "chat_id", "thread_id"];
        let [profile, scope, chat, thread] = attributes(&self.source, fields).await?;
        let app = member(&self.source, "platform").await?;
        let place = json!([app, profile, scope, chat, thread, str_of(&message)]);
        let place = json_dumps(&place)
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
        Ok(Uuid::new_v5(&Uuid::NAMESPACE_URL, place.as_bytes()).to_string())
    }
}
