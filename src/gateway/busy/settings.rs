//! What a client changes for one chat while it runs: what happens to a new message, which tools it shows, the speed,
//! commands without a question. It also sends corrections to the running turn. Nothing here changes the settings file.

use serde_json::{Map, Value, json};

use super::{Step, live_chat, made, partial, session_of};
use crate::gateway::{
    commands::step::{is_a, reason, refusal},
    delivery::objects::in_thread,
    python::{str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_busy_controls:accept_person_input",
        |call, stops: Value, kept: Value| async { accept(call, &stops, is_true(&kept)).await }
    ),
    flow!("gateway.session_busy_controls:handlers", |call| async {
        let door = Live::argument(call, "connection");
        let (config, correct) = (
            door.other("gateway.session_busy_controls:busy_config"),
            door.other("gateway.session_busy_controls:correct"),
        );
        Ok(json!({
            "config.get": partial(&door, (&config, &door), json!({})).await?,
            "config.set": partial(&door, (&config, &door), json!({"write": true})).await?,
            "session.steer": partial(&door, (&correct, &door), json!({"verb": "steer"})).await?,
            "session.redirect": partial(&door, (&correct, &door), json!({"verb": "redirect"})).await?,
        }))
    }),
    flow!(
        "gateway.session_busy_controls:authorize",
        |call, params: Dict, capability: String| async {
            Request::of(call, params).may(&capability).await
        }
    ),
    flow!(
        "gateway.session_busy_controls:busy_config",
        |call, params: Dict, write: Value| async {
            Request::of(call, params).setting(is_true(&write)).await
        }
    ),
    flow!(
        "gateway.session_busy_controls:verbose_config",
        |call, params: Dict, write: Value| async {
            Request::of(call, params).shown_tools(is_true(&write)).await
        }
    ),
    flow!(
        "gateway.session_busy_controls:show_reasoning_config",
        |call, params: Dict, write: Value| async {
            Request::of(call, params)
                .shown_thoughts(is_true(&write))
                .await
        }
    ),
    flow!(
        "gateway.session_busy_controls:service_tier_config",
        |call, params: Dict| async { Request::of(call, params).speed().await }
    ),
    flow!(
        "gateway.session_busy_controls:yolo_config",
        |call, params: Dict, write: Value| async {
            Request::of(call, params)
                .no_questions(is_true(&write))
                .await
        }
    ),
    flow!(
        "gateway.session_busy_controls:adopts_owner_agent",
        |call| async {
            let owner = Live::argument(call, "authority");
            let done = has_own_agent(&owner, &Live::argument(call, "ref")).await;
            match done {
                Err(error) if is_a(&owner, &error, REFUSED).await? => Ok(false),
                done => done,
            }
        }
    ),
    flow!(
        "gateway.session_busy_controls:person_input_joined",
        |call, client: Value| async {
            let owner = Live::argument(call, "authority");
            person_joined(&owner, &Live::argument(call, "ref"), &client).await
        }
    ),
    flow!(
        "gateway.session_busy_controls:deliver_latched_steers",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let agent = Live::argument(call, "agent");
            let profile: Value = owner.field("profile_id").await?;
            let near = owner.other("gateway.session_contract:SessionRef");
            let near = near.part_of("", (profile, session_id)).await?;
            for steer in Live::argument(call, "steers").items().await? {
                let text: Value = steer.value(0).await?;
                let voice: Value = steer.value(1).await?;
                let client: Value = steer.value(2).await?;
                agent
                    .call_named::<Value>("steer", [text], spoken(&voice))
                    .await?;
                person_joined(&owner, &near, &client).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_busy_controls:notify_person_joined",
        |call| async {
            let owner = Live::argument(call, "authority");
            let client = Live::argument(call, "connection")
                .known_field::<Value>("client")
                .await?
                .unwrap_or_default();
            let named = if client.is_null() {
                json!({})
            } else {
                json!({"client": client})
            };
            owner
                .other("gateway.session_busy_controls:person_input_joined")
                .call_named::<()>("", (&owner, Live::argument(call, "ref")), named)
                .await
        }
    ),
    flow!(
        "gateway.session_busy_controls:steer_media_text",
        |call, text: String, paths: Vec<String>, mimes: Vec<String>| async {
            text_with_files(&Live::argument(call, "paths"), &text, &paths, &mimes).await
        }
    ),
    flow!(
        "gateway.session_busy_controls:steer_attachments",
        |call| async {
            let owner = Live::argument(call, "authority");
            let files = keep_files(call, &owner, Live::optional(call, "attachments")).await?;
            Ok(Tuple { items: files })
        }
    ),
    flow!(
        "gateway.session_busy_controls:correct",
        |call, params: Dict, verb: String| async {
            Request::of(call, params).correct(call, &verb).await
        }
    ),
    inner!(APPLY, |call| async { apply(call).await }),
    inner!(SAVE_YOLO, |call, route: Value, on: Value| async {
        let save = Live::argument(call, "save");
        save.call::<Value>("", (route, on)).await
    }),
];

const APPLY: &str = "gateway.session_busy_controls:correct.<locals>.apply";
const SAVE_YOLO: &str = "gateway.session_busy_controls:yolo_config.<locals>.<lambda>";
const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

/// What can happen to a new message while a turn runs.
const WAYS: [&str; 3] = ["interrupt", "steer", "queue"];
/// Which tools a client shows, from none to all with their details.
const SHOWN_TOOLS: [&str; 4] = ["off", "new", "all", "verbose"];

fn on_or_off(value: &Value) -> Option<bool> {
    match strip(&str_of(value)).to_lowercase().as_str() {
        "1" | "on" | "true" => Some(true),
        "0" | "off" | "false" => Some(false),
        _ => None,
    }
}

fn spoken(voice: &Value) -> Value {
    if is_true(voice) {
        json!({"voice": voice})
    } else {
        json!({})
    }
}

/// A new message of a person ends a Stop, and it can stop the running turn. A Stop that came after the message stays.
async fn accept(call: &Call, stops: &Value, is_kept: bool) -> Step<()> {
    let owner = Live::argument(call, "authority");
    let request = Live::argument(call, "request");
    let near = request.part("ref").await?;
    let live = owner
        .part_of("sessions.__getitem__", [session_of(&near).await?])
        .await?;
    if !is_kept && live.field::<Value>("hold_stops").await? == *stops {
        owner
            .function::<Value>("gateway.session_queue_hold:lift", [&live])
            .await?;
    }
    let to_stop: Value = request.field("interrupt_admission_id").await?;
    if !is_true(&to_stop) || owner.is_on("runner._draining").await? {
        return Ok(());
    }
    let run: Dict = live.field("event_stream.execution").await?;
    if run.0.get("admission_id") != Some(&to_stop) {
        return Ok(());
    }
    let actor = Live::argument(call, "actor");
    let known = (
        &actor,
        &near,
        run.0
            .get("execution_generation")
            .cloned()
            .unwrap_or_default(),
    );
    let stop = async {
        let managed = "gateway.session_managed_worker:interrupt_managed";
        let is_done: Value = owner
            .function(managed, (&owner, known.0, known.1, &known.2))
            .await?;
        if !is_true(&is_done) {
            owner.make("interrupt", &known).await?;
        }
        Ok(())
    };
    match stop.await {
        // The turn ended a moment ago.
        Err(error) if reason(&error) == Some("stale_generation") => Ok(()),
        done => done,
    }
}

/// Whether the turn runs an agent in this process. A timed job and an own worker process take no corrections.
async fn has_own_agent(owner: &Live<'_>, near: &Live<'_>) -> Step<bool> {
    let live = owner
        .part_of("sessions.__getitem__", [session_of(near).await?])
        .await?;
    if let Some(policy) = policy_of(owner, &live).await?
        && policy.field::<Value>("source").await? == "cron"
    {
        return Ok(false);
    }
    let managed = "gateway.session_managed_worker:managed_policy";
    let managed = owner.made_by(managed, (owner, near)).await?;
    Ok(managed.is_none())
}

/// The rules that a local chat got when it began.
async fn policy_of<'a>(owner: &Live<'a>, live: &Live<'a>) -> Step<Option<Live<'a>>> {
    let known = (owner.part("runner").await?, live.child("source").await?);
    let find = "gateway.session_policy:policy_for_source";
    owner.made_by(find, known).await
}

/// The text of a person went into the running turn, so the turn does not only answer a program any more.
async fn person_joined(owner: &Live<'_>, near: &Live<'_>, client: &Value) -> Step<()> {
    let Some(live) = live_chat(owner, near).await? else {
        return Ok(());
    };
    let gateway = owner.part("runner").await?;
    let Some(peek) = gateway.child("_peek_session_state").await? else {
        return Ok(());
    };
    let route: Value = live.field("route").await?;
    let known = (&gateway, route, session_of(near).await?);
    let key: Value = owner
        .function("gateway.session_detached:running_key", known)
        .await?;
    let Some(state) = peek.make("", [key]).await? else {
        return Ok(());
    };
    if let Some(event) = state.make("turn.running_event", ()).await? {
        event.call::<()>("clear_turn_origin", ()).await?;
        if !client.is_null()
            && let Some(set) = event.method("set_turn_client").await?
        {
            set.call::<()>("", [client]).await?;
        }
    }
    Ok(())
}

/// The text with a line for each file. The agent gets a correction as text, so it opens a picture with its own tool.
async fn text_with_files(
    any: &Live<'_>,
    text: &str,
    paths: &[String],
    types: &[String],
) -> Step<String> {
    let of = |kind| {
        let all = paths.iter().zip(types);
        let all = all.filter(move |(_, name): &(_, &String)| name.starts_with(kind));
        all.map(|(path, _)| path).collect::<Vec<_>>()
    };
    let pictures: Vec<_> = of("image/")
        .iter()
        .map(|path| {
            // from Hermes (MIT, see test-kit/HERMES-LICENSE)
            format!(
                "[The user attached an image with this message. It is saved at: {path}. Its content is not \
                 inlined here: look at it yourself with vision_analyze using image_url: {path} instead of asking \
                 the user to describe it.]"
            )
        })
        .collect();
    let notes = "gateway.run_inbound:GatewayInboundMixin._prepend_inbound_media_file_notes";
    let notes: String = any
        .function(notes, ("", of("audio/"), of("video/")))
        .await?;
    let pictures = pictures.join("\n\n");
    let parts = [pictures.as_str(), strip(&notes), strip(text)];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Ok(parts.join("\n\n"))
}

/// Makes copies of the files of a correction, so that later changes of a file do not reach the agent. Returns their
/// paths and their kinds.
async fn keep_files(
    call: &Call,
    owner: &Live<'_>,
    files: Option<Live<'_>>,
) -> Step<(Vec<String>, Vec<String>)> {
    let lease = owner.other("gateway.session_ingress_media:capture_lease");
    let work = async {
        let admit = "gateway.session_ingress_media:admit_attachments";
        let kept: Dict = in_thread(call, admit, json!([files])).await?;
        let kept = kept.0.get("attachments_v1");
        let texts = |name: &str, field: Option<&str>| -> Vec<String> {
            let items = kept.and_then(|kept| kept.get(name)?.as_array());
            let items = items.into_iter().flatten();
            let items = items.filter_map(|item| match field {
                Some(field) => item.get(field)?.as_str(),
                None => item.as_str(),
            });
            items.map(str::to_owned).collect()
        };
        let paths = texts("media", Some("path"));
        let hold = "gateway.session_ingress_media:hold_unadmitted_media";
        owner.function::<Value>(hold, [&paths]).await?;
        Ok((paths, texts("media_types", None)))
    };
    lease.within("", [owner], work).await
}

/// A request of a client for one chat.
struct Request<'a> {
    door: Live<'a>,
    owner: Live<'a>,
    near: Live<'a>,
    params: Map<String, Value>,
}

