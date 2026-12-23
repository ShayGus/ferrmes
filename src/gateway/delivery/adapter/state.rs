//! Whether the app is connected, and why it is not. Other programs read this in the status file of the gateway.

use serde_json::{Map, Value, json};

use super::{Result, caught, change, is_true, kept, objects::put, shown, tag};
use crate::gateway::{
    delivery::values::dictionary,
    rules::{
        Call, Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const DEGRADED_CODE: &str = "DEGRADED_STATUS_CODE";
const DEGRADED_TEXT: &str = "DEGRADED_STATUS_MESSAGE";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:_lazy_attr",
        &[],
        |call, name: String| async {
            let object = Live::argument(call, "obj");
            if let Some(value) = object.child(&name).await? {
                return Ok(Some(value));
            }
            let value = object.given("factory").make("", ()).await?;
            object.set(&name, &value).await?;
            Ok(value)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.set_status_text",
        &[],
        |call, chat_id: Value, text: Value| async {
            let this = Live::argument(call, "self");
            let texts = kept(&this, "_status_text", "builtins:dict").await?;
            let chat = shown(&chat_id);
            if is_true(&text) {
                put(&texts, &chat, text).await
            } else {
                texts.run("pop", (chat, ())).await
            }
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.send_path_degraded",
        &[],
        |_call| false
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._mark_connected",
        &[],
        |call, listener_base: Value| async {
            let fields = json!({
                "_running": true, "_fatal_error_code": null, "_fatal_error_message": null,
                "_fatal_error_retryable": true,
            });
            change(call, fields).await?;
            let this = Live::argument(call, "self");
            if this.is_on("send_path_degraded").await? {
                return this.run("_mark_degraded", ()).await;
            }
            let address = if is_true(&listener_base) {
                Some(listener_base)
            } else {
                this.known_field("_bound_listener_base").await?
            };
            let state = json!({
                "platform_state": "connected", "error_code": null, "error_message": null, "listener_base": address,
            });
            this.run_named("_write_runtime_status_safe", ["connected"], state)
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._mark_degraded",
        &[DEGRADED_CODE, DEGRADED_TEXT],
        |call| async {
            let state = json!({
                "platform_state": "retrying",
                "error_code": call.need::<Value>(DEGRADED_CODE),
                "error_message": call.need::<Value>(DEGRADED_TEXT),
            });
            Live::argument(call, "self")
                .run_named("_write_runtime_status_safe", ["connected_degraded"], state)
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._mark_disconnected",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            change(call, json!({"_running": false})).await?;
            if this.is_on("has_fatal_error").await? {
                return Ok(());
            }
            let state = json!({
                "platform_state": "disconnected", "error_code": null, "error_message": null,
            });
            this.run_named("_write_runtime_status_safe", ["disconnected"], state)
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._set_fatal_error",
        &[],
        |call, code: Value, message: Value, retryable: Value| async {
            let fields = json!({
                "_running": false, "_fatal_error_code": code, "_fatal_error_message": message,
                "_fatal_error_retryable": retryable,
            });
            change(call, fields).await?;
            let state = json!({
                "platform_state": "fatal", "error_code": code, "error_message": message,
            });
            Live::argument(call, "self")
                .run_named("_write_runtime_status_safe", ["fatal"], state)
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._write_runtime_status_safe",
        &[],
        |call, context: Value, kwargs: Dict| async {
            write_state(&Live::argument(call, "self"), &context, kwargs.0).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._notify_fatal_error",
        &[],
        |call| async { tell_failure(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._acquire_platform_lock",
        &[],
        |call, scope: Value, identity: Value, resource_desc: Value| async {
            let lock = Lock {
                call,
                this: Live::argument(call, "self"),
                what: shown(&resource_desc),
                scope,
                identity,
            };
            lock.take().await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._release_platform_lock",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let identity: Option<Value> = this.known_field("_platform_lock_identity").await?;
            let Some(identity) = identity.filter(is_true) else {
                return Ok(());
            };
            let scope: Value = this.field("_platform_lock_scope").await?;
            let release = "gateway.status_scoped_locks:release_scoped_lock";
            this.function::<Value>(release, (scope, identity)).await?;
            change(call, json!({"_platform_lock_identity": null})).await
        }
    ),
];

/// Writes the state to the status file. A problem with the file only gives a line in the log: the first of its kind is
/// a warning.
async fn write_state(this: &Live<'_>, what: &Value, mut state: Map<String, Value>) -> Result<()> {
    let platform = "platform.value";
    let work = async {
        let key: Option<Value> = this.known_field("_runtime_status_platform_key").await?;
        let key = match key.filter(is_true) {
            Some(key) => key,
            None => this.field(platform).await?,
        };
        state.insert("platform".to_owned(), key);
        let publish = this.other("gateway.status:publish_runtime_status");
        publish
            .call_named::<Value>("", (), Value::Object(state))
            .await
    };
    let Err(error) = caught(work.await)? else {
        return Ok(());
    };
    let logged = kept(this, "_status_write_logged", "builtins:set").await?;
    let platform: Value = this.field(platform).await?;
    let problem = [Tuple {
        items: (&platform, what),
    }];
    let is_known: bool = logged.call("__contains__", &problem).await?;
    logged.run("add", problem).await?;
    let (what, platform, error) = (shown(what), shown(&platform), error.text());
    let line = format!("Failed to write runtime status ({what}) for {platform}: {error}");
    if is_known {
        tracing::debug!("{line}");
    } else {
        tracing::warn!("{line} (further failures at debug level)");
    }
    Ok(())
}

/// Tells the gateway that the app stopped. The gateway then disconnects the app, and this can cancel the task that waits
/// here. The work of the gateway goes on without it.
async fn tell_failure(this: &Live<'_>) -> Result<()> {
    let Some(handler) = this.child("_fatal_error_handler").await? else {
        return Ok(());
    };
    let Some(work) = handler.later("", [this]).await? else {
        return Ok(());
    };
    let is_coroutine: bool = this.function("asyncio:iscoroutine", [&work]).await?;
    if !is_coroutine {
        return Ok(());
    }
    let start = this.other("asyncio:ensure_future");
    let Some(task) = start.later("", [&work]).await? else {
        return Ok(());
    };
    // Python forgets a task that nobody holds.
    let tasks = kept(this, "_detached_fatal_tasks", "builtins:set").await?;
    tasks.run("add", [&task]).await?;
    let forget = tasks.part("discard").await?;
    task.run("add_done_callback", [forget]).await?;
    let done = this.function::<Value>("asyncio:shield", [&task]).await;
    if let Err(error) = &done
        && error.is_cancel()
        && !task.call::<bool>("done", ()).await?
    {
        let read = this.other("gateway.platforms.base:_consume_detached_handler_exception");
        task.run("add_done_callback", [read]).await?;
    }
    done.map(drop)
}

/// The lock that keeps two gateways from using the same account of an app.
struct Lock<'a> {
    call: &'a Call,
    this: Live<'a>,
    /// The kind of account, such as `telegram-bot-token`.
    scope: Value,
    /// The account.
    identity: Value,
    /// The account in words for a person.
    what: String,
}

impl Lock<'_> {
    async fn take(&self) -> Result<bool> {
        let fields = json!({
            "_platform_lock_scope": self.scope, "_platform_lock_identity": self.identity,
        });
        change(self.call, fields).await?;
        let (is_mine, mut owner) = match self.try_once().await {
            Err(error) if error.is("gateway.status_lock_dir:ScopedLockDirUnusable") => {
                change(self.call, json!({"_platform_lock_identity": null})).await?;
                let folder = error.field("filename");
                let repair = "gateway.platforms.base:unusable_dir_remedy";
                let repair: String = self.this.function(repair, [folder]).await?;
                let (what, folder) = (&self.what, shown(folder));
                let text = format!(
                    "{what} lock cannot be taken: the gateway lock directory {folder} is not usable by this user \
                     (likely created by an elevated Hermes). To repair, {repair}; the gateway retries on its own."
                );
                self.fail("lock_dir_unusable", &text).await?;
                return Ok(false);
            }
            result => result?,
        };
        if is_mine {
            return Ok(true);
        }
        if self.may_take_over().await? && dictionary(&owner).is_some() {
            // This is the only try to stop the other gateway, also when it fails.
            let fields = json!({
                "_platform_lock_takeover_allowed": false, "_platform_lock_takeover_attempted": true,
            });
            change(self.call, fields).await?;
            let stop = "gateway.status:take_over_scoped_lock_holder";
            let stopped: Option<i64> = self.this.function(stop, [&owner]).await?;
            if let Some(process) = stopped {
                let (tag, what) = (tag(&self.this).await?, &self.what);
                tracing::warn!(
                    "{tag} {what} was held by gateway PID {process} — explicit --replace handoff completed"
                );
                let is_mine;
                (is_mine, owner) = self.try_once().await?;
                if is_mine {
                    tracing::info!("{tag} Acquired {what} after taking over PID {process}");
                    return Ok(true);
                }
            }
        }
        let explain = "gateway.status_scoped_locks:scoped_lock_conflict";
        let explained = self.this.function(explain, (owner, &self.what)).await?;
        let Tuple {
            items: (text, is_same_home),
        }: Tuple<(String, bool)> = explained;
        let line = format!("{} {text}", tag(&self.this).await?);
        if is_same_home {
            tracing::warn!("{line}");
        } else {
            tracing::error!("{line}");
        }
        let code = format!("{}_lock", shown(&self.scope));
        let known = json!({"_platform_lock_own_home_code": is_same_home.then_some(&code)});
        change(self.call, known).await?;
        self.fail(&code, &text).await?;
        Ok(false)
    }

    /// Whether the lock is ours now, and who has it if not.
    async fn try_once(&self) -> Result<(bool, Value)> {
        let platform: Value = self.this.field("platform.value").await?;
        let about = json!({"metadata": {"platform": platform}});
        let take = self.this.other("gateway.status:acquire_scoped_lock");
        let taken: Tuple<(Value, Value)> = take
            .call_named("", (&self.scope, &self.identity), about)
            .await?;
        let (is_mine, owner) = taken.items;
        Ok((is_true(&is_mine), owner))
    }

    async fn may_take_over(&self) -> Result<bool> {
        let this = &self.this;
        Ok(this.is_on("_platform_lock_takeover_allowed").await?
            && !this.is_on("_platform_lock_takeover_attempted").await?)
    }

    /// The gateway tries again later.
    async fn fail(&self, code: &str, text: &str) -> Result<()> {
        let again = json!({"retryable": true});
        self.this
            .run_named("_set_fatal_error", (code, text), again)
            .await
    }
}
