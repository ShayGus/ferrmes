//! A card that a plugin puts into a private chat. Only a person reads it: the model gets one line that a card is there,
//! without the words of the plugin.

use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::{
    Result,
    objects::{quoted, shown},
    plugin_messages::refusal,
    python_text::{is_blank, len},
    values::is_true,
};
use crate::gateway::{
    pattern::Pattern,
    python::{json_dumps_compact, write_json_line},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

const MOST_LETTERS: usize = 2000;
const MOST_ATTRS: usize = 16;
const MOST_ATTR_LETTERS: usize = 2048;
const OTHER_CARD: &str = "admission_conflict";
const REFUSED: &str = "persistence.core.errors:AuthorityRefusal";

static CARD: Pattern = Pattern::new(r"[A-Za-z0-9_-]{1,64}", "");
static PLUGIN: Pattern = Pattern::new(r"[A-Za-z0-9][A-Za-z0-9._/@:-]{0,127}", "");
static NAME: Pattern = Pattern::new(r"[a-z][a-z0-9-]{0,63}", "");
static ATTR: Pattern = Pattern::new(r"[a-z][A-Za-z0-9_-]{0,63}", "");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.plugin_cards:_directive",
        &[],
        |_call, raw: Value| { json!(directive(&raw)) }
    ),
    plain!(
        "gateway.plugin_cards:card_descriptor",
        &[],
        |_call, raw: Value| json!(saved_part(&raw))
    ),
    plain!(
        "gateway.plugin_cards:validate",
        &[],
        |_call, card: Value, plugin_id: Value| json!(match checked(&card, &plugin_id) {
            Ok(card) => Tuple {
                items: (Some(card), None)
            },
            Err(problem) => Tuple {
                items: (None, Some(problem))
            },
        })
    ),
    plain!(
        "gateway.plugin_cards:model_line",
        &[],
        |_call, plugin_id: String, card_id: String| {
            let name = json_dumps_compact(&[&plugin_id, &card_id]).ok()?;
            let mark = base16ct::lower::encode_string(&Sha256::digest(name));
            format!("[{plugin_id} posted a card {}]", &mark[..16])
        }
    ),
    plain!(
        "gateway.plugin_cards:legacy_model_line",
        &[],
        |_call, plugin_id: String, card_id: String| {
            format!("[{plugin_id} posted a card {card_id}]")
        }
    ),
    flow!(
        "gateway.plugin_cards:_rate_window",
        &[],
        |call, plugin_id: String, session_key: String| async {
            let all = Live::name(call, "gateway.plugin_cards:_recent");
            let new = all.other("collections:deque").part_of("", ()).await?;
            let name = Tuple {
                items: (plugin_id, session_key),
            };
            let times = all.part_of("setdefault", (name, new)).await?;
            let limit = all.other("gateway.plugin_cards:RATE_LIMIT");
            let limit: Tuple<(usize, f64)> = limit.field("").await?;
            let now: f64 = all.function("time:monotonic", ()).await?;
            while times.is_true().await? {
                if now - times.value::<f64>(0).await? <= limit.items.1 {
                    break;
                }
                times.run("popleft", ()).await?;
            }
            Ok(times)
        }
    ),
    flow!(
        "gateway.plugin_cards:_posting_lock",
        &[],
        |call, plugin_id: String, session_key: String| async {
            let all = Live::name(call, "gateway.plugin_cards:_posting");
            let name = Tuple {
                items: (plugin_id, session_key),
            };
            if let Some(lock) = all.make("get", [&name]).await? {
                return Ok(lock);
            }
            let lock = all.other("asyncio:Lock").part_of("", ()).await?;
            all.run("__setitem__", (name, &lock)).await?;
            Ok(lock)
        }
    ),
    flow!("gateway.plugin_cards:_resolve", &[], |call| async {
        let nothing = Value::Null;
        Ok(match place(&Live::argument(call, "runner")).await? {
            Ok(place) => json!(Tuple {
                items: (place.source, place.session, place.entry, ()),
            }),
            Err(problem) => json!(Tuple {
                items: (&nothing, &nothing, &nothing, problem),
            }),
        })
    }),
    flow!("gateway.plugin_cards:_admit", &[], |call| async {
        let runner = Live::argument(call, "runner");
        let given = |name: &str| runner.given(name);
        let kind = runner.other("gateway.plugin_cards:PRODUCER");
        let args = (
            &runner,
            given("adapter"),
            given("source"),
            given("text"),
            kind,
        );
        let args = (args.0, args.1, args.2, args.3, args.4, given("metadata"));
        let about = json!({"request_id": given("request_id"), "replay": given("replay")});
        let admit = runner.other("gateway.session_automation:admit_route_wake");
        let work = admit.call_named::<Value>("", args, about);
        let place = [given("source"), given("plugin_home")];
        runner.within("_plugin_injection_scope", place, work).await
    }),
    flow!(
        "gateway.plugin_cards:post",
        &[],
        |call, card: Value, plugin_id: String| async {
            post(&Live::argument(call, "runner"), &card, &plugin_id).await
        }
    ),
];

