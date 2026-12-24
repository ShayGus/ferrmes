//! Tells the main chats of a profile when its file of timed jobs cannot be written, and when it works again.

use serde_json::{Value, json};

use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, is_true},
    },
    turn::tools::{CANCELLED, tell},
};

const INSTALL: &str = "gateway.cron_store_notices:install_cron_store_notices";
const DELIVER: &str = "gateway.cron_store_notices:install_cron_store_notices.<locals>.deliver";
const RECOVERED: &str =
    "gateway.cron_store_notices:install_cron_store_notices.<locals>.send_recovered";
const ON_LOOP: &str = "gateway.cron_store_notices:install_cron_store_notices.<locals>.on_loop";
const CHANGED: &str =
    "gateway.cron_store_notices:install_cron_store_notices.<locals>.on_transition";
const FAILED: &str = "gateway.cron_store_notices:_log_notice_failure";
const SEND: &str = "gateway.cron_store_notices:send_cron_store_notice";
/// What the small functions share: which files had a notice, the notices that wait, and one lock for each file.
const SHARED: [&str; 5] = ["runner", "loop", "announced", "pending", "sending"];
const OWN: &[&str] = &[
    "runner",
    "loop",
    "announced",
    "pending",
    "sending",
    "record",
    "done",
];
const LOST: &str = "unwritable";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(INSTALL, |call| async {
        let run = Live::argument(call, "runner");
        let known = json!({
            "runner": run,
            "loop": Object::argument("loop"),
            "announced": run.other("builtins:set").part_of("", ()).await?,
            "pending": run.other("builtins:dict").part_of("", ()).await?,
            "sending": run.other("builtins:dict").part_of("", ()).await?,
        });
        let listener = run.callback(CHANGED, known, &["event", "record"]).await?;
        let listener = must(listener)?;
        let health = |name: &str| run.other(&format!("cron.store_health:{name}"));
        tell(&health("set_transition_listener"), "", [&listener]).await?;
        for record in health("degraded_records")
            .part_of("", ())
            .await?
            .items()
            .await?
        {
            tell(&listener, "", (LOST, record)).await?;
        }
        Ok(())
    })
    .keeps(OWN),
    // The thread of the timer calls this one, and the rest runs in the loop of the gateway.
    inner!(CHANGED, |call, event: Value| async {
        let r#loop = Live::argument(call, "loop");
        let next = r#loop
            .callback(ON_LOOP, shared(), &["event", "record"])
            .await?;
        let args = (next, event, Object::argument("record"));
        tell(&r#loop, "call_soon_threadsafe", args).await
    })
    .keeps(OWN),
    inner!(ON_LOOP, |call, event: String| async {
        let notices = Notices::of(Live::argument(call, "record")).await?;
        notices.change(&event).await
    })
    .keeps(OWN),
    inner!(RECOVERED, |call| async {
        let notices = Notices::of(Live::argument(call, "record")).await?;
        notices.forget().await?;
        if notices.is_told().await? {
            notices.send("recovered").await?;
        }
        Ok(())
    })
    .keeps(OWN),
    flow!(DELIVER, |call, event: String| async {
        let notices = Notices::of(Live::argument(call, "record")).await?;
        let lock = made("asyncio:Lock", &NONE);
        let all = notices.record.given("sending");
        let lock = all.part_of("setdefault", (&notices.store, lock)).await?;
        lock.hold("", notices.deliver(&event)).await
    })
    .keeps(OWN),
    flow!(FAILED, |call, event: String, store: Value| async {
        let done = Live::argument(call, "done");
        match except(done.later("result", ()).await) {
            Ok(Err(error)) => {
                let (store, error) = (str_of(&store), error.text());
                tracing::warn!("Cron store {event} notice for {store} failed: {error}");
                Ok(())
            }
            Err(error) if !is_a(&done, &error, &[CANCELLED]).await? => Err(error),
            _ => Ok(()),
        }
    })
    .keeps(OWN),
    flow!(SEND, |call, event: String| async {
        send(
            &Live::argument(call, "runner"),
            &Live::argument(call, "record"),
            &event,
        )
        .await
    })
    .keeps(OWN),
];

/// The shared objects, for the next small function.
fn shared() -> Value {
    let all = SHARED.map(|name| (name, Object::argument(name)));
    json!(std::collections::BTreeMap::from(all))
}

/// The notices about one file. Hermes looks at them only in the loop of the gateway.
struct Notices<'a> {
    record: Live<'a>,
    store: Value,
}

impl<'a> Notices<'a> {
    async fn of(record: Live<'a>) -> Done<Self> {
        let store = record.field("store").await?;
        Ok(Self { record, store })
    }

    /// Whether the chats know that the file does not work.
    async fn is_told(&self) -> Done<bool> {
        let told = self.record.given("announced");
        told.says("__contains__", [&self.store]).await
    }