impl<'a> Request<'a> {
    fn of(call: &'a Call, params: Dict) -> Self {
        Self {
            door: Live::argument(call, "connection"),
            owner: Live::argument(call, "connection.authority"),
            near: Live::argument(call, "ref"),
            params: params.0,
        }
    }

    fn param(&self, name: &str) -> &Value {
        self.params.get(name).unwrap_or(&Value::Null)
    }

    fn has_only(&self, names: &[&str]) -> bool {
        self.params
            .keys()
            .all(|name| names.contains(&name.as_str()))
    }

    /// Refuses a client without this right, and a request for another profile.
    async fn may(&self, capability: &str) -> Step<()> {
        let actor = self.door.child("actor").await?;
        self.owner
            .call::<Value>("authorize", (actor, &self.near, capability))
            .await?;
        let profile = match self.param("profile") {
            Value::Null => return Ok(()),
            Value::String(profile) => profile,
            _ => return Err(refusal("invalid_params")),
        };
        if profile.is_empty() {
            return Ok(());
        }
        let home: Value = self.owner.field("profile_id").await?;
        let known = (profile, made("pathlib:Path", &[home]));
        let is_own: Value = self
            .owner
            .function("hermes_cli.profiles:profile_matches_home", known)
            .await?;
        if is_true(&is_own) {
            Ok(())
        } else {
            Err(refusal("profile_mismatch"))
        }
    }