/// A `dict` with only these names in it.
fn only<'v>(value: &'v Value, names: &[&str]) -> Option<&'v Map<String, Value>> {
    let map = value.as_object()?;
    let is_good = map.keys().all(|name| names.contains(&name.as_str()));
    is_good.then_some(map)
}

/// How the desktop app shows the card.
fn directive(raw: &Value) -> Option<Value> {
    let raw = only(raw, &["name", "attrs"])?;
    let name = raw.get("name")?.as_str()?;
    let empty = json!({});
    let attrs = raw.get("attrs").unwrap_or(&empty).as_object()?;
    let is_good = |(name, value): (&String, &Value)| ATTR.fits(name).is_some() && value.is_string();
    let mut text = Vec::new();
    write_json_line(&mut text, attrs).ok()?;
    let size = len(std::str::from_utf8(&text).ok()?);
    let is_good = NAME.fits(name).is_some()
        && attrs.len() <= MOST_ATTRS
        && attrs.iter().all(is_good)
        && size <= MOST_ATTR_LETTERS;
    is_good.then(|| json!({"name": name, "attrs": attrs}))
}

/// The part of a card that goes into the saved chat beside its text.
fn saved_part(raw: &Value) -> Option<Map<String, Value>> {
    let raw = only(raw, &["plugin_id", "card_id", "directive"])?;
    let plugin = raw
        .get("plugin_id")?
        .as_str()
        .filter(|plugin| PLUGIN.fits(plugin).is_some())?;
    let card = raw
        .get("card_id")?
        .as_str()
        .filter(|card| CARD.fits(card).is_some())?;
    let mut part = Map::new();
    part.insert("plugin_id".to_owned(), plugin.into());
    part.insert("card_id".to_owned(), card.into());
    if let Some(form) = raw.get("directive").filter(|form| !form.is_null()) {
        part.insert("directive".to_owned(), directive(form)?);
    }
    Some(part)
}

/// The card in order, or what is wrong with it.
fn checked(card: &Value, plugin: &Value) -> Result<Map<String, Value>, String> {
    let Some(card) = only(card, &["id", "text", "directive"]) else {
        return Err("a card is a mapping of text, directive and id".to_owned());
    };
    let text = card.get("text").and_then(Value::as_str);
    let text = text.filter(|text| !is_blank(text) && len(text) <= MOST_LETTERS);
    let Some(text) = text else {
        return Err(format!("text must be 1 to {MOST_LETTERS} characters"));
    };
    let new = || Uuid::new_v4().simple().to_string()[..16].into();
    let id = card
        .get("id")
        .filter(|id| is_true(id))
        .cloned()
        .unwrap_or_else(new);
    let part = json!({
        "plugin_id": plugin, "card_id": id, "directive": card.get("directive"),
    });
    let mut part = saved_part(&part).ok_or("id or directive is malformed")?;
    part.insert("text".to_owned(), text.into());
    Ok(part)
}

/// The chat of a card.
struct Place<'a> {
    source: Live<'a>,
    session: Value,
    entry: Live<'a>,
}