    async fn unsay(&self) -> Done<()> {
        tell(&self.record.given("announced"), "discard", [&self.store]).await
    }

    /// Takes the notice that waits out of the list.
    async fn forget(&self) -> Done<Option<Live<'a>>> {
        let waiting = self.record.given("pending");
        waiting.make("pop", (&self.store, Value::Null)).await
    }

    /// The file changed its state. A file that changes often gives one notice in an hour, and not one each minute.
    async fn change(&self, event: &str) -> Done<()> {
        let is_told = self.is_told().await?;
        if event == LOST {
            if let Some(waiting) = self.forget().await? {
                // The chats still think that the file does not work, and this is true.
                tell(&waiting, "cancel", ()).await?;
            } else if !is_told {
                tell(&self.record.given("announced"), "add", [&self.store]).await?;
                self.send(event).await?;
            }
            return Ok(());
        }
        let waiting = self.record.given("pending");
        if !is_told || waiting.says("__contains__", [&self.store]).await? {
            return Ok(());
        }
        let send = self
            .record
            .callback(RECOVERED, shared(), &["record"])
            .await?;
        let pause = Object::name("gateway.cron_store_notices:NOTICE_REPEAT_SECONDS");
        let r#loop = self.record.given("loop");
        let later = r#loop
            .later("call_later", (pause, send, &self.record))
            .await?;
        tell(&waiting, "__setitem__", (&self.store, later)).await
    }

    /// Starts a task that sends the notice.
    async fn send(&self, event: &str) -> Done<()> {
        let near = &self.record;
        let work = near
            .callback(DELIVER, shared(), &["event", "record"])
            .await?;
        let work = must(work)?.later("", (event, near)).await?;
        let task = must(near.given("loop").later("create_task", [work]).await?)?;
        let end = json!({
            (NEW.as_str()): "functools:partial",
            "args": [Object::name(FAILED)],
            "named": {"event": event, "store": self.store},
        });
        tell(&task, "add_done_callback", [end]).await
    }

    /// Sends the notice if it is still true. The last notice in a chat always says how the file is now.
    async fn deliver(&self, event: &str) -> Done<()> {
        let find = "cron.store_health:degraded_record";
        let path = made("pathlib:Path", &[&self.store]);
        let is_lost = self.record.made_by(find, [path]).await?.is_some();
        if event == LOST && !is_lost {
            self.unsay().await?;
            if let Some(waiting) = self.forget().await? {
                tell(&waiting, "cancel", ()).await?;
            }
            return Ok(());
        }
        if event == "recovered" {
            if is_lost || !self.is_told().await? {
                return Ok(());
            }
            self.unsay().await?;
        }
        let run = Object::argument("runner");
        self.record.function(SEND, (run, event, &self.record)).await
    }
}

/// Sends one notice to the main chats of the profile that owns the file.
async fn send(run: &Live<'_>, record: &Live<'_>, event: &str) -> Done<()> {
    let fields: Value = record.call("notice_fields", ()).await?;
    let state = if event == LOST { LOST } else { "recovered" };
    let key = format!("gateway.cron_store.{state}");
    let homes: Option<Dictionary> = run.field("_served_profile_homes").await?;
    let homes = homes.unwrap_or_default();
    let store: Value = record.field("store").await?;
    tracing::info!(
        "Broadcasting cron store {event} notice for {}",
        str_of(&store)
    );
    let rows = run.part_of("_served_home_channel_transports", ()).await?;
    for row in rows.items().await? {
        let profile: Value = row.value(0).await?;
        let home = homes
            .get(&profile)
            .filter(|home| !profile.is_null() && is_true(home));
        let own = made("hermes_constants:get_routing_process_hermes_home", &NONE);
        let place = home.cloned().unwrap_or(own);
        // The path of the file has no links in it, so its folder can be on another disk.
        let place: Value = run.function("cron.store_health:store_key", [place]).await?;
        if place != store {
            continue;
        }
        let show = async {
            // The chats read the language of the profile that owns the file.
            let text = run.other("agent.i18n:t");
            let text: Value = text.call_named("", [&key], fields.clone()).await?;
            let app = row.item(1).await?;
            let work = (
                made("builtins:getattr", &(run, "_send_home_channel_message")),
                &app,
                row.item(3).await?,
                row.item(4).await?,
                text,
                "Cron store notice failed for %s:%s: %s",
            );
            let show = run.other("gateway.warning_notifications:present_notification");
            let work = made("functools:partial", &work);
            show.call_named::<Value>("", [work], json!({"platform": app}))
                .await
        };
        if let Some(home) = home {
            let scope = run.other("gateway.run:_async_profile_runtime_scope");
            let home = made("pathlib:Path", &[home]);
            scope.within("", [home], show).await?;
        } else {
            show.await?;
        }
    }
    Ok(())
}