    async fn may_change(&self, is_write: bool) -> Step<()> {
        let capability = if is_write {
            "session:control"
        } else {
            "session:read"
        };
        self.may(capability).await
    }

    async fn live(&self) -> Step<Live<'a>> {
        let session = session_of(&self.near).await?;
        self.owner.part_of("sessions.__getitem__", [session]).await
    }

    async fn setting(&self, is_write: bool) -> Step<Value> {
        let key = self.param("key").as_str().unwrap_or_default();
        if is_write && key == "model" {
            // A model has its own request, with checks that this one does not have.
            return Err(refusal("use_session_mutation_model"));
        }
        let allowed: &[&str] = if is_write {
            &["session_id", "profile", "key", "value"]
        } else {
            &["session_id", "profile", "key"]
        };
        let session = session_of(&self.near).await?;
        if !self.has_only(allowed) || !is_true(&session) {
            return Err(refusal("invalid_params"));
        }
        match key {
            "verbose" => self.shown_tools(is_write).await,
            "show_reasoning" => self.shown_thoughts(is_write).await,
            "service_tier" if is_write => self.speed().await,
            "yolo" => self.no_questions(is_write).await,
            "busy" => self.while_busy(is_write).await,
            _ => Err(refusal("invalid_params")),
        }
    }

    /// What happens to a new message while a turn runs.
    async fn while_busy(&self, is_write: bool) -> Step<Value> {
        let is_way = |value: &Value| WAYS.iter().any(|way| value == *way);
        if is_write && !is_way(self.param("value")) {
            return Err(refusal("invalid_params"));
        }
        self.may_change(is_write).await?;
        let live = self.live().await?;
        if is_write {
            live.set("busy_input_mode", self.param("value")).await?;
        }
        let known: Option<Value> = live.known_field("busy_input_mode").await?;
        let mut value = known.unwrap_or_default();
        if value.is_null() {
            let policy = policy_of(&self.owner, &live).await?;
            // A person at the full-screen client writes the next message while the agent works.
            let mut standard = "interrupt";
            value = if let Some(policy) = policy {
                if policy.known_field::<Value>("source").await? == Some("tui".into()) {
                    standard = "queue";
                }
                let config: Dict = policy.call("config", ()).await?;
                let display = config.0.get("display");
                let chosen = display.and_then(|display| display.get("busy_input_mode"));
                chosen.cloned().unwrap_or_default()
            } else {
                let source = live.child("source").await?;
                self.owner
                    .call("runner._effective_busy_input_mode", [source])
                    .await?
            };
            if !is_way(&value) {
                value = standard.into();
            }
        }
        Ok(json!({"key": "busy", "value": value, "scope": "session"}))
    }

    async fn shown_tools(&self, is_write: bool) -> Step<Value> {
        let value = self.param("value");
        let place = |value: &Value| SHOWN_TOOLS.iter().position(|name| value == *name);
        if is_write && value != "cycle" && place(value).is_none() {
            return Err(refusal("invalid_params"));
        }
        self.may_change(is_write).await?;
        let live = self.live().await?;
        let known: Option<Value> = live.known_field("tool_progress_mode").await?;
        let mut now = known.filter(is_true).unwrap_or_else(|| "all".into());
        if is_write {
            now = if value == "cycle" {
                let Some(place) = place(&now) else {
                    let text = "tuple.index(x): x not in tuple";
                    return Err(HermesError::new("builtins:ValueError", text));
                };
                SHOWN_TOOLS[(place + 1) % SHOWN_TOOLS.len()].into()
            } else {
                value.clone()
            };
            live.set("tool_progress_mode", &now).await?;
        }
        Ok(json!({"key": "verbose", "value": now, "scope": "session"}))
    }

    /// Whether a client gets the thoughts of the model.
    async fn shown_thoughts(&self, is_write: bool) -> Step<Value> {
        let chosen = on_or_off(self.param("value"));
        if is_write && chosen.is_none() {
            return Err(refusal("invalid_params"));
        }
        self.may_change(is_write).await?;
        let live = self.live().await?;
        if is_write {
            live.set("show_reasoning", chosen).await?;
        }
        let known: Option<Value> = live.known_field("show_reasoning").await?;
        let mut value = known.unwrap_or_default();
        if value.is_null() {
            let policy = policy_of(&self.owner, &live).await?;
            let standard = "gateway.local_viewer_events:launch_shows_reasoning";
            value = self.owner.function(standard, (policy, &self.owner)).await?;
        }
        let value = if value == Value::Bool(true) { "1" } else { "0" };
        Ok(json!({"key": "show_reasoning", "value": value, "scope": "session"}))
    }

    /// The speed that the next turn asks the provider of the model for.
    async fn speed(&self) -> Step<Value> {
        let mut tier = Value::Null;
        if let value @ Value::String(_) = self.param("value") {
            let parse = "agent.fast_mode:parse_exact_service_tier";
            let parsed = self.owner.function(parse, [value]).await;
            tier = match parsed {
                Err(error) if is_a(&self.owner, &error, &["builtins:ValueError"]).await? => {
                    Value::Null
                }
                parsed => parsed?,
            };
        }
        if tier.is_null() {
            return Err(refusal("invalid_params"));
        }
        self.may("session:control").await?;
        let live = self.live().await?;
        let route: Value = live.field("route").await?;
        let chosen = Some(&tier).filter(|tier| is_true(tier));
        self.owner
            .call::<Value>("runner._set_session_service_tier_override", (route, chosen))
            .await?;
        let is_fast: Value = self
            .owner
            .function(
                "gateway.session_local:service_tier_fast",
                (&self.owner, &self.near, &tier),
            )
            .await?;
        let news = json!({"service_tier": tier, "fast": is_fast});
        self.owner
            .function::<Value>(
                "gateway.session_local:publish_local_session_info",
                (&self.owner, &self.near, news),
            )
            .await?;
        let value = chosen.cloned().unwrap_or_else(|| "normal".into());
        Ok(json!({"key": "service_tier", "value": value, "scope": "session"}))
    }

    /// Whether commands run without a question in this chat. The database gets the change first, so a restart does not
    /// bring an old value back.
    async fn no_questions(&self, is_write: bool) -> Step<Value> {
        let value = self.param("value");
        let chosen = on_or_off(value);
        if is_write && !value.is_null() && chosen.is_none() {
            return Err(refusal("invalid_params"));
        }
        self.may_change(is_write).await?;
        let owner = &self.owner;
        let live = self.live().await?;
        let route: Value = live.field("route").await?;
        let policy = policy_of(owner, &live).await?;
        let gateway = owner.part("runner").await?;
        let store = gateway.child("session_store").await?;
        let entry = match &store {
            Some(_) => {
                let find = "async_session_store.lookup_by_session_key";
                gateway.make(find, [&route]).await?
            }
            None => None,
        };
        let saved = match &entry {
            Some(entry) => entry.known_field::<Value>("yolo").await?,
            None => None,
        };
        let is_saved = saved == Some(Value::Bool(true));
        let at_start = match &policy {
            Some(policy) => policy.is_on("yolo").await?,
            None => false,
        };
        owner
            .other("approval.yolo:restore_gateway_yolo")
            .call_named::<Value>("", (&route, saved), json!({"launch": at_start}))
            .await?;
        let is_on = "approval.gate:is_session_yolo_enabled";
        let is_on: Value = owner.function(is_on, [&route]).await?;
        let mut is_on = is_true(&is_on) || is_saved;
        if is_write {
            let save = match &store {
                Some(store) => {
                    let save = store.part("set_session_yolo").await?;
                    let known = json!({"save": save, "route": route});
                    Some(owner.callback(SAVE_YOLO, known, &["on"]).await?)
                }
                None => None,
            };
            let change = owner.other("approval.yolo:toggle_session_yolo");
            let named = json!({"persisted": is_saved, "persist": save});
            let done: Value = owner
                .other("asyncio:to_thread")
                .call_named("", (change, &route, chosen), named)
                .await?;
            is_on = is_true(&done);
        }
        let value = if is_on { "1" } else { "0" };
        Ok(json!({"key": "yolo", "value": value, "scope": "session"}))
    }

    /// Sends a text into the running turn.
    async fn correct(&self, call: &Call, verb: &str) -> Step<Value> {
        let start: f64 = self.owner.function(CLOCK, ()).await?;
        let files = self.param("attachments");
        let run = self.param("execution_generation");
        let Some(text) = self.correction(verb) else {
            return Err(refusal("invalid_params"));
        };
        let voice = "agent.voice_turn_route:parse_voice_aside";
        let voice = self
            .owner
            .function(voice, [self.param("voice_aside")])
            .await;
        let voice: Value = match voice {
            Err(error) if is_a(&self.owner, &error, &["builtins:ValueError"]).await? => {
                return Err(refusal("invalid_params"));
            }
            voice => voice?,
        };
        self.may("session:control").await?;
        if let Some(stop) = self.door.child("_typed_voice_stop").await? {
            let known = (&self.near, Live::argument(call, "params"));
            if stop.says("", known).await? {
                return Ok(json!({"voice_stopped": true}));
            }
        }
        let is_spoken = is_true(&voice);
        let has_goal = verb == "steer" && !is_spoken && {
            let has_goal = "gateway.session_control_actions:has_running_goal";
            let has_goal: Value = in_thread(call, has_goal, json!([self.owner, self.near])).await?;
            is_true(&has_goal)
        };
        let mut sent = text.to_owned();
        if !files.is_null() {
            let keep = "gateway.session_busy_controls:steer_attachments";
            let known = (&self.owner, files);
            let kept: Tuple<(Vec<String>, Vec<String>)> = self.owner.function(keep, known).await?;
            let (paths, types) = kept.items;
            sent = text_with_files(&self.owner, text, &paths, &types).await?;
        }
        let known = json!({
            "authority": self.owner, "ref": self.near, "connection": self.door,
            "generation": run, "verb": verb, "text": text, "sent": sent, "voice": voice,
            "has_goal": has_goal,
        });
        let apply = self.owner.callback(APPLY, known, &[]).await?;
        let session = session_of(&self.near).await?;
        let known = (session, run, apply);
        let done: Dict = self
            .owner
            .call("with_running_generation_async", known)
            .await?;
        let status = done.0.get("status").and_then(Value::as_str);
        if !is_spoken && matches!(status, Some("queued" | "redirected")) {
            let pause = "gateway.session_control_actions:pause_interrupted_goal";
            let known = (&self.owner, &self.near, start);
            self.owner.function::<Value>(pause, known).await?;
        }
        Ok(Value::Object(done.0))
    }

    /// The text of a correction. `None` is a wrong request.
    fn correction(&self, verb: &str) -> Option<&str> {
        let files = self.param("attachments");
        let allowed = [
            "session_id",
            "profile",
            "text",
            "execution_generation",
            "voice_aside",
            "attachments",
        ];
        let text = self.param("text").as_str()?;
        let is_right = self.has_only(&allowed)
            && (!strip(text).is_empty() || is_true(files))
            && (files.is_null() || verb == "steer")
            && self.param("execution_generation").is_i64();
        is_right.then_some(text)
    }
}