/// The private chat that the plugin names, if it is a chat of its own profile.
async fn place<'a>(runner: &Live<'a>) -> Result<Result<Place<'a>, Value>> {
    let no_chat = |detail: &str| Ok(Err(refusal("no_conversation", detail)));
    let owner = json!({
        "plugin_home": runner.given("plugin_home"), "plugin_id": runner.given("plugin_id"),
    });
    let mut session: Value = runner.given("session_key").field("").await?;
    if let Some(origin) = runner.given("origin").child("").await? {
        let source = "_plugin_origin_source";
        let Some(source) = runner.make_named(source, [origin], owner.clone()).await? else {
            return no_chat("the origin is not a chat of this plugin's profile");
        };
        session = runner.call("_session_key_for_source", [source]).await?;
    }
    let mut entry = None;
    if is_true(&session) {
        entry = runner
            .make("session_store.lookup_by_session_key", [&session])
            .await?;
    }
    let is_known = match &entry {
        Some(entry) => entry.child("origin").await?.is_some(),
        None => false,
    };
    let Some(entry) = entry.filter(|_| is_known) else {
        let session = quoted(runner, &session).await?;
        return no_chat(&format!("session {session} is not known to this gateway"));
    };
    let source = runner.part_of("_restored_source", [&entry]).await?;
    let copy = runner.other("gateway.session_identity:replace_source");
    let source = copy.part_of("", [source]).await?;
    let app: Value = source.field("platform.value").await?;
    if app == "local" {
        let live = "_plugin_local_session";
        let live = runner.make_named(live, (source, &session), owner).await?;
        let Some(live) = live else {
            return no_chat("the local session is not live in this plugin's profile");
        };
        let source = live.part("source").await?;
        return Ok(Ok(Place {
            source,
            session,
            entry,
        }));
    }
    let is_own = "_plugin_messaging_session_owned";
    if !is_true(&runner.call_named(is_own, [&session], owner).await?) {
        return no_chat("the session belongs to another profile");
    }
    if source.field::<Value>("chat_type").await? != "dm" {
        return Ok(Err(refusal(
            "group_not_allowed",
            "cards go to private chats only",
        )));
    }
    Ok(Ok(Place {
        source,
        session,
        entry,
    }))
}

