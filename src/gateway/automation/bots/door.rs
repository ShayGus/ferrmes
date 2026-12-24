//! The door for messages to a bot. The queue of its chat takes each message one time, and the receipt says what became
//! of it. When nobody knows if a message ran, nobody sends it again.

use serde_json::{Value, json};

use super::{
    HELD, KEPT, is_delivery_id, is_open,
    mailbox::remember,
    outcome::{admission_at, delivery_result, titled},
    reason_of, recover,
    retry::{admit, followed, in_order, maybe_retry, read, target, write},
    shape::{Asked, is_author, must_be_same, refused},
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::{
        tools::{refusal, refusal_of, storage},
        wakes::cards::category,
    },
    busy::made,
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_word, members},
    },
    turn::tools::{attributes, inside},
};

const DELIVER: &str = "gateway.session_bot:_deliver";
const SETTLE: &str = "gateway.session_bot:_settle";
const HELD_BY: &str = "gateway.session_bot:_held_by_another_writer";
/// The most letters in a message of a bot, and in the report of a timed job.
const LETTERS: [usize; 2] = [16_200, 1024 * 1024];
/// These refusals speak of the gateway and not of the message, so its sender may send it again.
const PASSING: [&str; 9] = [
    "queue_full",
    "runtime_draining",
    "runtime_retired",
    "stale_epoch",
    "stale_generation",
    "storage_unavailable",
    HELD,
    "session_busy",
    "not_found",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_bot:_home", |call, profile: Value| async {
        home_of(
            &Live::argument(call, "authority"),
            &Live::argument(call, "actor"),
            &profile,
        )
        .await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_delivery_params",
        |call, params: Dictionary| async {
            let request = Request::read(
                &Live::argument(call, "authority"),
                &Live::argument(call, "actor"),
                &params,
            )
            .await?;
            let Asked {
                message,
                author,
                category,
            } = request.asked;
            Ok(Tuple {
                items: (request.home, request.key, message, author, category),
            })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:deliver",
        |call, params: Dictionary| async {
            let link = Live::argument(call, "connection");
            let owner = link.part("authority").await?;
            owner.make("_require_admission_open", ()).await?;
            let mut answer: Dictionary = tracked(&owner, DELIVER, &link, &params).await?;
            let find = "gateway.session_bot_state:bot_chat_state";
            let state: Value = owner
                .function(find, (&owner, answer.value("session_id")))
                .await?;
            answer.put("target_state", state);
            Ok(answer)
        }
    )
    .keeps(KEPT),
    flow!(DELIVER, |call, params: Dictionary| async {
        deliver(&Live::argument(call, "connection"), &params).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:settle",
        |call, params: Dictionary| async {
            let link = Live::argument(call, "connection");
            let owner = link.part("authority").await?;
            must_serve(&owner).await?;
            owner.make("_require_admission_open", ()).await?;
            tracked::<Dictionary>(&owner, SETTLE, &link, &params).await
        }
    )
    .keeps(KEPT),
    flow!(SETTLE, |call, params: Dictionary| async {
        settle(&Live::argument(call, "connection"), &params).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_receipt_answer",
        |call,
         home: Value,
         record: Option<Dictionary>,
         identity: Tuple<(Value, Value, Value)>,
         retry_path: Value| async {
            let (message, author, category) = identity.items;
            let asked = Asked {
                message,
                author,
                category,
            };
            let link = Door {
                owner: Live::argument(call, "authority"),
                actor: Live::argument(call, "actor"),
                home,
            };
            link.answer(record, &asked, !retry_path.is_null()).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_pin_conflict",
        |call, pinned: Value| async {
            pin_conflict(
                &Live::argument(call, "authority"),
                &Live::argument(call, "ref"),
                &Live::argument(call, "live"),
                &Live::argument(call, "entry"),
                &pinned,
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_not_sent_record",
        |call, home: Value, key: Value, message: Value, author: Value, category: Value| async {
            let door = Door {
                owner: Live::argument(call, "authority"),
                actor: Live::argument(call, "actor"),
                home,
            };
            let asked = Asked {
                message,
                author,
                category,
            };
            door.not_sent(&key, &asked).await
        }
    )
    .keeps(KEPT),
    flow!(HELD_BY, |call, home: Value, key: Value| async {
        held_by(&Live::argument(call, "exc"), &home, &key).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_admit",
        |call,
         home: Value,
         key: Value,
         message: Value,
         author: Value,
         legacy: Option<Dictionary>,
         notification_category: Value| async {
            let door = Door {
                owner: Live::argument(call, "authority"),
                actor: Live::argument(call, "actor"),
                home,
            };
            let chat = (
                Live::argument(call, "ref"),
                Live::argument(call, "live"),
                Live::argument(call, "entry"),
            );
            let asked = Asked {
                message,
                author,
                category: notification_category,
            };
            door.admit(&key, &asked, &chat, legacy).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_publish_result",
        |call, home: Value, record: Dictionary| async {
            publish(&Live::argument(call, "authority"), &home, record).await
        }
    )
    .keeps(KEPT),
];

/// Waits for the work in a task of its own. The work also ends when its caller goes away.
pub(super) async fn tracked<T: serde::de::DeserializeOwned>(
    owner: &Live<'_>,
    work: &str,
    link: &Live<'_>,
    params: &Dictionary,
) -> Done<T> {
    let track = owner.other("gateway.session_runtime_workers:track_mutation");
    let task = track
        .later("", (owner, made(work, &(link, params))))
        .await?;
    owner.function("asyncio:shield", [must(task)?]).await
}

/// The receipts belong to the next gateway of the profile when this one ends.
pub(super) async fn must_serve(owner: &Live<'_>) -> Done<()> {
    let must = "gateway.session_authorities:require_serving";
    owner.other(must).make("", [owner]).await.map(drop)
}

/// The home of the profile, when the sender names this profile and may write to it.
pub(super) async fn home_of(owner: &Live<'_>, actor: &Live<'_>, profile: &Value) -> Done<Value> {
    let store = storage(owner).await?;
    let home: Value = store.field("scope.profile_dir").await?;
    let find = "gateway.session_authorities:served_profile_name";
    let name: String = owner.function(find, [&home]).await?;
    let handle = if name == "default" {
        let root = made("bots.roster_probe:_hermes_root", &[&home]);
        let find = "bots.roster_probe:_roster";
        let all: Vec<Tuple<(String, Value)>> = owner.function(find, [root]).await?;
        let names: Vec<_> = all.into_iter().map(|row| row.items.0).collect();
        let find = "bots.roster_probe:_handle";
        owner.function(find, (&name, names)).await?
    } else {
        name.clone()
    };
    let own: Value = owner.field("profile_id").await?;
    if actor.field::<Value>("profile_id").await? != own || (*profile != name && *profile != handle)
    {
        return Err(refusal("profile_mismatch"));
    }
    if !may(actor, "session:submit").await? {
        return Err(refusal("permission_denied"));
    }
    Ok(home)
}

/// Whether somebody has this right.
pub(in crate::gateway::automation) async fn may(actor: &Live<'_>, right: &str) -> Done<bool> {
    actor.says("capabilities.__contains__", [right]).await
}

/// One request to deliver a message, or to end a delivery that nobody took.
struct Request {
    home: Value,
    key: String,
    asked: Asked,
}

impl Request {
    async fn read(owner: &Live<'_>, actor: &Live<'_>, params: &Dictionary) -> Done<Self> {
        let home = home_of(owner, actor, &params.value("profile")).await?;
        let invalid = || refusal("invalid_params");
        let known = [
            "id",
            "profile",
            "message",
            "session_id",
            "author",
            "notification_category",
        ];
        let is_known = |key: &Value| key.as_str().is_some_and(|key| known.contains(&key));
        if !params.0.iter().all(|(key, _)| is_known(key)) {
            return Err(invalid());
        }
        let category = category(params)?;
        let category = category.named("notification_category").cloned();
        let key = key_of(params)?;
        let message = params.value("message");
        let author = params.value("author");
        let limit = LETTERS[usize::from(author.is_null())];
        let is_right = |text: &str| !strip(text).is_empty() && text.chars().count() <= limit;
        if !message.as_str().is_some_and(is_right) {
            return Err(invalid());
        }
        let parse = "agent.turn_author:parse_turn_author";
        let parsed: Value = owner.function(parse, [&author]).await?;
        if !author.is_null() && (!is_author(&author) || parsed.is_null()) {
            return Err(invalid());
        }
        let asked = Asked {
            message,
            author: parsed,
            category: category.unwrap_or_else(|| "result".into()),
        };
        Ok(Self { home, key, asked })
    }
}

/// The id of the delivery that a request names.
pub(super) fn key_of(params: &Dictionary) -> Done<String> {
    checked_id(&params.value("id"))
}

/// `gateway.session_bot:_delivery_id` of Hermes.
pub(super) fn checked_id(id: &Value) -> Done<String> {
    let id = id.as_str().filter(|id| is_delivery_id(id));
    id.map(str::to_owned).ok_or_else(|| {
        let line = "delivery id must be 32 to 64 lowercase hex characters";
        let error = HermesError::new("builtins:ValueError", line);
        refusal("invalid_params").because(&error)
    })
}

/// The chat for bots: its name, its state in this gateway, and its entry in the list of chats.
type Chat<'a> = (Live<'a>, Live<'a>, Live<'a>);

/// Who sends a message, and the profile that gets it.
pub(super) struct Door<'a> {
    pub(super) owner: Live<'a>,
    pub(super) actor: Live<'a>,
    pub(super) home: Value,
}

impl Door<'_> {
    /// The answer that a receipt gives already.
    async fn answer(
        &self,
        record: Option<Dictionary>,
        asked: &Asked,
        may_retry: bool,
    ) -> Done<Option<Dictionary>> {
        let (owner, home) = (&self.owner, &self.home);
        let Some(mut record) = record else {
            return Ok(None);
        };
        let is_admitted = record.some("admission_id").is_some();
        if !is_admitted && record.value("refused") != true {
            return Ok(None);
        }
        must_be_same(&record, &self.actor, asked).await?;
        if !is_admitted {
            return refused(&record).map(Some);
        }
        let profile = inside(owner, "profile_id");
        let near = made(
            "gateway.session_contract:SessionRef",
            &(profile, record.value("session_id")),
        );
        owner
            .make("authorize", (&self.actor, near, "session:submit"))
            .await?;
        if may_retry {
            maybe_retry(owner, home, &mut record).await?;
        }
        publish(owner, home, record).await.map(Some)
    }

    /// The last receipt of a message that nobody took, and that nobody shall send again.
    async fn not_sent(&self, key: &Value, asked: &Asked) -> Done<Dictionary> {
        let store = storage(&self.owner).await?;
        let named = json!({"request_id": format!("bot:{}", str_of(key))});
        let rows = store.part_of_named("admissions.match", (), named).await?;
        let is_admitted = rows.length().await? > 0;
        let Some(row) = titled(&store).await?.filter(|_| !is_admitted) else {
            return Err(refusal("unknown_execution"));
        };
        let mut record = Dictionary::default();
        let rows = [
            ("delivery_id", key.clone()),
            ("profile_home", text_of(&self.home).into()),
            ("session_id", tip_of(&store, &row).await?),
            ("principal_id", self.actor.field("subject").await?),
            ("message", asked.message.clone()),
            ("status", "failed".into()),
            ("refused", true.into()),
            ("reply", "".into()),
            (
                "error",
                "Settled as not sent after a session-writer refusal".into(),
            ),
            ("reason", HELD.into()),
        ];
        for (key, value) in rows {
            record.put(key, value);
        }
        asked.add_to(&mut record)?;
        Ok(record)
    }

    /// Writes a pin, gives the message to the queue, and writes what the queue said. The pin stays when the gateway
    /// ends between both, and it says that nobody knows more.
    pub(super) async fn admit(
        &self,
        key: &Value,
        asked: &Asked,
        chat: &Chat<'_>,
        legacy: Option<Dictionary>,
    ) -> Done<Option<Dictionary>> {
        let (owner, home) = (&self.owner, &self.home);
        let (near, live, entry) = chat;
        let name = format!("bot:{}", str_of(key));
        let is_legacy = legacy.is_some();
        let mut record = legacy.unwrap_or_default();
        let expect = record.value("status");
        let id: Value = near.field("session_id").await?;
        let rows = [
            ("delivery_id", key.clone()),
            ("profile_home", text_of(home).into()),
            ("session_id", id.clone()),
            ("principal_id", self.actor.field("subject").await?),
            ("message", asked.message.clone()),
            ("status", "ambiguous".into()),
        ];
        for (key, value) in rows {
            record.put(key, value);
        }
        asked.add_to(&mut record)?;
        let event = event_of(live, entry, &record, &asked.author, &name).await?;
        if may(&self.actor, "session:operator").await? {
            record.put("operator", true);
        }
        // Another program can have cancelled or taken an old ticket since the scan.
        if !write(owner, home, &record, json!({"expect": expect})).await? {
            return if is_legacy {
                Ok(None)
            } else {
                Err(refusal("admission_conflict"))
            };
        }
        let admission = match admit(owner, live, &event, &name).await {
            Err(error) => {
                self.withdraw(key, &id, is_legacy, &error).await?;
                return Err(error);
            }
            done => done?,
        };
        record.put("status", "canonical");
        record.put("admission_id", admission);
        let mut record = followed(owner, home, record).await?;
        if !is_open(&record) {
            maybe_retry(owner, home, &mut record).await?;
        }
        publish(owner, home, record).await.map(Some)
    }

    /// Takes back the pin of a message that the queue refused. When the refusal speaks of the message, the pin becomes
    /// the last receipt.
    async fn withdraw(
        &self,
        key: &Value,
        chat: &Value,
        is_legacy: bool,
        error: &HermesError,
    ) -> Done<()> {
        let owner = &self.owner;
        let Some(reason) = reason_of(owner, error).await? else {
            return Ok(());
        };
        let name = format!("bot:{}", str_of(key));
        if admission_at(owner, chat, &name.into()).await?.is_some() {
            return Ok(());
        }
        let step = if PASSING.contains(&&*reason) {
            if is_legacy {
                return Ok(());
            }
            "gateway.session_bot:withdraw_pin"
        } else {
            let key = str_of(key);
            tracing::info!("Bot Chat delivery {key} refused ({reason})");
            "gateway.session_bot:refuse_pin"
        };
        let step = owner.other(step);
        step.make("", (&self.home, key)).await.map(drop)
    }
}

impl Asked {
    /// Writes the author and the kind of the message into a receipt.
    fn add_to(&self, record: &mut Dictionary) -> Done<()> {
        let mut kind = Dictionary::default();
        kind.put("notification_category", self.category.clone());
        record.update(category(&kind)?);
        if !self.author.is_null() {
            record.put("author", self.author.clone());
        }
        Ok(())
    }
}

/// The text of a path.
pub(in crate::gateway::automation) fn text_of(path: &Value) -> String {
    str_of(path.get("$path").unwrap_or(path))
}

/// The last part of a conversation that became shorter, and got a new name each time.
pub(super) async fn tip_of(store: &Live<'_>, row: &Live<'_>) -> Done<Value> {
    let id: Value = row.field("session_id").await?;
    tip_of_id(store, &id).await
}

pub(super) async fn tip_of_id(store: &Live<'_>, id: &Value) -> Done<Value> {
    let find = store.other("gateway.session_bot:bot_chat_target");
    find.part_of("", (store, id)).await?.field("tip").await
}

/// The message as an event of the chat. It names the conversation that it is for.
pub(super) async fn event_of<'a>(
    live: &Live<'a>,
    entry: &Live<'_>,
    record: &Dictionary,
    author: &Value,
    name: &str,
) -> Done<Live<'a>> {
    let mut metadata = Dictionary::default();
    metadata.put("gateway_session_key", live.field::<Value>("route").await?);
    metadata.put(
        "gateway_session_id",
        entry.field::<Value>("session_id").await?,
    );
    metadata.update(category(record)?);
    if !author.is_null() {
        metadata.put("turn_author", author.clone());
    }
    let named = json!({
        "text": record.value("message"),
        "source": inside(live, "source"),
        "internal": true,
        "message_id": name,
        "metadata": metadata,
    });
    let new = live.other("gateway.session_bot:MessageEvent");
    new.part_of_named("", (), named).await
}

/// Writes the receipt, and answers with the same words.
async fn publish(owner: &Live<'_>, home: &Value, record: Dictionary) -> Done<Dictionary> {
    let answer = delivery_result(owner, &record).await?;
    let mut record = record;
    record.update(answer.clone());
    write(owner, home, &record, json!({})).await?;
    remember(owner, home, &record).await?;
    Ok(answer)
}

async fn deliver(link: &Live<'_>, params: &Dictionary) -> Done<Option<Dictionary>> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    let request = Request::read(&owner, &actor, params).await?;
    let Request { home, key, asked } = request;
    let key = Value::from(key);
    owner.make("_require_admission_open", ()).await?;
    let door = Door { owner, actor, home };
    let owner = &door.owner;
    let work = async {
        let (_, record) = read(owner, &door.home, &key).await?;
        let answer = door.answer(record, &asked, true).await?;
        if answer.is_some() {
            return Ok(answer);
        }
        let done = async {
            recover::migrate(&door).await?;
            let (_, record) = read(owner, &door.home, &key).await?;
            let is_there = record.is_some();
            let answer = door.answer(record, &asked, true).await?;
            if answer.is_some() {
                return Ok(answer);
            }
            if is_there {
                return Err(refusal("unknown_execution"));
            }
            let store = storage(owner).await?;
            let holder = titled(&store).await?;
            let chat = target(owner, &door.actor).await?;
            let now: Value = chat.2.field("session_id").await?;
            let pinned = params.named("session_id").unwrap_or(&now);
            if *pinned != now {
                let find = owner.other("gateway.session_bot:_moved_aside_by_this_door");
                if !find.says("", (owner, holder, pinned)).await? {
                    let (near, live, entry) = &chat;
                    return Err(pin_conflict(owner, near, live, entry, pinned).await?);
                }
            }
            door.admit(&key, &asked, &chat, None).await
        };
        let done: Done<_> = done.await;
        match done {
            Err(error) if reason_of(owner, &error).await?.is_some() => {
                let find = owner.other(HELD_BY);
                let held: Option<HermesError> = find.call("", (&door.home, &key, &error)).await?;
                Err(held.unwrap_or(error))
            }
            done => done,
        }
    };
    in_order(owner, work).await
}

/// Ends a delivery that nobody took, or says what became of it. After this, nobody can deliver this id any more.
async fn settle(link: &Live<'_>, params: &Dictionary) -> Done<Dictionary> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    let Request { home, key, asked } = Request::read(&owner, &actor, params).await?;
    let door = Door { owner, actor, home };
    let owner = &door.owner;
    let work = async {
        let key = Value::from(key);
        let record = if let Some(record) = read(owner, &door.home, &key).await?.1 {
            record
        } else {
            let record = door.not_sent(&key, &asked).await?;
            write(owner, &door.home, &record, json!({})).await?;
            let id = str_of(&key);
            tracing::info!("Bot Chat delivery {id} settled as not sent ({HELD})");
            record
        };
        must_be_same(&record, &door.actor, &asked).await?;
        let answer = door.answer(Some(record), &asked, false).await?;
        answer.ok_or_else(|| refusal("unknown_execution"))
    };
    in_order(owner, work).await
}

/// The refusal for a sender that names another conversation than the one that the chat has now. When that one ended,
/// the refusal says how.
async fn pin_conflict(
    owner: &Live<'_>,
    near: &Live<'_>,
    live: &Live<'_>,
    entry: &Live<'_>,
    pinned: &Value,
) -> Done<HermesError> {
    let conflict = refusal("admission_conflict");
    let platform: Value = live.field("source.platform").await?;
    if !pinned.is_string() || !is_word(&platform, "local") {
        return Ok(conflict);
    }
    let store = storage(owner).await?;
    let id: Value = near.field("session_id").await?;
    let binding = store.part_of("bindings.receipt", [&id]).await?;
    let [own, parts] = attributes(&binding, ["session_id", "lineage"]).await?;
    if own != id || !members(&parts).is_some_and(|parts| parts.contains(pinned)) {
        return Ok(conflict);
    }
    let now: Value = store.call("bindings.validate_lineage", [&binding]).await?;
    if now != entry.field::<Value>("session_id").await? {
        return Ok(conflict);
    }
    let Some(old) = store.make("sessions.get", [pinned]).await? else {
        return Ok(conflict);
    };
    let [ended, why] = attributes(&old, ["ended_at", "end_reason"]).await?;
    if ended.is_null() {
        return Ok(conflict);
    }
    let detail = if is_word(&why, "session_reset") {
        "session_reset"
    } else {
        "session_ended"
    };
    let error = refusal_of("admission_conflict", Some("session_id"));
    Ok(error.with("detail", detail))
}

/// The refusal for a chat that another program writes in now. Nobody took the message yet, and `admitted` tells it to
/// the sender. Another refusal gives nothing.
async fn held_by(error: &Live<'_>, home: &Value, key: &Value) -> Done<Option<HermesError>> {
    let [reason, field, holder] = attributes(error, ["reason", "field", "holder"]).await?;
    if reason != HELD || read(error, home, key).await?.1.is_some() {
        return Ok(None);
    }
    let held = if field == "session_registry" {
        let line = "the active-session registry is unreadable; nothing was admitted yet";
        refusal_of(HELD, Some("session_registry")).with("detail", line)
    } else {
        let line = "another session writer holds the Bot Chat; nothing was admitted yet";
        let holder = Dictionary::or_empty(Some(&holder));
        held_error(line, holder.into())
    };
    Ok(Some(held.with("admitted", false)))
}

/// Another program holds the chat, and `holder` says which one.
pub(super) fn held_error(line: &str, holder: Value) -> HermesError {
    let class = "gateway.session_local_migration:WriterHeldRefusal";
    HermesError::new(class, HELD)
        .with("reason", HELD)
        .with("field", "session_writer")
        .with("detail", line)
        .with("holder", holder)
}
