//! A chat that nobody looks at and where nothing runs leaves the memory. Its conversation is in the database, so the
//! next message or the next viewer brings it back.

use serde_json::Value;

use super::{NONE, Step, made, queue::notes::target_of, session_of, truths};
use crate::gateway::{
    commands::step::is_a,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
};

const WAIT: &str = ":RESTORED_IDLE_S";
const IS_LISTING: &str = ":LISTING_READ.get()";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.session_retirement:_pinned", |call| async {
        Chat::of(call).is_needed().await
    }),
    flow!("gateway.session_retirement:_reviewing", |call| async {
        has_review(&Live::argument(call, "live")).await
    }),
    flow!(
        "gateway.session_retirement:retire_idle",
        |call, target: Value| async { Chat::of(call).retire(&target).await }
    ),
    flow!(
        "gateway.session_retirement:retire_closed",
        |call, target: Value| async {
            let chat = Chat::of(call);
            let stamp = Live::argument(call, "idle_stamp");
            let items = [&stamp];
            chat.live.set("closed_stamp", Tuple { items }).await?;
            let run = chat.live.part("event_stream.execution").await?;
            Ok(run.same(&stamp).await? && chat.retire(&target).await?)
        }
    ),
    flow!("gateway.session_retirement:retire_at_idle", |call| async {
        Chat::near(call).await?.retire_at_idle().await
    }),
    flow!(
        "gateway.session_retirement:retire_after_review",
        |call| async {
            let chat = Chat::near(call).await?;
            if chat.is_open().await? && !chat.live.field::<Value>("closed_stamp").await?.is_null() {
                chat.retire_at_idle().await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_retirement:restore_retired",
        |call, session_id: Value| async {
            restore(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_retirement:touch_restored",
        &[WAIT, IS_LISTING],
        |call, session_id: Value| async {
            let is_listing: Value = call.need(IS_LISTING).unwrap_or_default();
            let wait = call.need(WAIT).unwrap_or(30.0);
            let owner = Live::argument(call, "authority");
            keep_for_now(&owner, &session_id, wait, is_true(&is_listing)).await
        }
    ),
    flow!(
        "gateway.session_retirement:_retire_restored",
        |call, session_id: Value| async {
            let chat = Chat::of(call);
            chat.live.set("retire_timer", Value::Null).await?;
            let source = chat.live.child("source").await?;
            if source.is_none() || !chat.is_open().await? || chat.live.is_on("subscribers").await? {
                return Ok(());
            }
            let target = if chat.app().await?.as_deref() == Some("api_server") {
                chat.api_target().await?
            } else {
                target_of(&chat.owner, &session_id).await?
            };
            if !chat.retire(&target).await? {
                let again = "gateway.session_retirement:touch_restored";
                chat.owner
                    .function::<()>(again, (&chat.owner, &session_id))
                    .await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_retirement:forget_retired",
        |call, session_id: Value| async {
            forget(&Live::argument(call, "authority"), &session_id).await
        }
    ),
];

/// A chat that can leave the memory.
struct Chat<'a> {
    owner: Live<'a>,
    session: Value,
    live: Live<'a>,
}

impl<'a> Chat<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            owner: Live::argument(call, "authority"),
            session: call.get("session_id").unwrap_or_default(),
            live: Live::argument(call, "live"),
        }
    }

    async fn near(call: &'a Call) -> Step<Self> {
        let session = session_of(&Live::argument(call, "ref")).await?;
        Ok(Self {
            session,
            ..Self::of(call)
        })
    }

    /// The name of the chat app, `local` for the clients at this computer.
    async fn app(&self) -> Step<Option<String>> {
        if self.live.child("source").await?.is_none() {
            return Ok(None);
        }
        let app: Value = self.live.field("source.platform").await?;
        Ok(app.get("v").and_then(Value::as_str).map(str::to_owned))
    }

    /// Whether the gateway still has exactly this chat.
    async fn is_open(&self) -> Step<bool> {
        let known = self.owner.make("sessions.get", [&self.session]).await?;
        match known {
            Some(known) => known.same(&self.live).await,
            None => Ok(false),
        }
    }

    /// Whether something in the memory still needs the chat.
    async fn is_needed(&self) -> Step<bool> {
        let app = self.app().await?;
        if !self.is_open().await? || !matches!(app.as_deref(), Some("local" | "api_server")) {
            return Ok(true);
        }
        let names = [
            "subscribers",
            "event_stream.observers",
            "rescan",
            "settling",
            "shown",
            "detached",
            "detaching",
        ];
        if truths(&self.live, &names).await?.contains(&true) {
            return Ok(true);
        }
        let is_mount = "gateway.session_history_mount:is_history_mount";
        let is_mount: Value = self.owner.function(is_mount, [&self.live]).await?;
        if is_true(&is_mount)
            || self.live.call("mutation_lock.locked", ()).await?
            || self.live.call("claim_gate.locked", ()).await?
            || self.has_other_work().await?
        {
            return Ok(true);
        }
        for table in ["executing", "pending_closes", "orphan_closes"] {
            let has = format!("{table}.__contains__");
            if self.owner.call(&has, [&self.session]).await? {
                return Ok(true);
            }
        }
        has_review(&self.live).await
    }

    /// Whether the queue of the chat runs. The task that asks does not count.
    async fn has_other_work(&self) -> Step<bool> {
        let is = "operator:is_";
        let task = made("builtins:getattr", &(&self.live, "task"));
        if self.owner.function(is, (&task, Value::Null)).await?
            || self.live.call("task.done", ()).await?
        {
            return Ok(false);
        }
        let own = made("asyncio:current_task", &NONE);
        let is_own: bool = self.owner.function(is, (task, own)).await?;
        Ok(!is_own)
    }

    /// Takes the chat out of the memory when nothing needs it. A message that comes later brings it back.
    async fn retire(&self, target: &Value) -> Step<bool> {
        let Self {
            owner,
            session,
            live,
        } = self;
        if self.is_needed().await? {
            return Ok(false);
        }
        let is_busy = "gateway.session_viewer_close:_busy";
        let is_busy: Value = owner.function(is_busy, (owner, session, target)).await?;
        if is_true(&is_busy) {
            return Ok(false);
        }
        owner.call::<()>("sessions.__delitem__", [session]).await?;
        let known = (session, Value::Null);
        owner.call::<Value>("launch_sources.pop", known).await?;
        let route: Value = live.field("route").await?;
        owner.put("retired_routes", session, route).await?;
        if self.app().await?.as_deref() == Some("local") {
            owner.call::<()>("retired_local.add", [session]).await?;
        }
        Ok(true)
    }

    /// The queue of the chat is empty. A chat of the API leaves now. A local one leaves when it is closed and no turn
    /// ran after that.
    async fn retire_at_idle(&self) -> Step<bool> {
        match self.app().await?.as_deref() {
            Some("api_server") => {
                let target = self.api_target().await?;
                self.retire(&target).await
            }
            Some("local") => {
                let Some(stamp) = self.live.child("closed_stamp").await? else {
                    return Ok(false);
                };
                let run = self.live.part("event_stream.execution").await?;
                let stamp = stamp.part_of("__getitem__", [0]).await?;
                if !stamp.same(&run).await? {
                    return Ok(false);
                }
                let target = target_of(&self.owner, &self.session).await?;
                self.retire(&target).await
            }
            _ => Ok(false),
        }
    }

    async fn api_target(&self) -> Step<Value> {
        let profile: Value = self.owner.field("profile_id").await?;
        let near = made(
            "gateway.session_contract:SessionRef",
            &(profile, &self.session),
        );
        self.owner.call("physical_target", [near]).await
    }
}

/// Whether the agent still looks at this chat in the background, for `/refine`.
async fn has_review(live: &Live<'_>) -> Step<bool> {
    let Some(run) = live
        .part("review")
        .await?
        .child("_background_review_run")
        .await?
    else {
        return Ok(false);
    };
    Ok(!run.says("request_done.is_set", ()).await?)
}

/// Brings a chat back from the database. A deleted chat stays away.
async fn restore(owner: &Live<'_>, session: &Value) -> Step<()> {
    if owner.call("sessions.__contains__", [session]).await? {
        return Ok(());
    }
    if owner.call("retired_local.__contains__", [session]).await? {
        let restore = "gateway.session_local_recovery:restore_local_session";
        owner.made_by(restore, (owner, session)).await?;
    } else {
        let restore = "gateway.session_api:restore_api_session";
        if let Err(error) = owner.made_by(restore, (owner, session)).await {
            let refused = ["persistence.core.errors:AuthorityRefusal"];
            return if is_a(owner, &error, &refused).await? {
                Ok(())
            } else {
                Err(error)
            };
        }
    }
    let touch = "gateway.session_retirement:touch_restored";
    owner.function(touch, (owner, session)).await
}

/// A chat that came back stays for `wait` seconds after its last use. A list of all chats does not count as a use.
async fn keep_for_now(owner: &Live<'_>, session: &Value, wait: f64, is_listing: bool) -> Step<()> {
    let Some(live) = owner.make("sessions.get", [session]).await? else {
        return Ok(());
    };
    let Some(retired) = owner.child("retired_routes").await? else {
        return Ok(());
    };
    if !retired.call::<bool>("__contains__", [session]).await? {
        return Ok(());
    }
    let clock = match owner.made_by("asyncio:get_running_loop", ()).await {
        Ok(Some(clock)) => clock,
        // Another thread asks. The next use on the event loop starts the time.
        Err(error) if !is_a(owner, &error, &["builtins:RuntimeError"]).await? => return Err(error),
        _ => return Ok(()),
    };
    if let Some(timer) = live.child("retire_timer").await? {
        if is_listing {
            return Ok(());
        }
        timer.call::<()>("cancel", ()).await?;
    }
    let retire = Object::name("gateway.session_retirement:_retire_restored");
    let known = (wait, retire, owner, session, &live);
    let timer = clock.make("call_later", known).await?;
    live.set("retire_timer", timer).await
}

/// Forgets a deleted chat that was not in the memory: its agent, its rules, and its source at the local adapter.
async fn forget(owner: &Live<'_>, session: &Value) -> Step<()> {
    let is_local: bool = owner.call("retired_local.__contains__", [session]).await?;
    owner.call::<()>("retired_local.discard", [session]).await?;
    let known = (session, Value::Null);
    let route: Value = owner.call("retired_routes.pop", known).await?;
    if route.is_null() {
        return Ok(());
    }
    let gateway = owner.part("runner").await?;
    if let Some(evict) = gateway.method("_evict_cached_agent").await? {
        evict.call::<Value>("", [&route]).await?;
    }
    if !is_local {
        return Ok(());
    }
    let adapters = "gateway.session_local_recovery:local_adapter_map";
    let app = owner.other("gateway.config:Platform.LOCAL");
    let Some(adapters) = owner.made_by(adapters, [owner]).await? else {
        return Ok(());
    };
    if let Some(local) = adapters.make("get", [app]).await?
        && let Some(saved) = local.make("sources.get", [session]).await?
    {
        let source = saved.item(0).await?;
        local.call::<Value>("forget", (source, route)).await?;
    }
    Ok(())
}