async fn post(runner: &Live<'_>, card: &Value, plugin: &str) -> Result<Value> {
    let mut card = match checked(card, &plugin.into()) {
        Ok(card) => card,
        Err(problem) => return Ok(refusal("invalid_card", &problem)),
    };
    let home = runner.given("plugin_home");
    let about = json!({
        "session_key": runner.given("session_key"), "origin": runner.given("origin"),
        "plugin_home": home, "plugin_id": plugin,
    });
    let find = runner.other("gateway.plugin_cards:_resolve");
    let threads = runner.other("asyncio:to_thread");
    let found = threads.part_of_named("", (find, runner), about).await?;
    let problem: Value = found.value(3).await?;
    if !problem.is_null() {
        return Ok(problem);
    }
    let (Some(source), Some(entry)) = (found.item(0).await?, found.item(2).await?) else {
        return Ok(refusal("no_conversation", ""));
    };
    let session: Value = found.value(1).await?;
    let owner = match home.child("").await? {
        Some(home) => {
            let owner = "gateway.session_authorities:authority_for_home";
            runner.made_by(owner, (runner, home)).await?
        }
        None => None,
    };
    let Some(owner) = owner else {
        let detail = "no session authority serves this plugin's profile";
        return Ok(refusal("no_conversation", detail));
    };
    let text = card.shift_remove("text");
    let id = card
        .get("card_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let is_local = source.field::<Value>("platform.value").await? == "local";
    let adapter = if is_local {
        "_adapter_for_source"
    } else {
        "_delivery_adapter_for"
    };
    let post = Post {
        runner,
        adapter: runner.make(adapter, [&source]).await?,
        source,
        entry,
        owner,
        plugin,
        id,
        session,
        metadata: json!({
            "display_kind": "plugin_card", "display_text": text, "plugin_card": card,
        }),
    };
    let lock = "gateway.plugin_cards:_posting_lock";
    let lock = runner
        .other(lock)
        .part_of("", (plugin, &post.session))
        .await?;
    let status = match lock.hold("", post.send()).await? {
        Ok(status) => status,
        Err(problem) => return Ok(problem),
    };
    let (session, id) = (shown(&post.session), post.id);
    tracing::info!("plugin_card plugin={plugin} session={session} card={id} {status}");
    Ok(json!({"ok": true, "card_id": id, "status": status}))
}

struct Post<'c, 'a> {
    runner: &'c Live<'a>,
    source: Live<'a>,
    entry: Live<'a>,
    owner: Live<'a>,
    adapter: Option<Live<'a>>,
    plugin: &'c str,
    id: String,
    session: Value,
    metadata: Value,
}

impl Post<'_, '_> {
    /// The word whether the card is new, or why it cannot go.
    async fn send(&self) -> Result<Result<&'static str, Value>> {
        let runner = self.runner;
        let times = "gateway.plugin_cards:_rate_window";
        let times = runner
            .other(times)
            .part_of("", (self.plugin, &self.session))
            .await?;
        let limit = runner.other("gateway.plugin_cards:RATE_LIMIT");
        let Tuple {
            items: (most, seconds),
        }: Tuple<(usize, f64)> = limit.field("").await?;
        // The same card again is not a new one, so it can go on.
        if times.length().await? >= most && !self.is_known().await? {
            let detail = format!("more than {most} cards in {seconds:.0}s for this session");
            return Ok(Err(refusal("rate_limited", &detail)));
        }
        let mut sent = self.admit("model_line", json!({})).await;
        if sent.as_ref().is_err_and(is_not_the_same) {
            // A card from an older Hermes has another line. This finds it, and never adds a new card.
            sent = self
                .admit("legacy_model_line", json!({"existing_only": true}))
                .await;
        }
        let (is_there, is_new) = match sent {
            Err(error) if is_not_the_same(&error) => {
                let id = quoted(runner, &self.id).await?;
                let detail = format!("card {id} was posted with different content");
                return Ok(Err(refusal("card_conflict", &detail)));
            }
            Err(error) if error.is(REFUSED) => {
                let (plugin, session) = (self.plugin, shown(&self.session));
                let reason = shown(error.field("reason"));
                tracing::warn!("plugin_card plugin={plugin} session={session} refused: {reason}");
                return Ok(Err(refusal("refused", &reason)));
            }
            sent => sent?,
        };
        if !is_there {
            let detail = "the conversation has no committed turn to post into yet";
            return Ok(Err(refusal("no_conversation", detail)));
        }
        if is_new {
            let now: f64 = runner.function("time:monotonic", ()).await?;
            times.run("append", [now]).await?;
        }
        Ok(Ok(if is_new { "queued" } else { "duplicate" }))
    }

    fn name(&self) -> String {
        format!("{}:{}", self.plugin, self.id)
    }

    /// Whether this card is already in the chat.
    async fn is_known(&self) -> Result<bool> {
        let name = ("plugin-card", &self.session, self.name());
        let name = json_dumps_compact(&name).unwrap_or_default();
        let store = "gateway.session_persistence:authority_persistence";
        let store = self.runner.other(store).part_of("", [&self.owner]).await?;
        let find = store.part("admissions.find").await?;
        let session: Value = self.entry.field("session_id").await?;
        let session: Value = self.owner.call("logical_owner", [session]).await?;
        let about = json!({
            "principal_id": format!("automation:{}", shown(&self.session)),
            "session_id": session, "request_id": name,
        });
        let threads = self.runner.other("asyncio:to_thread");
        Ok(threads.make_named("", [find], about).await?.is_some())
    }

    /// Puts the card into the queue of the chat. Whether it is there, and whether it is new.
    async fn admit(&self, line: &str, about: Value) -> Result<(bool, bool)> {
        let runner = self.runner;
        let outcome = runner.other("gateway.session_automation:AdmissionReplay");
        let outcome = outcome.part_of_named("", (), about).await?;
        let line = format!("gateway.plugin_cards:{line}");
        let line: String = runner.function(&line, (self.plugin, &self.id)).await?;
        let args = (
            runner,
            &self.adapter,
            &self.source,
            runner.given("plugin_home"),
        );
        let args = (args.0, args.1, args.2, args.3, line, &self.metadata);
        let about = json!({"request_id": self.name(), "replay": outcome});
        let admit = runner.other("gateway.plugin_cards:_admit");
        let is_there: Value = admit.call_named("", args, about).await?;
        Ok((is_true(&is_there), outcome.is_on("created").await?))
    }
}

fn is_not_the_same(error: &HermesError) -> bool {
    error.is(REFUSED) && *error.field("reason") == OTHER_CARD
}
