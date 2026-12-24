//! Which clients a person used a short time ago. A plugin asks at the end of a turn, so that a phone can stay quiet when
//! somebody already looks at the chat.
//!
//! Each connection keeps what the gateway saw itself (a message, an answer to a question) and what the client told about
//! the computer. All of it stays only in memory.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::{Step, fields, made};
use crate::gateway::rules::{
    Rule,
    live::Live,
    macros::{flow, for_python, plain},
    values::{Object, Plain, Record, Tuple, is_true},
};

/// The most chats that a connection remembers, once for its own look and once for the reports.
const MOST_CHATS: usize = 16;
const LONGEST_ID: usize = 256;
/// The requests that a person makes with the hands. To open a window is not one of them.
const BY_HAND: [&str; 9] = [
    "prompt.submit",
    "prompt.steer_queued",
    "prompt.replace_queued",
    "prompt.resume_queue",
    "approval.respond",
    "clarify.respond",
    "session.interrupt",
    "session.steer",
    "session.redirect",
];

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Seen {
    last_input: f64,
    /// `input` when the gateway saw it itself, or `system` and `page` of a report.
    basis: String,
    can_alert: Option<bool>,
    /// When the report came. It is empty for what the gateway saw itself.
    reported_at: Option<f64>,
}

/// Seconds since the last use, how we know it, and if the client can show a message.
type Idle = Tuple<(f64, String, Option<bool>)>;

/// A report that came after a newer one.
/// It is `gateway.session_presence:_is_stale` of Hermes.
fn is_old(known: Option<&Seen>, reported_at: Option<f64>) -> bool {
    let known = known.and_then(|known| known.reported_at);
    known.is_some_and(|known| reported_at.is_some_and(|now| now < known))
}

#[derive(Clone, Debug, PartialEq)]
struct Chat {
    /// The profile whose gateway saw the person. A report does not name a profile.
    profile: Value,
    is_report: bool,
    id: String,
}

/// All that a connection knows about its person. The newest is last.
#[derive(Debug, Default)]
struct Presence {
    chats: Vec<(Chat, Seen)>,
    client_seen: Option<Seen>,
    client_report: Option<Seen>,
    last_reported_at: Option<f64>,
    last_away_at: Option<f64>,
}

/// What a client tells about its person.
struct Report {
    chats: Vec<String>,
    at: f64,
    basis: String,
    can_alert: bool,
    is_active: Option<bool>,
    reported_at: Option<f64>,
}

/// The fields of `ClientPresence`. A report has this object in the place of the profile.
const FIELDS: [&str; 5] = [
    "_records",
    "_client_seen",
    "_client_report",
    "_last_reported_at",
    "_last_away_at",
];
const REPORTED: &str = "gateway.session_presence:_REPORTED";

type Kept = Option<Record<Seen>>;

fn kept(seen: Option<&Seen>) -> Kept {
    let class = "gateway.session_presence:_Record".to_owned();
    seen.cloned().map(|fields| Record { class, fields })
}

impl Presence {
    async fn of(this: &Live<'_>) -> Step<Self> {
        let (chats, seen, report, last_reported_at, last_away_at): (Value, Kept, Kept, _, _) =
            fields(this, &FIELDS).await?;
        let chats = match chats.get("$map") {
            Some(pairs) => Vec::deserialize(pairs).map_err(|_| for_python())?,
            None => Vec::new(),
        };
        let chat = |(
            Tuple {
                items: (profile, id),
            },
            seen,
        ): (Tuple<(Value, String)>, Record<Seen>)| {
            let is_report = profile.is_object();
            let profile = if is_report { Value::Null } else { profile };
            (
                Chat {
                    profile,
                    is_report,
                    id,
                },
                seen.fields,
            )
        };
        Ok(Self {
            chats: chats.into_iter().map(chat).collect(),
            client_seen: seen.map(|seen| seen.fields),
            client_report: report.map(|report| report.fields),
            last_reported_at,
            last_away_at,
        })
    }

