//! Ends chats in memory after they went out of the database.

use serde_json::{Value, json};

use super::{
    loose::Items,
    step::{Step, except, refusal},
};
use crate::gateway::rules::{Answer, HermesError, Rule, live::Live, values::Tuple};

pub(super) const RULES: &[Rule] = &[Rule::flow(
    "gateway.session_mutations:retire_live_sessions",
    &[],
    |call| {
        Box::pin(async move {
            let ids: Items<Value> = call.get("session_ids")?;
            let end = End {
                authority: Live::argument(&call, "authority"),
                all: Live::argument(&call, "session_ids"),
                ids: ids.into_vec(),
            };
            let done = end.run(call.get("require_fence")?).await;
            Some(Answer::result(done.map(|()| Value::Null)))
        })
    },
)];

/// The chats that end.
struct End<'a> {
    authority: Live<'a>,
    /// The same as `ids`, as the object of Python.
    all: Live<'a>,
    ids: Vec<Value>,
}

impl<'a> End<'a> {
    async fn tell(&self, function: &str) -> Step<()> {
        let done = self
            .authority
            .function::<Value>(function, (&self.authority, &self.all));
        done.await.map(drop)
    }

    /// Drops the places, the secrets, the running chats and their agents.
    ///
    /// The places can be in a database that is not that of the chats. It must hear of the end too, or an older copy
    /// of the list brings a place back. With `needs_fence`, the end fails when that does not work, and the client
    /// can send its request again.
    async fn run(&self, needs_fence: bool) -> Step<()> {
        let authority = &self.authority;
        let runner = authority.child("runner").await?;
        let places = match &runner {
            Some(runner) => runner.child("session_store").await?,
            None => None,
        };
        let mut problem = None;
        if let (Some(runner), Some(places)) = (&runner, &places) {
            let args = [&self.all];
            places
                .call::<Value>("retire_runtime_sessions", args)
                .await?;
            if !self.ids.is_empty() {
                if let Err(error) = except(self.fence(runner, places).await)? {
                    tracing::warn!(%error, "could not fence shared routing rows for deleted sessions");
                    problem = Some(error);
                }
                // The places are in `sessions.json` too, until the gateway writes the whole file again.
                let strip = places.child("strip_retired_mirror_routes").await?;
                let can_strip = authority.function("builtins:callable", [&strip]).await?;
                if let Some(strip) = strip.filter(|_| can_strip)
                    && let Err(error) = except(strip.call::<Value>("", [&self.all]).await)?
                {
                    tracing::warn!(%error, "could not strip retired routes from sessions.json");
                }
            }
        }
        self.tell("gateway.session_policy:release_launch_secrets")
            .await?;
        self.tell("gateway.session_policy:release_session_workspaces")
            .await?;
        for id in &self.ids {
            self.end_one(id, runner.as_ref()).await?;
        }
        self.tell("gateway.session_local_mcp:release_editor_mcp")
            .await?;
        self.tell("gateway.session_worker_construct:release_session_prefill")
            .await?;
        // By this name, because the tests of Hermes replace it here.
        self.tell("gateway.session_mutations:release_session_devices")
            .await?;
        match problem {
            Some(error) if needs_fence => Err(refusal("storage_unavailable").because(&error)),
            _ => Ok(()),
        }
    }

    /// Marks the places in the database of the list, when that is another one.
    async fn fence(&self, runner: &Live<'a>, places: &Live<'a>) -> Step<()> {
        let authority = &self.authority;
        let Some(list) = places.child("_routing_persistence").await? else {
            return Ok(());
        };
        let store = authority.part("persistence").await?;
        let scopes = (list.child("scope").await?, store.child("scope").await?);
        if authority.function("operator:eq", scopes).await? {
            return Ok(());
        }
        let profile: Value = match runner.child("session_authorities").await? {
            Some(all) => all.call("profile_name", [authority]).await?,
            None => Value::Null,
        };
        let name = "gateway.session:_session_key_namespace";
        let name: String = authority.function(name, [profile]).await?;
        let Some((_, name)) = name.split_once(':') else {
            return Err(HermesError::new(
                "builtins:IndexError",
                "list index out of range",
            ));
        };
        let ends = "runtime.expiring_retirements";
        let ends = store.make(ends, [&self.all]).await?;
        places
            .call_named::<Value>(
                "fence_retired_routes",
                [&self.all],
                json!({"namespace": name, "expiring": ends}),
            )
            .await
            .map(drop)
    }

    async fn end_one(&self, id: &Value, runner: Option<&Live<'a>>) -> Step<()> {
        let authority = &self.authority;
        let profile: Value = authority.field("profile_id").await?;
        let chat = Tuple {
            items: (profile, id),
        };
        let allow = "agent.subagents.background:allow_for_session";
        authority.function::<Value>(allow, [chat]).await?;
        let lock = "gateway.session_vault_prompt:release_unlocks";
        authority.function::<Value>(lock, [id]).await?;
        let live = authority.make("sessions.pop", (id, Value::Null)).await?;
        let retired = authority.child("retired_routes").await?;
        let Some(live) = live else {
            // The gateway let go of the chat before. Its agent and the rest can still be there.
            if let Some(retired) = retired
                && retired.call("__contains__", [id]).await?
            {
                let forget = "gateway.session_retirement:forget_retired";
                authority.function::<Value>(forget, (authority, id)).await?;
            }
            return Ok(());
        };
        if let Some(retired) = retired {
            retired.call::<Value>("pop", (id, Value::Null)).await?;
        }
        let route: Value = live.field("route").await?;
        if let Some(runner) = runner {
            let evict = runner.child("_evict_cached_agent").await?;
            if let Some(evict) = evict
                && authority.function("builtins:callable", [&evict]).await?
            {
                evict.call::<Value>("", [&route]).await?;
            }
        }
        let forget = "gateway.session_local:forget_live_session";
        authority
            .function::<Value>(forget, (authority, id, &live))
            .await?;
        if live.field::<bool>("detached").await? {
            let places = authority.child("runner.session_store").await?;
            let forget = "gateway.session_detached:drop_owner_hints";
            authority.function::<Value>(forget, (places, route)).await?;
        }
        Ok(())
    }
}
