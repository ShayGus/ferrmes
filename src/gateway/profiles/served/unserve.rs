//! How a gateway that runs stops to serve a profile. All of it happens in the scope of that profile, so no step can use
//! the secrets of another one.

use serde_json::{Value, json};

use super::{
    SERVED, SIGNATURES, TO_THREAD, and_then_always, dict_in, dict_or_new, own, path, quiet,
};
use crate::gateway::{
    profiles::http::{ask, later, made},
    python::str_of,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const HELD: &str = "_secondary_held_claims";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[Rule::flow(
    "gateway.run_profile_reconcile:GatewayProfileReconcileMixin._unserve_profile",
    &[],
    |call| {
        Box::pin(async move {
            let name = call.get("name")?;
            let leaving = Leaving {
                call: &call,
                own: own(&call),
                name,
                home: path(Object::argument("home")),
            };
            Some(Answer::result(leaving.go().await))
        })
    },
)
.in_step()];

/// A profile that the gateway stops to serve.
struct Leaving<'a> {
    call: &'a Call,
    own: Live<'a>,
    name: String,
    home: Value,
}

impl Leaving<'_> {
    async fn go(&self) -> Result<Value, HermesError> {
        let (call, own, name) = (self.call, &self.own, &self.name);
        let is_over = if own.child("session_authorities").await?.is_none() {
            true
        } else {
            let end = "gateway.run_runtime:unserve_profile_runtime";
            let Truth(is_over) = ask(call, end, json!([own, self.home])).await?;
            is_over
        };
        self.cancel_reconnects().await?;
        let scope = Live::name(call, "gateway.run:_profile_runtime_scope");
        let work = async {
            let count = self.stop_bots().await?;
            self.forget().await?;
            if !is_over {
                // Some work can still write to this home, so the home stays taken until this program ends.
                tracing::error!(
                    "[MULTIPLEX] Profile '{name}' unrouted, but a turn outlived its Stop; ownership retained"
                );
                return Ok(());
            }
            // The home comes last: the program that removes the profile deletes the files as soon as it is free.
            and_then_always(self.close(), async {
                let free = "gateway.run_runtime:release_profile_home";
                ask::<Value>(call, free, json!([own, Object::argument("home")])).await?;
                Ok(())
            })
            .await?;
            tracing::info!(
                "[MULTIPLEX] Profile '{name}' unserved — {count} adapter(s) stopped and unrouted"
            );
            Ok(())
        };
        let no_secrets = json!({"hydrate_secrets": false});
        scope
            .within_named("", [&self.home], no_secrets, work)
            .await?;
        Ok(Value::Null)
    }

    /// While a task ends, the profile has a mark, so nothing starts another one.
    async fn cancel_reconnects(&self) -> Result<(), HermesError> {
        let own = &self.own;
        let waiting = dict_or_new(own, "_profile_failed_platforms").await?;
        let waiting = later(waiting, "pop", json!([self.name, {}]), json!({}));
        let waiting = own
            .other("builtins:list")
            .part_of("", [later(waiting, "values", json!([]), json!({}))])
            .await?;
        let mut tasks = Vec::new();
        for place in 0..waiting.length().await? {
            if let Some(task) = waiting.item(place).await?
                && task.is_one_of(&["asyncio:Task"]).await?
                && !task.call::<bool>("done", ()).await?
            {
                tasks.push(task);
            }
        }
        let marks = "_retiring_profiles";
        if own.child(marks).await?.is_none() {
            let set = own.other("builtins:set").part_of("", ()).await?;
            own.set(marks, set).await?;
        }
        let marks = own.part(marks).await?;
        marks.call::<Value>("add", [&self.name]).await?;
        let end = async {
            for task in &tasks {
                task.call::<Value>("cancel", ()).await?;
            }
            if !tasks.is_empty() {
                let limit: Value = own.call("_adapter_disconnect_timeout_secs", ()).await?;
                let wait = own.other("asyncio:wait");
                wait.make_named("", [&tasks], json!({"timeout": limit}))
                    .await?;
            }
            Ok(())
        };
        and_then_always(end, async {
            marks.call::<Value>("discard", [&self.name]).await?;
            Ok(())
        })
        .await
    }

    /// Each bot stays taken until it is down. The result is the number of the bots.
    async fn stop_bots(&self) -> Result<usize, HermesError> {
        let (own, name) = (&self.own, &self.name);
        let bots = dict_or_new(own, "_profile_adapters").await?;
        let bots = later(bots, "pop", json!([name, {}]), json!({}));
        let bots = own
            .other("builtins:list")
            .part_of("", [later(bots, "items", json!([]), json!({}))])
            .await?;
        let mut all = Vec::new();
        for place in 0..bots.length().await? {
            if let Some(bot) = bots.item(place).await?
                && let (Some(app), Some(adapter)) = (bot.item(0).await?, bot.item(1).await?)
            {
                all.push((app, adapter));
            }
        }
        for (app, adapter) in &all {
            let claims = own.make("_adapter_claims", json!([app, adapter])).await?;
            let hold = json!([name, app, adapter, claims]);
            own.call::<Value>("_hold_secondary_claims", hold).await?;
        }
        let stop = async {
            for (app, adapter) in &all {
                let named = json!({"profile": name});
                let args = json!([adapter, app]);
                own.call_named::<Value>("_bounded_adapter_teardown", args, named)
                    .await?;
                let free = json!([name, app, adapter]);
                own.call::<Value>("_release_secondary_claims", free).await?;
            }
            Ok(())
        };
        and_then_always(stop, self.free(&all)).await?;
        Ok(all.len())
    }

    /// A bot that another step takes down keeps its token until that step ends. It moves to another list, so that a new
    /// profile with this name does not find it.
    async fn free(&self, stopped: &[(Live<'_>, Live<'_>)]) -> Result<(), HermesError> {
        let own = &self.own;
        let all = dict_or_new(own, HELD).await?;
        let keys = own.other("builtins:list").part_of("", [&all]).await?;
        for place in 0..keys.length().await? {
            let Some(key) = keys.item(place).await? else {
                continue;
            };
            if key.value::<Value>(0).await? != self.name {
                continue;
            }
            let entry = all.part_of("pop", [&key]).await?;
            let Some(owner) = entry.item(0).await? else {
                continue;
            };
            let mut is_stopped = owner.is_one_of(&["asyncio:Future"]).await?;
            for (_, adapter) in stopped {
                is_stopped = is_stopped || owner.same(adapter).await?;
            }
            if !is_stopped {
                let list = dict_in(own, "_teardown_held_claims").await?;
                let number = made("builtins:id", json!([owner]));
                let moved = Tuple {
                    items: (&owner, &key, entry.item(1).await?),
                };
                list.call::<Value>("__setitem__", json!([number, moved]))
                    .await?;
            }
        }
        Ok(())
    }

    /// The gateway forgets what it knew of the profile.
    async fn forget(&self) -> Result<(), HermesError> {
        let (own, name) = (&self.own, &self.name);
        let write = own.other("gateway.run:_write_runtime_status_quiet");
        write
            .call_named::<Value>("", (), json!({"drop_profile_platforms": name}))
            .await?;
        for field in [
            "pairing_stores",
            "_busy_text_modes_by_profile",
            "_busy_input_modes_by_profile",
            "_busy_text_timing_by_profile",
            "_human_delay_by_profile",
            "_profile_configs",
            "_profile_bot_platforms",
            SERVED,
            SIGNATURES,
        ] {
            if let Some(dict) = own.child(field).await?
                && dict.is_one_of(&["builtins:dict"]).await?
            {
                dict.call::<Value>("pop", json!([name, null])).await?;
            }
        }
        let prefix = "gateway.session:_session_key_namespace";
        let prefix: String = ask(self.call, prefix, json!([name])).await?;
        let chats = dict_or_new(own, "_agent_cache").await?;
        let chats: Vec<Value> = ask(self.call, "builtins:list", json!([chats])).await?;
        for key in chats {
            if str_of(&key).starts_with(&format!("{prefix}:")) {
                quiet(own.call::<Value>("_evict_cached_agent", [&key]), |error| {
                    let kind = error.class_name();
                    tracing::debug!("agent eviction failed for {}: {kind}", str_of(&key));
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Closes the files that this program has open in the home: the storage, the memory, the log, and the log of the
    /// servers for tools. The last two can wait for another program, so they have their own thread.
    async fn close(&self) -> Result<(), HermesError> {
        let (call, home) = (self.call, &self.home);
        let failed = |what: &'static str| {
            move |error: &HermesError| {
                let kind = error.class_name();
                tracing::debug!("{what} failed: {kind}");
            }
        };
        let close = "persistence_assembly:close_stores_under";
        let close = ask::<Value>(call, close, json!([home]));
        quiet(close, failed("profile store release")).await?;
        let memory = async {
            let load = Live::name(call, "plugins.memory:import_provider_module");
            let module = load.part_of("", ["holographic", "store"]).await?;
            module
                .call::<Value>("MemoryStore.release_all_under", [home])
                .await
        };
        quiet(memory, failed("memory-store release")).await?;
        let thread = Live::name(call, TO_THREAD);
        let servers = async {
            let key: Value = ask(call, "hermes_constants:hermes_home_key", json!([home])).await?;
            let stop = [Object::name("tools.mcp.runtime:shutdown_mcp_servers")];
            thread
                .call_named::<Value>("", stop, json!({"scope": key}))
                .await
        };
        quiet(servers, failed("scoped MCP shutdown")).await?;
        let log = Object::name("hermes_logging:release_profile_log_handlers");
        let log = thread.call::<Value>("", json!([log, home]));
        quiet(log, failed("profile log handler release")).await?;
        Ok(())
    }
}