    async fn write(&self, this: &Live<'_>) -> Step<()> {
        let pair = |(chat, seen): &(Chat, Seen)| {
            let profile = if chat.is_report {
                json!(Object::name(REPORTED))
            } else {
                chat.profile.clone()
            };
            json!([
                Tuple {
                    items: (profile, &chat.id)
                },
                kept(Some(seen))
            ])
        };
        let pairs: Vec<_> = self.chats.iter().map(pair).collect();
        let (seen, report) = (
            kept(self.client_seen.as_ref()),
            kept(self.client_report.as_ref()),
        );
        let new = json!({
            "_records": made("collections:OrderedDict", &[json!({"$map": pairs})]), "_client_seen": seen,
            "_client_report": report, "_last_reported_at": self.last_reported_at, "_last_away_at": self.last_away_at,
        });
        this.call("__dict__.update", [new]).await
    }

    fn get(&self, chat: &Chat) -> Option<&Seen> {
        self.chats
            .iter()
            .find(|(known, _)| known == chat)
            .map(|(_, seen)| seen)
    }

    /// It is `gateway.session_presence:ClientPresence._keep` of Hermes.
    fn keep(&mut self, chat: Chat, seen: Seen) {
        self.chats.retain(|(known, _)| *known != chat);
        let is_report = chat.is_report;
        self.chats.push((chat, seen));
        // Each source has its own limit. The input on many chats must not push their reports out.
        let count = self
            .chats
            .iter()
            .filter(|(chat, _)| chat.is_report == is_report)
            .count();
        if count > MOST_CHATS
            && let Some(oldest) = self
                .chats
                .iter()
                .position(|(chat, _)| chat.is_report == is_report)
        {
            self.chats.remove(oldest);
        }
    }

    fn seen(&mut self, profile: Value, id: String, at: f64) {
        if let Some(away) = self.last_away_at
            && at <= away
        {
            tracing::debug!("client.activity stale seen ignored at={at:.3} last_away={away:.3}");
            return;
        }
        let new = Seen {
            last_input: at,
            basis: "input".to_owned(),
            can_alert: None,
            reported_at: None,
        };
        let chat = Chat {
            profile,
            is_report: false,
            id,
        };
        // An older time never moves the clock back.
        let is_new = |known: Option<&Seen>| known.is_none_or(|known| at >= known.last_input);
        if is_new(self.get(&chat)) {
            self.keep(chat, new.clone());
        }
        if is_new(self.client_seen.as_ref()) {
            self.client_seen = Some(new);
        }
    }

    fn is_late(&self, reported_at: f64, what: &str) -> bool {
        let Some(last) = self.last_reported_at.filter(|last| reported_at < *last) else {
            return false;
        };
        tracing::debug!(
            "client.activity stale {what} ignored reported_at={reported_at:.3} last={last:.3}"
        );
        true
    }

    /// Takes a report. It replaces the last report and never what the gateway saw itself.
    /// It is `gateway.session_presence:ClientPresence._apply_client_report` of Hermes.
    fn report(&mut self, report: &Report) {
        if let Some(at) = report.reported_at {
            if self.is_late(at, "report") {
                return;
            }
            self.last_reported_at = Some(at);
        }
        let named: HashSet<_> = report.chats.iter().collect();
        self.chats.retain(|(chat, seen)| {
            !chat.is_report || named.contains(&chat.id) || is_old(Some(seen), report.reported_at)
        });
        let new = |can_alert| Seen {
            last_input: report.at,
            basis: report.basis.clone(),
            can_alert: Some(can_alert),
            reported_at: report.reported_at,
        };
        for id in &report.chats {
            let chat = Chat {
                profile: Value::Null,
                is_report: true,
                id: id.clone(),
            };
            if !is_old(self.get(&chat), report.reported_at) {
                self.keep(chat, new(report.can_alert));
            }
        }
        let is_late = is_old(self.client_report.as_ref(), report.reported_at);
        let mut take = |report| {
            if !is_late {
                self.client_report = report;
            }
        };
        let action = match report.is_active {
            _ if !report.chats.is_empty() => {
                take(Some(new(report.can_alert)));
                "sessions"
            }
            Some(true) => {
                take(Some(new(true)));
                "connection_active"
            }
            _ if report.is_active.is_some() || !report.can_alert => {
                take(Some(new(false)));
                "connection_inactive"
            }
            _ => {
                take(None);
                if report.reported_at.is_none_or(|at| self.was_seen_until(at)) {
                    self.client_seen = None;
                }
                "legacy_withdraw"
            }
        };
        tracing::debug!(
            "client.activity {action} sessions={} basis={} can_alert={} reported_at={}",
            report.chats.len(),
            report.basis,
            if report.can_alert { "True" } else { "False" },
            report
                .reported_at
                .map_or_else(|| "None".to_owned(), crate::gateway::python::float_text),
        );
    }