const CLOCK: &str = "gateway.session_busy_controls:time.time";

/// Gives the text to the agent. Python calls it with the lock of the chat, while exactly this turn runs.
async fn apply(call: &Call) -> Step<Value> {
    let (owner, near, door) = (
        Live::argument(call, "authority"),
        Live::argument(call, "ref"),
        Live::argument(call, "connection"),
    );
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let (run, text, sent, voice) = (
        given("generation"),
        given("text"),
        given("sent"),
        given("voice"),
    );
    let verb: String = call.get("verb").unwrap_or_default();
    let workers = owner.child("_managed_workers").await?;
    if let Some(workers) = workers
        && workers
            .says("__contains__", [session_of(&near).await?])
            .await?
    {
        // Another process runs this turn, and it takes no corrections.
        return Err(refusal("unsupported_control"));
    }
    let epoch: Value = owner.field("epoch").await?;
    let answer = |status: &str| {
        json!({
            "status": status, "text": text, "execution_generation": run, "authority_epoch": epoch,
        })
    };
    let joined = async || {
        let joined = "gateway.session_busy_controls:notify_person_joined";
        owner.function::<()>(joined, (&owner, &near, &door)).await
    };
    let is_steer = verb == "steer";
    let mut named = json!({});
    if is_steer
        && let Some(client) = door.known_field::<Value>("client").await?
        && !client.is_null()
    {
        named["client"] = client;
    }
    let latched = is_steer.then_some(&sent);
    let known = (&near, &run, latched, &voice);
    let found = owner.part_of_named("steer_agent", known, named).await?;
    if found.value::<bool>(1).await? {
        joined().await?;
        return Ok(answer("queued"));
    }
    let Some(agent) = found.item(0).await? else {
        // The turn has no agent any more, so the client sends the text as the next message.
        let mut answer = answer("rejected");
        answer["delivered"] = false.into();
        return Ok(answer);
    };
    let Some(method) = agent.method(&verb).await? else {
        return Err(refusal("execution_not_ready"));
    };
    let mut is_taken = false;
    if given("has_goal") == Value::Bool(true)
        && let Some(redirect) = agent.method("redirect").await?
    {
        is_taken = redirect.says("", [&sent]).await?;
    }
    if !is_taken {
        let done: Value = method.call_named("", [&sent], spoken(&voice)).await?;
        is_taken = is_true(&done);
    }
    if !is_taken {
        return Ok(answer("rejected"));
    }
    joined().await?;
    Ok(answer(if is_steer { "queued" } else { "redirected" }))
}
