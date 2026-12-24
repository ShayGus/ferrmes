//! The list of the conversations: which chat belongs to which saved conversation. It is `SessionStore` in
//! `gateway/session.py` of Hermes. The entries are objects of Python, because the agent and the commands use them too.
//!
//! The lock of the list protects only the list. All work with the database happens without it.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, except, must, things},
};
use crate::{
    python::{quoted, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple, is_true},
    },
};

const NOW: &str = "gateway.session:_now";
const ENTRY: &str = "gateway.session:SessionEntry";
const REPLACE: &str = "dataclasses:replace";

/// A function of the list. The closure gets the list and the call.
macro_rules! list {
    ($name:literal, |$store:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.session:", $name), &[], |$call| {
            let $store = Store {
                this: Live::argument(&$call, "self"),
            };
            $work.map(|done| json!(done))
        })
    };
}

/// A function that Rust gives to a function of Python.
macro_rules! inner {
    ($name:literal, |$entry:ident, $call:ident| $work:expr) => {
        Rule::flow(concat!("gateway.session:", $name), &[], |$call| {
            Box::pin(async move {
                let $entry = Live::argument(&$call, "entry");
                Some(Answer::result($work))
            })
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    list!("SessionStore._has_active_processes_safe", |store, call| {
        let context: String = call.get("context")?;
        store.is_at_work(&call.get("session_key")?, &context).await
    }),
    list!("SessionStore.has_any_sessions", |store, call| store
        .has_any()
        .await),
    list!("SessionStore.get_or_create_session", |store, call| {
        Box::pin(store.find_or_make(&Wish::of(&call)?)).await
    }),
    list!("SessionStore._get_or_create_session_impl", |store, call| {
        let source = store.this.given("source");
        Box::pin(store.go_on_or_make(&source, &Wish::of(&call)?)).await
    }),
    list!("SessionStore._replace_route_locked", |store, call| {
        let [key, id, fields]: [Value; 3] = [
            call.get("session_key")?,
            call.get("session_id")?,
            call.get("fields")?,
        ];
        let [old, now] = ["old_entry", "now"].map(|name| store.this.given(name));
        store.replace(&key, &old, &id, &now, fields).await
    }),
    list!("SessionStore.adopt_compression_child", |store, call| {
        let [key, parent, child]: [Value; 3] = [
            call.get("session_key")?,
            call.get("parent_session_id")?,
            call.get("child_session_id")?,
        ];
        store.move_to_child(&key, &parent, &child).await
    }),
    list!("SessionStore.update_session", |store, call| store
        .update(&call)
        .await),
    list!("SessionStore.get_session_metadata", |store, call| {
        let given = [call.get("session_key")?, call.get("key")?];
        store.note(given).await
    }),
    list!("SessionStore.set_session_metadata", |store, call| {
        let given = |name| Object::argument(name);
        let known = json!({"key": given("key"), "value": given("value")});
        let write = "gateway.session:SessionStore.set_session_metadata.<locals>.<lambda>";
        async {
            let write = store.this.callback(write, known, &["entry"]).await?;
            let args = (given("session_key"), write);
            store.ask("_update_entry_metadata", args).await
        }
        .await
    }),
    inner!(
        "SessionStore.set_session_metadata.<locals>.<lambda>",
        |entry, call| {
            entry
                .call::<Value>(
                    "metadata.__setitem__",
                    (Object::argument("key"), Object::argument("value")),
                )
                .await
        }
    ),
    Rule::plain(
        "gateway.session:SessionStore.switch_session.<locals>.<lambda>",
        &[],
        |call| {
            let error: Value = call.get("entry")?;
            tracing::debug!("Session DB end_session failed: {error}");
            Some(Value::Null.into())
        },
    ),
    list!("SessionStore.set_model_override", |store, call| store
        .set_model()
        .await),
    inner!(
        "SessionStore.set_model_override.<locals>._prepare",
        |entry, call| { prepare_model(&entry, &call.get("cleaned")?).await }
    ),
    inner!(
        "SessionStore.set_model_override.<locals>._publish",
        |entry, call| entry
            .set("model_override", Object::argument("cleaned"))
            .await
            .map(|()| true)
    ),
    list!("SessionStore.set_session_yolo", |store, call| {
        let given = |name| Object::argument(name);
        let known = json!({"enabled": given("enabled")});
        let write = "gateway.session:SessionStore.set_session_yolo.<locals>._apply";
        async {
            let write = store.this.callback(write, known, &["entry"]).await?;
            store
                .ask("_update_entry", (given("session_key"), write))
                .await
        }
        .await
    }),
    inner!(
        "SessionStore.set_session_yolo.<locals>._apply",
        |entry, call| {
            let new: Value = call.get("enabled")?;
            async {
                if entry.field::<Value>("yolo").await? == new {
                    return Ok(Value::Bool(false));
                }
                entry.set("yolo", new).await.map(|()| Value::Null)
            }
            .await
        }
    ),
    list!("SessionStore.get_model_override", |store, call| {
        store.model(&call.get("session_key")?).await
    }),
    list!("SessionStore.reset_session", |store, call| {
        let name: Value = call.get("display_name")?;
        store.reset(&call.get("session_key")?, name).await
    }),
    list!("SessionStore.rekey_profile_routing", |store, call| {
        let old: Option<String> = call.get("old_name")?;
        let new: Option<String> = call.get("new_name")?;
        let names = [old.unwrap_or_default(), new.unwrap_or_default()];
        store
            .rename_profile([strip(&names[0]), strip(&names[1])])
            .await
    }),
    list!("SessionStore.purge_profile_routing", |store, call| {
        let name: Option<String> = call.get("profile")?;
        store.forget_profile(strip(&name.unwrap_or_default())).await
    }),
    list!("SessionStore.remove_by_session_id", |store, call| {
        store.forget_conversation(call.get("session_id")?).await
    }),
    list!("SessionStore.release_route", |store, call| {
        let given = [call.get("session_key")?, call.get("session_id")?];
        store.release(&given).await
    }),
    list!("SessionStore.restore_route", |store, call| {
        store.restore(&call.get("expected_session_id")?).await
    }),
    list!("SessionStore.switch_session", |store, call| {
        let new: Value = call.get("target_session_id")?;
        let expected: Value = call.get("expected_session_id")?;
        let Truth(keeps_prompt) = call.get("preserve_prompt_pin")?;
        let switch = Switch {
            key: call.get("session_key")?,
            new,
            expected,
            keeps_prompt,
        };
        Box::pin(store.switch(&switch)).await
    }),
    list!("SessionStore.list_sessions", |store, call| {
        store.sorted(&call.get("active_minutes")?).await
    }),
    list!("SessionStore.lookup_by_session_id", |store, call| {
        store.find_conversation(&call.get("session_id")?).await
    }),
    list!("SessionStore.lookup_by_session_key", |store, call| {
        store.find(&call.get("session_key")?).await
    }),
    list!("SessionStore.peek_session_id", |store, call| {
        store.id_of(&call.get("session_key")?).await
    }),
    function!("gateway.session:build_session_context", &[], |call| {
        describe(&Live::argument(&call, "config")).await
    }),
];

/// What a caller wants from [`Store::find_or_make`].
struct Wish {
    must_be_new: bool,
    /// Hermes itself also writes to a chat. That does not count as the work of the person.
    is_from_person: bool,
}

impl Wish {
    fn of(call: &Call) -> Option<Self> {
        let Truth(must_be_new) = call.get("force_new")?;
        let Truth(is_from_person) = call.get("touch_activity")?;
        Some(Self {
            must_be_new,
            is_from_person,
        })
    }
}

/// What the database says about the conversation of a chat.
struct Checks {
    id: Value,
    /// Hermes can go on with a long conversation in a new one. This is the newest.
    tip: Value,
    is_ended: bool,
    reset: Value,
    tip_is_of_worker: bool,
    /// The conversation from which a worker took the chat.
    owner: Value,
}

/// What to do with the chat.
#[derive(Default)]
struct Decision<'a> {
    entry: Option<Live<'a>>,
    save: Save,
    /// The database can have a conversation of the chat that the list does not have.
    must_look: bool,
    reset: Option<Reset>,
    back: Option<Back>,
}

#[derive(Default)]
enum Save {
    #[default]
    No,
    Entry,
    All,
}

/// The conversation before the new one, and why it ended.
struct Reset {
    reason: Value,
    had_work: bool,
    old: Value,
}

/// A chat goes back from the conversation of a worker to its own.
struct Back {
    owner: Value,
    worker: Value,
}

struct Switch {
    key: Value,
    new: Value,
    /// The conversation that the chat must still have. `None` is any.
    expected: Value,
    keeps_prompt: bool,
}

struct Store<'a> {
    this: Live<'a>,
}

impl<'a> Store<'a> {
    async fn ask(&self, method: &str, args: impl Serialize) -> Done<Value> {
        self.this.call(method, args).await
    }

    async fn is(&self, method: &str, args: impl Serialize) -> Done<bool> {
        let Truth(is_so) = self.this.call(method, args).await?;
        Ok(is_so)
    }

    async fn load(&self) -> Done<()> {
        self.this.make("_ensure_loaded", ()).await.map(drop)
    }

    /// Does the work while no other thread changes the list.
    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.this.hold("_lock", work).await
    }

    /// The entry of a chat.
    async fn entry(&self, key: &Value) -> Done<Option<Live<'a>>> {
        self.this.make("_entries.get", [key]).await
    }

    async fn put(&self, key: &Value, entry: &Live<'_>) -> Done<()> {
        self.ask("_entries.__setitem__", (key, entry))
            .await
            .map(drop)
    }

    async fn now(&self) -> Done<Live<'a>> {
        must(self.this.made_by(NOW, ()).await?)
    }

    /// The whole list as it must be on the disk. The entries of `keys` are new.
    async fn picture(&self, keys: &[&Value]) -> Done<Live<'a>> {
        self.this.part_of("_routing_save_locked", keys).await
    }

    /// Writes the list to the disk, without the lock.
    async fn write(&self, picture: &Live<'_>) -> Done<()> {
        let parts = (picture.item(0).await?, picture.item(1).await?);
        self.ask("_persist_routing_data", parts).await.map(drop)
    }

    async fn drop_routes(&self, keys: &[impl Serialize]) -> Done<()> {
        self.ask("_state.drop_routes_locked", (keys,))
            .await
            .map(drop)
    }

    /// Other parts of the gateway must know that a chat has another conversation now.
    async fn announce(&self, key: &Value, entry: &Live<'_>) -> Done<()> {
        self.ask("_announce_route", (key, entry)).await.map(drop)
    }

    /// The row of a new conversation is in the database now, or it will never be.
    async fn settle(&self, id: &Value) -> Done<()> {
        self.ask("_row_settled", [id]).await.map(drop)
    }

    /// Whether programs of the conversation still run. After an error it counts as at work, and nobody ends it.
    async fn is_at_work(&self, key: &Value, context: &str) -> Done<bool> {
        let Some(find) = self.this.child("_has_active_processes_fn").await? else {
            return Ok(false);
        };
        match except(find.call("", [key]).await)? {
            Ok(Truth(is_at_work)) => Ok(is_at_work),
            Err(error) => {
                let key = text(&self.this, key).await?;
                let error = error.text();
                tracing::warn!(
                    "has_active_processes_fn raised during {context} for {key}; keeping session alive: {error}"
                );
                Ok(true)
            }
        }
    }

    /// Whether there was a conversation before this one.
    async fn has_any(&self) -> Done<bool> {
        if let Some(store) = self.this.make("_scoped_persistence", ()).await? {
            let count = store.call("sessions.count_at_least", [2]);
            if let Ok(Truth(has_any)) = except(count.await)? {
                return Ok(has_any);
            }
        }
        self.load().await?;
        let count: usize = self.locked(self.this.call("_entries.__len__", ())).await?;
        Ok(count > 1)
    }

    /// The conversation of a chat. When two messages come at the same time, the second one waits for the first, and
    /// both get the same conversation.
    async fn find_or_make(&self, wish: &Wish) -> Done<Option<Live<'a>>> {
        let source = self.this.given("source");
        let detached = "gateway.session:detached_route_of";
        let Truth(is_detached) = self.this.function(detached, [&source]).await?;
        if is_detached {
            let find = "gateway.session_detached:detached_entry";
            return self.this.made_by(find, (&self.this, source)).await;
        }
        let key = self.ask("_generate_session_key", [&source]).await?;
        let lazy = (
            "_inflight_lock",
            self.this.other("gateway.session:threading.Lock"),
        );
        let lock = self.this.part_of("_lazy", lazy).await?;
        let lazy = ("_inflight_sessions", self.this.other("builtins:dict"));
        let running = self.this.part_of("_lazy", lazy).await?;
        let start = async {
            if let Some(other) = running.make("get", [&key]).await? {
                return Ok((other, false));
            }
            let flight = "gateway.session:_SessionFlight";
            let flight = must(self.this.made_by(flight, ()).await?)?;
            running
                .call::<Value>("__setitem__", (&key, &flight))
                .await?;
            Ok((flight, true))
        };
        let (flight, is_first) = lock.hold("", start).await?;
        if !is_first {
            return self.wait_for(&flight, wish).await;
        }
        let entry = Box::pin(self.go_on_or_make(&source, wish)).await;
        let kept = match &entry {
            Ok(entry) => flight.set("result", entry).await,
            Err(error) => flight.set("error", error).await,
        };
        flight.call::<Value>("event.set", ()).await?;
        let forget = running.call::<Value>("pop", (&key, Value::Null));
        lock.hold("", forget).await?;
        kept.and(entry)
    }

    async fn wait_for(&self, flight: &Live<'a>, wish: &Wish) -> Done<Option<Live<'a>>> {
        flight.call::<Value>("event.wait", ()).await?;
        if let Some(error) = flight.child("error").await? {
            // This raises the same error again.
            let raise = self.this.made_by("concurrent.futures:Future", ()).await?;
            let raise = must(raise)?;
            raise.call::<Value>("set_exception", [error]).await?;
            return raise.make("result", ()).await;
        }
        let entry = flight.part("result").await?;
        if wish.is_from_person {
            let key: Value = entry.field("session_key").await?;
            self.this.make("update_session", [key]).await?;
        }
        Ok(Some(entry))
    }

    /// `gateway.session:SessionStore._get_or_create_session_impl` of Hermes.
    async fn go_on_or_make(&self, source: &Live<'a>, wish: &Wish) -> Done<Option<Live<'a>>> {
        let key = self.ask("_generate_session_key", [source]).await?;
        let now = self.now().await?;
        if !wish.must_be_new {
            self.ask("_adopt_legacy_slack_entry", (source, &key))
                .await?;
        }
        self.load().await?;
        let old = self.locked(self.entry(&key)).await?;
        let checks = match &old {
            Some(old) if !wish.must_be_new => Some(self.check(&key, old).await?),
            _ => None,
        };
        let old_id = match &old {
            Some(old) => old.field("session_id").await?,
            None => Value::Null,
        };
        let mut decision = self
            .decide(&key, checks.as_ref(), wish, &now, source)
            .await?;
        if let Some(back) = decision.back.take() {
            decision.entry = self.give_back(&key, &back).await?;
            decision.save = Save::All;
        }
        if decision.must_look && decision.reset.is_none() {
            self.look(&mut decision, &key, source, &now).await?;
        }
        let mut new = None;
        if decision.entry.is_none() {
            let old = old.as_ref().filter(|_| wish.must_be_new);
            new = self.make(&mut decision, &key, source, &now, old).await?;
        }
        let entry = must(decision.entry.clone())?;
        let done = self.finish(&decision, &key, source, new.as_ref()).await;
        if let Some((id, _)) = &new {
            self.settle(id).await?;
        }
        done?;
        if old.is_none() || entry.field::<Value>("session_id").await? != old_id {
            self.announce(&key, &entry).await?;
        }
        Ok(Some(entry))
    }

    /// Asks the database about the conversation of a chat. An error stops the message, and the chat keeps its
    /// conversation.
    async fn check(&self, key: &Value, entry: &Live<'_>) -> Done<Checks> {
        let id: Value = entry.field("session_id").await?;
        let tip = self.ask("_compression_tip_for_session_id", [&id]).await?;
        let is_ended = self.is("_is_session_ended_in_db", [&id]).await?;
        let has_moved = is_true(&tip) && tip != id;
        // A turn opens a conversation on this computer or of the HTTP interface again, so it never counts as ended.
        let is_free = (is_ended || has_moved)
            && self.ask("_local_receipt_target", [entry]).await?.is_null()
            && !self.is("_api_bound", [entry]).await?;
        let is_ended = is_ended && is_free;
        let reset = self.ask("_route_reset_reason", [entry]).await?;
        let tip_is_of_worker =
            has_moved && is_free && self.is("_is_delegate_child_in_db", (&tip, key)).await?;
        let owner = if is_ended && !is_true(&reset) {
            self.ask("_poisoned_route_owner", (key, &id)).await?
        } else {
            Value::Null
        };
        Ok(Checks {
            id,
            tip,
            is_ended,
            reset,
            tip_is_of_worker,
            owner,
        })
    }

    /// `gateway.session:SessionStore._apply_route_checks` of Hermes. Another thread can change the chat after the
    /// check. Then the check does not count.
    async fn decide(
        &self,
        key: &Value,
        checks: Option<&Checks>,
        wish: &Wish,
        now: &Live<'_>,
        source: &Live<'_>,
    ) -> Done<Decision<'a>> {
        self.load().await?;
        if wish.must_be_new {
            return Ok(Decision::default());
        }
        let work = async {
            let Some(entry) = self.entry(key).await? else {
                return Ok(Decision {
                    must_look: true,
                    ..Decision::default()
                });
            };
            let known = checks.map(|checks| &checks.id);
            let tip = checks.map(|checks| &checks.tip);
            let is_healed = self
                .is("_heal_compression_tip_locked", (&entry, known, tip))
                .await?;
            let id: Value = entry.field("session_id").await?;
            let is_same = known == Some(&id);
            if let Some(checks) = checks {
                let is_ended = (is_same && checks.is_ended)
                    || (is_healed && checks.tip_is_of_worker && id == checks.tip);
                let reset = Some(&checks.reset).filter(|reset| is_same && is_true(reset));
                if is_ended && is_true(&checks.owner) && reset.is_none() {
                    // The chat stays with the worker until the database has opened the other conversation again. So
                    // the next message can try it again after an error.
                    if is_healed {
                        entry.set("session_id", &checks.id).await?;
                    }
                    return Ok(Decision {
                        back: Some(Back {
                            owner: checks.owner.clone(),
                            worker: checks.id.clone(),
                        }),
                        ..Decision::default()
                    });
                }
                if is_ended || reset.is_some() {
                    return self.leave(key, &entry, &id, is_ended, reset).await;
                }
            }
            self.keep(entry, wish, now, source, is_healed).await
        };
        self.locked(work).await
    }

    /// The chat leaves its conversation.
    async fn leave(
        &self,
        key: &Value,
        entry: &Live<'_>,
        id: &Value,
        is_ended: bool,
        reset: Option<&Value>,
    ) -> Done<Decision<'a>> {
        if is_ended {
            let key = quoted(key.as_str().unwrap_or_default());
            let id = text(&self.this, id).await?;
            tracing::warn!(
                "gateway.session: routing key {key} -> {id} is ended in state.db but still live in sessions.json; \
                 dropping stale entry and recovering/recreating the session (#54878)"
            );
        }
        let mut decision = Decision {
            must_look: true,
            ..Decision::default()
        };
        if let Some(reason) = reset {
            let count: i64 = entry.field("last_prompt_tokens").await?;
            decision.reset = Some(Reset {
                reason: reason.clone(),
                had_work: count > 0,
                old: id.clone(),
            });
        }
        self.drop_routes(&[key]).await?;
        Ok(decision)
    }

    /// The chat goes on with its conversation.
    async fn keep(
        &self,
        entry: Live<'a>,
        wish: &Wish,
        now: &Live<'_>,
        source: &Live<'_>,
        is_healed: bool,
    ) -> Done<Decision<'a>> {
        if wish.is_from_person {
            entry.set("updated_at", now).await?;
            // An old entry can be without its chat or without its bot. A message of the person brings both.
            if entry.child("origin").await?.is_none() {
                entry.set("origin", source).await?;
            }
            if entry.child("transport_profile").await?.is_none() {
                let bot = self.bot_of(source).await?;
                entry.set("transport_profile", bot).await?;
            }
        }
        let save = match (is_healed, wish.is_from_person) {
            (true, _) => Save::All,
            (false, true) => Save::Entry,
            (false, false) => Save::No,
        };
        Ok(Decision {
            entry: Some(entry),
            save,
            ..Decision::default()
        })
    }

    async fn bot_of(&self, source: &Live<'_>) -> Done<Value> {
        let find = "gateway.session:transport_profile_of";
        self.this.function(find, [source]).await
    }

    /// Looks for the conversation of a chat in the database.
    /// It is `gateway.session:SessionStore._route_recover` of Hermes.
    async fn look(
        &self,
        decision: &mut Decision<'a>,
        key: &Value,
        source: &Live<'_>,
        now: &Live<'_>,
    ) -> Done<()> {
        let named = json!({"session_key": key, "source": source, "now": now});
        let find = "_query_recoverable_session";
        let Some(found) = self.this.make_named(find, (), named).await? else {
            return Ok(());
        };
        let id: Value = found.field("session_id").await?;
        self.ask("_reopen_session_row", (key, id)).await?;
        let put = self.this.make("_entries.setdefault", (key, found));
        decision.entry = self.locked(put).await?;
        decision.save = Save::All;
        Ok(())
    }

    /// Gives a chat back to its own conversation. A `/new` or a `/resume` in between wins. It is
    /// `gateway.session:SessionStore._route_restore` of Hermes.
    async fn give_back(&self, key: &Value, back: &Back) -> Done<Option<Live<'a>>> {
        let store = self.this.part_of("_persistence_for_key", [key]).await?;
        store
            .call::<Value>("sessions.reopen", [&back.owner])
            .await?;
        let work = async {
            let Some(entry) = self.entry(key).await? else {
                return Ok((None, false));
            };
            if entry.field::<Value>("session_id").await? != back.worker {
                return Ok((Some(entry), false));
            }
            let new = (entry, &back.owner);
            let new = self.this.part_of("_owner_route_entry", new).await?;
            self.put(key, &new).await?;
            Ok((Some(new), true))
        };
        let (entry, is_back) = self.locked(work).await?;
        if is_back {
            let key = quoted(key.as_str().unwrap_or_default());
            let [worker, owner] =
                [&back.worker, &back.owner].map(|id| id.as_str().unwrap_or("None"));
            tracing::warn!(
                "gateway.session: route {key} was taken over by delegate session {worker}; handed back to its chat \
                 session {owner}"
            );
        }
        Ok(entry)
    }

    /// Makes a new conversation, if no other thread was first. Returns its id and its row for the database. It is
    /// `gateway.session:SessionStore._route_create` of Hermes.
    async fn make(
        &self,
        decision: &mut Decision<'a>,
        key: &Value,
        source: &Live<'_>,
        now: &Live<'_>,
        replaced: Option<&Live<'_>>,
    ) -> Done<Option<(Value, Live<'a>)>> {
        let id: Value = self
            .this
            .function("gateway.session:_new_session_id", [now])
            .await?;
        let (reason, had_work, old) = match &decision.reset {
            Some(reset) => (&reset.reason, reset.had_work, &reset.old),
            None => (&Value::Null, false, &Value::Null),
        };
        let name: Value = source.field("chat_name").await?;
        let app = source.child("platform").await?;
        let named = json!({
            "session_key": key, "session_id": id, "created_at": now, "updated_at": now, "origin": source,
            "display_name": name, "platform": app, "chat_type": source.field::<Value>("chat_type").await?,
            "was_auto_reset": !reason.is_null(), "auto_reset_reason": reason, "reset_had_activity": had_work,
            "prev_session_id": old, "transport_profile": self.bot_of(source).await?,
        });
        let make = self.this.other(ENTRY);
        let new = make.part_of_named("", (), named).await?;
        let named = json!({
            "session_id": id, "session_key": key, "origin": source, "display_name": name,
            "source_value": source.field::<Value>("platform.value").await?, "parent_session_id": old,
        });
        let row = self.this.part_of_named("_session_create_kwargs", (), named);
        let row = row.await?;
        let work = async {
            let current = self.entry(key).await?;
            let is_free = match (&current, replaced) {
                (None, _) => true,
                (Some(current), Some(replaced)) => current.same(replaced).await?,
                (Some(_), None) => false,
            };
            if !is_free {
                return Ok((current, false));
            }
            self.put(key, &new).await?;
            self.ask("_rows_pending.add", [&id]).await?;
            Ok((Some(new), true))
        };
        let (entry, is_mine) = self.locked(work).await?;
        decision.entry = entry;
        decision.save = Save::All;
        Ok(is_mine.then_some((id, row)))
    }

    /// Writes the result to the disk and to the database.
    async fn finish(
        &self,
        decision: &Decision<'_>,
        key: &Value,
        source: &Live<'_>,
        new: Option<&(Value, Live<'_>)>,
    ) -> Done<()> {
        match decision.save {
            Save::No => {}
            Save::Entry => {
                self.ask("_save_entry", [key]).await?;
            }
            Save::All => {
                self.ask("_save_entries", ()).await?;
            }
        }
        let name: Value = match &decision.entry {
            Some(entry) => entry.field("display_name").await?,
            None => Value::Null,
        };
        let reset = decision.reset.as_ref();
        let reason = reset.map_or_else(|| "session_reset".into(), |reset| reset.reason.clone());
        let named = json!({
            "end_session_id": reset.map(|reset| &reset.old), "end_reason": reason,
            "create_kwargs": new.map(|(_, row)| row), "origin": source, "display_name": name,
        });
        let finish = "_finish_route_transition";
        self.this
            .call_named::<Value>(finish, [key], named)
            .await
            .map(drop)
    }

    /// Hermes made a long conversation shorter, and it goes on in a new one. The person can change the conversation of
    /// the chat at the same time. Then nothing happens.
    async fn move_to_child(&self, key: &Value, parent: &Value, child: &Value) -> Done<bool> {
        self.load().await?;
        let work = async {
            if !is_true(key) {
                return Ok(None);
            }
            let Some(entry) = self.entry(key).await? else {
                return Ok(None);
            };
            if entry.field::<Value>("session_id").await? != *parent {
                return Ok(None);
            }
            entry.set("session_id", child).await?;
            self.picture(&[key]).await.map(Some)
        };
        let Some(picture) = self.locked(work).await? else {
            return Ok(false);
        };
        self.write(&picture).await.map(|()| true)
    }

    async fn update(&self, call: &Call) -> Done<()> {
        let given = |name| call.get::<Value>(name).unwrap_or_default();
        let key = given("session_key");
        let expected = given("expected_session_id");
        let count = given("last_prompt_tokens");
        self.load().await?;
        let work = async {
            let Some(entry) = self.entry(&key).await? else {
                return Ok(None);
            };
            let id: Value = entry.field("session_id").await?;
            if !expected.is_null() && expected != id {
                return Ok(None);
            }
            if is_true(&given("touch_activity")) {
                entry.set("updated_at", self.now().await?).await?;
            }
            if !count.is_null() {
                entry.set("last_prompt_tokens", &count).await?;
            }
            // Read with the lock, because another thread can give the chat a new conversation at any time.
            let args = (id, &key, entry.child("origin").await?);
            let named = json!({
                "display_name": entry.field::<Value>("display_name").await?,
                "transport_profile": entry.field::<Value>("transport_profile").await?,
            });
            Ok(Some((args, named)))
        };
        let Some((args, named)) = self.locked(work).await? else {
            return Ok(());
        };
        self.ask("_save_entry", [&key]).await?;
        let write = "_record_gateway_session_peer";
        self.this.make_named(write, args, named).await.map(drop)
    }

    async fn note(&self, [key, name]: [Value; 2]) -> Done<Value> {
        self.load().await?;
        let normal = json!(Object::argument("default"));
        let work = async {
            match self.entry(&key).await? {
                Some(entry) => entry.call("metadata.get", (name, &normal)).await,
                None => Ok(normal.clone()),
            }
        };
        self.locked(work).await
    }

    /// The list gets the new model only after the disk has it. So the person can try it again after an error.
    async fn set_model(&self) -> Done<()> {
        let clean = "gateway.session:sanitize_model_override";
        let clean: Value = self
            .this
            .function(clean, [Object::argument("override")])
            .await?;
        let known = json!({"cleaned": clean});
        let inner =
            |name: &str| format!("gateway.session:SessionStore.set_model_override.<locals>.{name}");
        let prepare = inner("_prepare");
        let prepare = self
            .this
            .callback(&prepare, known.clone(), &["entry"])
            .await?;
        let publish = inner("_publish");
        let publish = self
            .this
            .callback(&publish, known, &["entry", "_state"])
            .await?;
        let args = (Object::argument("session_key"), prepare, publish);
        self.ask("_persist_entry_candidate", args).await.map(drop)
    }

    async fn model(&self, key: &Value) -> Done<Value> {
        self.load().await?;
        let work = async {
            match self.entry(key).await? {
                Some(entry) => entry.field("model_override").await,
                None => Ok(Value::Null),
            }
        };
        let model: Value = self.locked(work).await?;
        Ok(if is_true(&model) { model } else { Value::Null })
    }

    /// Puts a new entry with the same chat into the list. Returns it with the picture for the disk. It is
    /// `gateway.session:SessionStore._replace_route_locked` of Hermes.
    async fn replace(
        &self,
        key: &Value,
        old: &Live<'_>,
        id: &Value,
        now: &Live<'_>,
        mut fields: Value,
    ) -> Done<(Live<'a>, Live<'a>)> {
        for (name, value) in [("session_key", json!(key)), ("session_id", json!(id))] {
            fields[name] = value;
        }
        for name in ["created_at", "updated_at"] {
            fields[name] = json!(now);
        }
        for name in ["origin", "platform", "chat_type", "transport_profile"] {
            fields[name] = json!(old.child(name).await?);
        }
        let new = self.this.other(ENTRY).part_of_named("", (), fields).await?;
        self.put(key, &new).await?;
        self.ask("_rows_pending.add", [id]).await?;
        let picture = self.picture(&[key]).await?;
        Ok((new, picture))
    }

    /// Starts a new conversation in a chat, for example after `/new`.
    async fn reset(&self, key: &Value, name: Value) -> Done<Option<Live<'a>>> {
        self.load().await?;
        let work = async {
            let Some(old) = self.entry(key).await? else {
                return Ok(None);
            };
            let now = self.now().await?;
            let id: Value = self
                .this
                .function("gateway.session:_new_session_id", [&now])
                .await?;
            let origin = old.child("origin").await?;
            if let Some(origin) = &origin
                && super::steps::member(origin, "platform").await? == "local"
            {
                return Ok(Some((old, now, id, None)));
            }
            let old_name: Value = old.field("display_name").await?;
            let app: Option<Value> = old.known_field("platform.value").await?;
            let named = json!({
                "session_id": id, "session_key": key, "origin": origin,
                "source_value": app.unwrap_or_else(|| "unknown".into()), "display_name": old_name,
                "parent_session_id": old.field::<Value>("session_id").await?,
            });
            let row = self.this.part_of_named("_session_create_kwargs", (), named);
            let row = row.await?;
            let name = if name.is_null() {
                old_name
            } else {
                name.clone()
            };
            let fields = json!({"display_name": name, "is_fresh_reset": true});
            let (new, picture) = self.replace(key, &old, &id, &now, fields).await?;
            Ok(Some((old, now, id, Some((new, picture, row)))))
        };
        let Some((old, now, id, new)) = self.locked(work).await? else {
            return Ok(None);
        };
        let Some((new, picture, row)) = new else {
            let reset = "gateway.session_local_recovery:reset_local_session";
            let args = (&self.this, old, id, now, name);
            return self.this.made_by(reset, args).await;
        };
        let write = async {
            self.write(&picture).await?;
            let named = json!({
                "end_session_id": old.field::<Value>("session_id").await?, "end_reason": "session_reset",
                "create_kwargs": row, "origin": old.child("origin").await?,
                "display_name": new.field::<Value>("display_name").await?, "during": " during reset",
            });
            let finish = "_finish_route_transition";
            self.this.make_named(finish, [key], named).await
        };
        let written = write.await;
        self.settle(&id).await?;
        written?;
        self.announce(key, &new).await?;
        Ok(Some(new))
    }

    /// The start of the keys of a profile.
    async fn space(&self, profile: &str) -> Done<String> {
        let find = "gateway.session:_session_key_namespace";
        let space: String = self.this.function(find, [profile]).await?;
        Ok(format!("{space}:"))
    }

    /// The keys of the list, and of the chats that wait for the plugin of their app.
    async fn keys(&self) -> Done<[Vec<String>; 2]> {
        let mut keys = [Vec::new(), Vec::new()];
        for (keys, path) in keys.iter_mut().zip(["_entries", "_state.unparsed_routes"]) {
            let part = self.this.part(path).await?;
            *keys = self.this.function("builtins:list", [part]).await?;
        }
        Ok(keys)
    }

    /// A profile has a new name, so its chats get new keys.
    async fn rename_profile(&self, [old, new]: [&str; 2]) -> Done<usize> {
        if old.is_empty() || new.is_empty() || old == new {
            return Ok(0);
        }
        let (old_space, new_space) = (self.space(old).await?, self.space(new).await?);
        let new_key = |key: &str| Some(format!("{new_space}{}", key.strip_prefix(&old_space)?));
        self.load().await?;
        let work = async {
            let keys = self.keys().await?;
            let is_there = |key: &String| keys.iter().any(|keys| keys.contains(key));
            let moving = keys.each_ref().map(|keys| {
                let rows = keys.iter();
                rows.filter_map(|key| Some((key.clone(), new_key(key)?)))
                    .collect::<Vec<_>>()
            });
            let mut all = moving.iter().flatten();
            if let Some((_, key)) = all.find(|(_, new)| is_there(new)) {
                let [old, new, key] = [old, new, key].map(quoted);
                let problem = format!(
                    "profile routing collision while renaming {old} to {new}: {key} already exists"
                );
                return Err(HermesError::new("builtins:ValueError", problem));
            }
            let [entries, held] = &moving;
            for (key, new_key) in entries {
                self.move_entry([key, new_key], [old, new]).await?;
            }
            for (key, new_key) in held {
                let waiting = "_state.unparsed_routes";
                let mut row = self.ask(&format!("{waiting}.pop"), [key]).await?;
                row["session_key"] = new_key.as_str().into();
                if row["origin"]["profile"] == old {
                    row["origin"]["profile"] = new.into();
                }
                self.ask(&format!("{waiting}.__setitem__"), (new_key, row))
                    .await?;
            }
            let old_keys: Vec<_> = moving.iter().flatten().map(|(old, _)| old).collect();
            self.drop_routes(&old_keys).await?;
            if old_keys.is_empty() {
                return Ok((0, None));
            }
            let new_keys: Vec<Value> = entries.iter().map(|(_, new)| new.as_str().into()).collect();
            let picture = self.picture(&new_keys.iter().collect::<Vec<_>>()).await?;
            Ok((old_keys.len(), Some(picture)))
        };
        let (count, picture) = self.locked(work).await?;
        if let Some(picture) = picture {
            self.write(&picture).await?;
        }
        Ok(count)
    }

    async fn move_entry(&self, [key, new_key]: [&str; 2], [old, new]: [&str; 2]) -> Done<()> {
        let entry = self.this.part_of("_entries.pop", [key]).await?;
        let copy = self.this.other(REPLACE);
        let mut origin = entry.child("origin").await?;
        if let Some(source) = &origin
            && source.known_field("profile").await? == Some(Value::from(old))
        {
            let named = json!({"profile": new});
            origin = copy.make_named("", [source], named).await?;
        }
        let named = json!({"session_key": new_key, "origin": origin});
        let entry = copy.part_of_named("", [entry], named).await?;
        self.put(&new_key.into(), &entry).await
    }

    /// Hermes deleted a profile. This program must forget its chats, or it writes them to the disk again.
    async fn forget_profile(&self, name: &str) -> Done<usize> {
        if name.is_empty() {
            return Ok(0);
        }
        let space = self.space(name).await?;
        self.load().await?;
        let work = async {
            let [mut keys, held] = self.keys().await?;
            for key in held {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            keys.retain(|key| key.starts_with(&space));
            self.forget(&keys).await
        };
        self.forget_and_write(work).await
    }

    async fn forget(&self, keys: &[String]) -> Done<(usize, Option<Live<'a>>)> {
        self.drop_routes(keys).await?;
        let picture = if keys.is_empty() {
            None
        } else {
            Some(self.picture(&[]).await?)
        };
        Ok((keys.len(), picture))
    }

    async fn forget_and_write(
        &self,
        work: impl Future<Output = Done<(usize, Option<Live<'a>>)>>,
    ) -> Done<usize> {
        let (count, picture) = self.locked(work).await?;
        if let Some(picture) = picture {
            self.write(&picture).await?;
        }
        Ok(count)
    }

    /// The person deleted a conversation, so no chat can have it any more.
    async fn forget_conversation(&self, id: Value) -> Done<usize> {
        if !is_true(&id) {
            return Ok(0);
        }
        self.load().await?;
        let work = async {
            let ids = Set {
                items: vec![&id],
                is_frozen: false,
            };
            let find = "_state.route_keys_for_sessions_locked";
            let keys: Vec<String> = self.this.call(find, [ids]).await?;
            if !keys.is_empty() {
                let hints = "_state.session_owner_hints.pop";
                self.ask(hints, (&id, Value::Null)).await?;
            }
            self.forget(&keys).await
        };
        let count = self.forget_and_write(work).await?;
        if count > 0 {
            let id = text(&self.this, &id).await?;
            let ending = if count == 1 { "y" } else { "ies" };
            tracing::info!(
                "SessionStore removed {count} routing entr{ending} for deleted session {id}"
            );
        }
        Ok(count)
    }

    /// The conversation moved to another chat, so this chat starts a new one with its next message.
    async fn release(&self, [key, id]: &[Value; 2]) -> Done<bool> {
        self.load().await?;
        let work = async {
            let Some(entry) = self.entry(key).await? else {
                return Ok(None);
            };
            if entry.field::<Value>("session_id").await? != *id {
                return Ok(None);
            }
            self.drop_routes(&[key]).await?;
            self.picture(&[]).await.map(Some)
        };
        let Some(picture) = self.locked(work).await? else {
            return Ok(false);
        };
        self.write(&picture).await.map(|()| true)
    }

    /// Gives a chat its old entry back after a switch that failed.
    async fn restore(&self, expected: &Value) -> Done<bool> {
        let entry = self.this.given("entry");
        let key: Value = entry.field("session_key").await?;
        self.load().await?;
        let work = async {
            let Some(current) = self.entry(&key).await? else {
                return Ok(None);
            };
            if current.field::<Value>("session_id").await? != *expected {
                return Ok(None);
            }
            self.put(&key, &entry).await?;
            self.picture(&[&key]).await.map(Some)
        };
        let Some(picture) = self.locked(work).await? else {
            return Ok(false);
        };
        self.write(&picture).await?;
        if self.is("_persistence_for_key", [&key]).await? {
            let id: Value = entry.field("session_id").await?;
            self.ask("_reopen_session_row", (&key, id)).await?;
        }
        self.announce(&key, &entry).await?;
        Ok(true)
    }

    /// The entry of a chat, if it still has the expected conversation.
    async fn expected(&self, switch: &Switch) -> Done<Option<Live<'a>>> {
        let entry = self.entry(&switch.key).await?;
        let Some(found) = entry.as_ref().filter(|_| !switch.expected.is_null()) else {
            return Ok(entry);
        };
        let id: Value = found.field("session_id").await?;
        if id == switch.expected {
            return Ok(entry);
        }
        let [key, old, id] =
            [&switch.key, &switch.expected, &id].map(|id| id.as_str().unwrap_or("None"));
        tracing::info!(
            "Session switch for {key} refused: route moved from {old} to {id} after the caller's snapshot"
        );
        Ok(None)
    }

    /// Gives a chat another saved conversation, as `/resume` does. `None` means that the chat has another one since.
    async fn switch(&self, switch: &Switch) -> Done<Option<Live<'a>>> {
        let Switch { key, new, .. } = switch;
        let store = self.this.make("_persistence_for_key", [key]).await?;
        self.load().await?;
        if self.locked(self.expected(switch)).await?.is_none() {
            return Ok(None);
        }
        // The database comes before the list. So the chat keeps its conversation after an error.
        if store.is_some() {
            self.ask("_adopt_delegate_row", (key, new)).await?;
        }
        let work = async {
            let Some(old) = self.expected(switch).await? else {
                return Ok((None, None));
            };
            let id: Value = old.field("session_id").await?;
            if id == *new {
                return Ok((Some(old), None));
            }
            let mut fields = json!({"prompt_pin": null, "metadata": {}});
            for name in ["display_name", "model_override", "yolo"] {
                fields[name] = json!(old.child(name).await?);
            }
            if switch.keeps_prompt {
                fields["prompt_pin"] = old.field("prompt_pin").await?;
                let folder = "terminal_cwd";
                if old.call("metadata.__contains__", [folder]).await? {
                    fields["metadata"][folder] = old.call("metadata.__getitem__", [folder]).await?;
                }
            }
            let now = self.now().await?;
            let changed = self.replace(key, &old, new, &now, fields).await?;
            Ok((Some(old), Some((id, changed))))
        };
        let (old, changed) = self.locked(work).await?;
        let Some((old_id, (entry, picture))) = changed else {
            return Ok(old);
        };
        let old_id = Some(old_id).filter(|id| store.is_some() && is_true(id));
        let written = self
            .write_switch(switch, &entry, &picture, old_id, store.is_some())
            .await;
        self.settle(new).await?;
        written?;
        self.announce(key, &entry).await?;
        Ok(Some(entry))
    }

    async fn write_switch(
        &self,
        Switch { key, new, .. }: &Switch,
        entry: &Live<'_>,
        picture: &Live<'_>,
        old: Option<Value>,
        has_store: bool,
    ) -> Done<()> {
        self.write(picture).await?;
        if let Some(old) = old {
            let log = "gateway.session:SessionStore.switch_session.<locals>.<lambda>";
            let log = self.this.callback(log, json!({}), &["entry"]).await?;
            let named = json!({"log": log});
            let args = (key, old, "session_switch");
            self.this
                .make_named("_promote_session_reset", args, named)
                .await?;
        }
        if !has_store {
            return Ok(());
        }
        let named = json!({"log_prefix": "Session DB reopen_session failed"});
        self.this
            .make_named("_reopen_session_row", (key, new), named)
            .await?;
        let named = json!({
            "display_name": entry.field::<Value>("display_name").await?, "include_compression_ancestors": true,
            "transport_profile": entry.field::<Value>("transport_profile").await?,
        });
        let args = (new, key, entry.child("origin").await?);
        self.this
            .make_named("_record_gateway_session_peer", args, named)
            .await
            .map(drop)
    }

    /// All conversations, the newest first. With `minutes` only those with work in that time.
    async fn sorted(&self, minutes: &Value) -> Done<Vec<Live<'a>>> {
        self.load().await?;
        let copy = self.this.other("builtins:list");
        let work = async {
            let entries = self.this.part_of("_entries.values", ()).await?;
            copy.part_of("", [entries]).await
        };
        let entries = self.locked(work).await?;
        // One call for all entries, because the list can be long.
        let map = self.this.other("builtins:map");
        let field = self
            .this
            .made_by("operator:attrgetter", ["updated_at"])
            .await?;
        let times = map.make("", (field, &entries)).await?;
        let seconds = self.this.other("datetime:datetime.timestamp");
        let times = map.make("", (seconds, times)).await?;
        let times: Vec<f64> = copy.call("", [times]).await?;
        let mut rows: Vec<_> = times.into_iter().enumerate().collect();
        if !minutes.is_null() {
            let span = self.this.other("gateway.session:timedelta");
            let span = span
                .part_of_named("", (), json!({"minutes": minutes}))
                .await?;
            let start = self.now().await?.part_of("__sub__", [span]).await?;
            let start: f64 = start.call("timestamp", ()).await?;
            rows.retain(|(_, time)| *time >= start);
        }
        rows.sort_by(|(_, one), (_, other)| other.total_cmp(one));
        let order: Vec<_> = rows.into_iter().map(|(index, _)| index).collect();
        let pick = entries.part("__getitem__").await?;
        let sorted = map.make("", (pick, order)).await?;
        things(&self.this, json!(sorted)).await
    }

    async fn find_conversation(&self, id: &Value) -> Done<Option<Live<'a>>> {
        if !is_true(id) {
            return Ok(None);
        }
        self.load().await?;
        let work = async {
            let map = self.this.other("builtins:map");
            let field = self
                .this
                .made_by("operator:attrgetter", ["session_id"])
                .await?;
            let entries = self.this.part_of("_entries.values", ()).await?;
            let entries = self
                .this
                .other("builtins:list")
                .part_of("", [entries])
                .await?;
            let ids = map.make("", (field, &entries)).await?;
            let ids: Vec<Value> = self.this.function("builtins:list", [ids]).await?;
            match ids.iter().position(|other| other == id) {
                Some(index) => entries.item(index).await,
                None => Ok(None),
            }
        };
        self.locked(work).await
    }

    async fn find(&self, key: &Value) -> Done<Option<Live<'a>>> {
        if !is_true(key) {
            return Ok(None);
        }
        self.load().await?;
        self.locked(self.entry(key)).await
    }

    async fn id_of(&self, key: &Value) -> Done<Value> {
        if !is_true(key) {
            return Ok(Value::Null);
        }
        self.load().await?;
        let work = async {
            match self.entry(key).await? {
                Some(entry) => entry.field("session_id").await,
                None => Ok(Value::Null),
            }
        };
        self.locked(work).await
    }
}