    fn was_seen_until(&self, at: f64) -> bool {
        self.client_seen
            .as_ref()
            .is_some_and(|seen| seen.last_input <= at)
    }

    /// The person is away. With a time, only what is older than the time goes.
    fn clear(&mut self, reported_at: Option<f64>) {
        let Some(at) = reported_at else {
            *self = Self::default();
            tracing::debug!("client.activity cleared (unbounded)");
            return;
        };
        if self.is_late(at, "away") {
            return;
        }
        self.last_reported_at = Some(at);
        self.last_away_at = Some(self.last_away_at.map_or(at, |last| last.max(at)));
        self.chats.retain(|(chat, seen)| {
            !(chat.is_report || seen.last_input <= at) || is_old(Some(seen), reported_at)
        });
        if !is_old(self.client_report.as_ref(), reported_at) {
            self.client_report = None;
        }
        if self.was_seen_until(at) {
            self.client_seen = None;
        }
        let kept = if self.client_seen.is_some() {
            "True"
        } else {
            "False"
        };
        tracing::debug!("client.activity cleared away reported_at={at:.3} kept_seen={kept}");
    }

    fn read(&self, profile: Value, id: String, now: f64, with_report: bool) -> Option<Idle> {
        let report = Chat {
            profile: Value::Null,
            is_report: true,
            id: id.clone(),
        };
        let report = self.get(&report).filter(|_| with_report);
        newest(
            self.get(&Chat {
                profile,
                is_report: false,
                id,
            }),
            report,
            now,
        )
    }
}