/// The change of a model for the disk, or nothing when the chat already has the model.
async fn prepare_model(entry: &Live<'_>, model: &Value) -> Done<Value> {
    if entry.field::<Value>("model_override").await? == *model {
        let items = ("noop", Value::Null, Value::Null);
        return Ok(json!(Tuple { items }));
    }
    let named = json!({"model_override": model});
    let new = entry
        .other(REPLACE)
        .part_of_named("", [entry], named)
        .await?;
    let items = ("write", new.make("to_dict", ()).await?, Value::Null);
    Ok(json!(Tuple { items }))
}

/// What the agent knows about the chat: the apps, the person and the conversation.
async fn describe(config: &Live<'_>) -> Done<Value> {
    let (source, event) = (config.given("source"), config.given("event"));
    let apps: Vec<Value> = config.call("get_connected_platforms", ()).await?;
    let setting = |name, other| super::turn_text::attribute(config, Some(config), name, other);
    let named = json!({
        "group_sessions_per_user": setting("group_sessions_per_user", true).await?,
        "thread_sessions_per_user": setting("thread_sessions_per_user", false).await?,
    });
    let is_shared = config.other("gateway.session:is_shared_multi_user_session");
    let is_shared: Value = is_shared.call_named("", [&source], named).await?;
    let event_person: Option<Value> = event.known_field("user_id").await?;
    let person = if event_person.is_some() {
        &event
    } else {
        &source
    };
    let mut homes = super::dictionary::Dictionary::default();
    for app in &apps {
        if let Some(home) = config.make("get_home_channel", [app]).await? {
            homes.0.push((app.clone(), json!(home)));
        }
    }
    let named = json!({
        "source": source, "connected_platforms": apps, "shared_multi_user_session": is_shared,
        "actor_user_id": person.known_field::<Value>("user_id").await?,
        "actor_user_name": person.known_field::<Value>("user_name").await?,
        "turn_event": event, "home_channels": homes,
    });
    let context = config.other("gateway.session:SessionContext");
    let context = context.part_of_named("", (), named).await?;
    let entry = config.given("session_entry");
    if entry.child("").await?.is_some() {
        for name in ["session_key", "session_id", "created_at", "updated_at"] {
            context.set(name, entry.child(name).await?).await?;
        }
    }
    Ok(json!(context))
}