/// The newer one of what the gateway saw and what the client told.
/// It is `gateway.session_presence:_read_pair` of Hermes.
fn newest(seen: Option<&Seen>, report: Option<&Seen>, now: f64) -> Option<Idle> {
    let (newest, can_alert) = match (seen, report) {
        (None, None) => return None,
        (Some(seen), None) => (seen, None),
        (Some(seen), Some(report)) if seen.last_input > report.last_input => {
            // New input is stronger than an older "no", but not than a "no" that came after it.
            let came = report.reported_at.unwrap_or(report.last_input);
            let is_past = report.can_alert == Some(false) && seen.last_input > came;
            (seen, report.can_alert.filter(|_| !is_past))
        }
        (_, Some(report)) => (report, report.can_alert),
    };
    let idle = (now - newest.last_input).max(0.0);
    Some(Tuple {
        items: (idle, newest.basis.clone(), can_alert),
    })
}

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_presence:current_receipt_order",
        |call| async {
            let near = Live::name(call, "gateway.session_presence:_RECEIVED_AT");
            let at: Option<f64> = near.call("get", ()).await?;
            let Some(at) = at else { return Ok(None) };
            let count: i64 = own(&near, "_RECEIVED_SEQ").call("get", ()).await?;
            Ok(Some(Tuple { items: (at, count) }))
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_lock", own(&this, "threading.Lock").part_of("", ()).await?)
                .await?;
            let id = own(&this, "uuid.uuid4").part_of("", ()).await?;
            this.set("connection_id", id.field::<String>("hex").await?)
                .await?;
            Presence::default().write(&this).await
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.seen",
        |call, profile_id: Value, session_id: String, at: f64| async {
            change(&Live::argument(call, "self"), |state| {
                state.seen(profile_id, session_id, at);
            })
            .await
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.reported",
        |call, session_ids: Vec<String>, at: f64, basis: String, can_alert: bool| async {
            let this = Live::argument(call, "self");
            let reported_at = call.get("reported_at").flatten();
            if call.get("away").unwrap_or_default() {
                return this
                    .call_named("clear", (), json!({"reported_at": reported_at}))
                    .await;
            }
            let is_active = call.get("connection_active").flatten();
            let report = Report {
                chats: session_ids,
                at,
                basis,
                can_alert,
                is_active,
                reported_at,
            };
            change(&this, |state| state.report(&report)).await
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.clear",
        |call, reported_at: Option<f64>| async {
            change(&Live::argument(call, "self"), |state| {
                state.clear(reported_at);
            })
            .await
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.forget_report",
        |call, session_id: String| async {
            let gone = Chat {
                profile: Value::Null,
                is_report: true,
                id: session_id,
            };
            change(&Live::argument(call, "self"), |state| {
                state.chats.retain(|(chat, _)| *chat != gone);
            })
            .await
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.read",
        |call, profile_id: Value, session_id: String, now: f64, reported: bool| async {
            let this = Live::argument(call, "self");
            let state = this.hold("_lock", Presence::of(&this)).await?;
            Ok(state.read(profile_id, session_id, now, reported))
        }
    ),
    flow!(
        "gateway.session_presence:ClientPresence.read_client",
        |call, now: f64| async {
            let this = Live::argument(call, "self");
            let state = this.hold("_lock", Presence::of(&this)).await?;
            Ok(newest(
                state.client_seen.as_ref(),
                state.client_report.as_ref(),
                now,
            ))
        }
    ),
    flow!(
        "gateway.session_presence:touch",
        |call, method: Value, params: Value| async {
            let connection = Live::argument(call, "connection");
            let id = params.get("session_id").filter(|id| is_id(id));
            if let Some(id) = id
                && method
                    .as_str()
                    .is_some_and(|method| BY_HAND.contains(&method))
            {
                own(&connection, "seen")
                    .call::<()>("", (&connection, id))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_presence:seen",
        |call, session_id: String| async {
            let connection = Live::argument(call, "connection");
            let Some(presence) = connection.child("transport.client_presence").await? else {
                return Ok(());
            };
            let profile: Option<Value> = connection.known_field("authority.profile_id").await?;
            let at: Option<f64> = own(&connection, "_RECEIVED_AT").call("get", ()).await?;
            let at = match at {
                Some(at) => at,
                None => now(&connection).await?,
            };
            presence.call("seen", (profile, session_id, at)).await
        }
    ),
    plain!(
        "gateway.session_presence:_session_id",
        &[],
        |call, value: Value| is_id(&value)
    ),
    plain!(
        "gateway.session_presence:_idle_problem",
        &[],
        |call, idle: Value| !is_idle(&idle)
    ),
    plain!(
        "gateway.session_presence:activity_problem",
        &[],
        |call, params: Plain| problem(&params.0)
    ),
    flow!(
        "gateway.session_presence:report",
        |call, params: Plain| async {
            let transport = Live::argument(call, "transport");
            let given = call.get::<Option<f64>>("now").flatten();
            report(&transport, &params.0, given).await
        }
    ),
    flow!(
        "gateway.session_presence:_attached",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            is_attached(&owner, &owner.given("transport"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_presence:_attached_elsewhere",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            is_elsewhere(&owner, &owner.given("transport"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_presence:detached",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let transport = owner.given("transport");
            if let Some(presence) = transport.child("client_presence").await?
                && !is_attached(&owner, &transport, &session_id).await?
                && !is_elsewhere(&owner, &transport, &session_id).await?
            {
                presence.call::<()>("forget_report", [session_id]).await?;
            }
            Ok(())
        }
    ),
    plain!(
        "gateway.session_presence:_is_closed",
        &[".transport._closed"],
        |call| { call.need::<Value>(".transport._closed") == Some(json!(true)) }
    ),
    plain!(
        "gateway.session_presence:_is_retired",
        &[".authority.retired"],
        |call| { call.need::<Value>(".authority.retired") == Some(json!(true)) }
    ),
    flow!("gateway.session_presence:_connection_id", |call| async {
        connection_id(
            &Live::argument(call, "transport"),
            call.get("transport_id").unwrap_or_default(),
        )
        .await
    }),
    flow!("gateway.session_presence:_client_entry", |call| async {
        let seen = call.get("seen_here").flatten();
        entry(
            &Live::argument(call, "transport"),
            seen,
            call.get("transport_id").unwrap_or_default(),
        )
        .await
    }),
    flow!(
        "gateway.session_presence:viewers",
        |call, session_id: Value| async {
            viewers(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!("gateway.session_presence:active_clients", |call| async {
        active_clients(&Live::argument(call, "authority")).await
    }),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_presence:{name}"))
}

/// The clock that never goes back.
async fn now(any: &Live<'_>) -> Step<f64> {
    own(any, "time.monotonic").call("", ()).await
}

/// Changes the state of a connection. No other thread sees half of it.
async fn change(this: &Live<'_>, change: impl FnOnce(&mut Presence)) -> Step<()> {
    let work = async {
        let mut state = Presence::of(this).await?;
        change(&mut state);
        state.write(this).await
    };
    this.hold("_lock", work).await
}

fn is_id(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|id| !id.is_empty() && id.chars().count() <= LONGEST_ID)
}

/// A number of seconds. A client can also send a number that no float can hold.
fn is_idle(value: &Value) -> bool {
    value
        .as_f64()
        .is_some_and(|idle| idle.is_finite() && idle >= 0.0)
}

/// Why this is not a report of a client.
fn problem(params: &Value) -> Option<String> {
    let of = |name: &str| params.get(name).unwrap_or(&Value::Null);
    let chats = of("sessions").as_array();
    if !chats.is_some_and(|chats| chats.len() <= MOST_CHATS && chats.iter().all(is_id)) {
        return Some(format!(
            "sessions must be a list of at most {MOST_CHATS} session ids of at most {LONGEST_ID} characters"
        ));
    }
    let text = if !is_idle(of("idle_seconds")) {
        "idle_seconds must be a number >= 0"
    } else if !matches!(of("basis").as_str(), Some("system" | "page")) {
        "basis must be \"system\" or \"page\""
    } else if !(of("can_alert").is_null() || of("can_alert").is_boolean()) {
        "can_alert must be a boolean or null"
    } else if params.get("away").is_some_and(|away| !away.is_boolean()) {
        "away must be a boolean"
    } else {
        return None;
    };
    Some(text.to_owned())
}

/// Takes the `client.activity` of a client. The answer is why it is refused.
async fn report(transport: &Live<'_>, params: &Value, given: Option<f64>) -> Step<Option<String>> {
    let Some(presence) = transport.child("client_presence").await? else {
        return Ok(None);
    };
    if let Some(problem) = problem(params) {
        tracing::debug!("client.activity refused: {problem}");
        return Ok(Some(problem));
    }
    let at = match given {
        Some(at) => Some(at),
        None => own(transport, "_RECEIVED_AT").call("get", ()).await?,
    };
    let at = match at {
        Some(at) => at,
        None => now(transport).await?,
    };
    if params.get("away").is_some_and(is_true) {
        presence
            .call_named::<()>("clear", (), json!({"reported_at": at}))
            .await?;
        return Ok(None);
    }
    let can_alert = params.get("can_alert").and_then(Value::as_bool);
    let since = at - params["idle_seconds"].as_f64().unwrap_or_default();
    let known = (
        &params["sessions"],
        since,
        &params["basis"],
        can_alert.unwrap_or(true),
    );
    // No word about it is not the same as a yes: an old client takes its report back in this way.
    let named = json!({"connection_active": can_alert, "reported_at": at});
    presence.call_named::<()>("reported", known, named).await?;
    Ok(None)
}

/// The clients of a chat that are connected.
async fn subscribers<'a>(live: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let list = live.part_of("subscribers.values", ()).await?;
    live.other("builtins:list")
        .part_of("", [list])
        .await?
        .items()
        .await
}

async fn is_attached(owner: &Live<'_>, transport: &Live<'_>, chat: &Value) -> Step<bool> {
    let Some(live) = owner.make("sessions.get", [chat]).await? else {
        return Ok(false);
    };
    for actor in subscribers(&live).await? {
        let id: Value = actor.field("transport_id").await?;
        if let Some(known) = owner.make("events.get", [id]).await?
            && known.same(transport).await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// All profiles of the gateway.
async fn owners<'a>(owner: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let gateway = owner.child("runner").await?;
    let all = "gateway.session_authorities:all_authorities";
    match owner.made_by(all, [gateway]).await? {
        Some(all) => all.items().await,
        None => Ok(Vec::new()),
    }
}

/// Whether the client also looks at a chat with the same name in another profile.
async fn is_elsewhere(owner: &Live<'_>, transport: &Live<'_>, chat: &Value) -> Step<bool> {
    for other in owners(owner).await? {
        if !other.same(owner).await? && is_attached(&other, transport, chat).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A name for a connection that says nothing about the memory of the program.
async fn connection_id(transport: &Live<'_>, given: Option<String>) -> Step<String> {
    for name in ["connection_id", "client_presence.connection_id"] {
        if let Some(Value::String(id)) = transport.known_field(name).await?
            && !id.is_empty()
        {
            return Ok(id);
        }
    }
    if let Some(given) = given.filter(|given| !given.is_empty()) {
        return Ok(given);
    }
    let new = own(transport, "uuid.uuid4").part_of("", ()).await?;
    let new: String = new.field("hex").await?;
    match transport.set("connection_id", &new).await {
        Err(error) if !error.is("AttributeError") && !error.is("TypeError") => Err(error),
        _ => Ok(new),
    }
}

async fn entry(transport: &Live<'_>, seen: Option<Idle>, given: Option<String>) -> Step<Value> {
    let who: Option<Value> = transport.known_field("client_identity").await?;
    let who = who.unwrap_or_default();
    let (idle, basis, can_alert) = seen
        .map(|seen| seen.items)
        .map_or_default(|(idle, basis, can_alert)| (Some(idle), Some(basis), can_alert));
    Ok(json!({
        "name": who.get("name"), "kind": who.get("kind"), "idle_seconds": idle, "basis": basis,
        "can_alert": can_alert, "connection_id": connection_id(transport, given).await?,
    }))
}

async fn is_true_field(any: &Live<'_>, name: &str) -> Step<bool> {
    Ok(any.known_field::<Value>(name).await? == Some(json!(true)))
}

async fn viewers(owner: &Live<'_>, chat: &Value) -> Step<Vec<Value>> {
    if is_true_field(owner, "retired").await? {
        return Ok(Vec::new());
    }
    let Some(live) = owner.make("sessions.get", [chat]).await? else {
        return Ok(Vec::new());
    };
    let now = now(owner).await?;
    let mut entries = Vec::new();
    for actor in subscribers(&live).await? {
        let id: Value = actor.field("transport_id").await?;
        let Some(transport) = owner.make("events.get", [&id]).await? else {
            continue;
        };
        if is_true_field(&transport, "_closed").await? {
            continue;
        }
        let seen = match transport.child("client_presence").await? {
            Some(presence) => {
                let profile: Value = owner.field("profile_id").await?;
                let with_report = !is_elsewhere(owner, &transport, chat).await?;
                let named = json!({"reported": with_report});
                presence
                    .call_named("read", (profile, chat, now), named)
                    .await?
            }
            None => None,
        };
        entries.push(entry(&transport, seen, id.as_str().map(str::to_owned)).await?);
    }
    Ok(entries)
}

async fn active_clients(owner: &Live<'_>) -> Step<Vec<Value>> {
    let mut owners = owners(owner).await?;
    if owners.is_empty() {
        owners.push(owner.part("").await?);
    }
    let now = now(owner).await?;
    let mut known = HashSet::new();
    let mut entries = Vec::new();
    for owner in owners {
        if is_true_field(&owner, "retired").await? {
            continue;
        }
        let Some(events) = owner.child("events").await? else {
            continue;
        };
        let ids = owner.other("builtins:list").part_of("", [&events]).await?;
        let ids: Vec<Value> = ids.field("").await?;
        for id in ids {
            let Some(transport) = events.make("get", [&id]).await? else {
                continue;
            };
            let number: u64 = transport.function("builtins:id", [&transport]).await?;
            if is_true_field(&transport, "_closed").await? || !known.insert(number) {
                continue;
            }
            let seen = match transport.child("client_presence").await? {
                Some(presence) => presence.call("read_client", [now]).await?,
                None => None,
            };
            entries.push(entry(&transport, seen, id.as_str().map(str::to_owned)).await?);
        }
    }
    Ok(entries)
}
