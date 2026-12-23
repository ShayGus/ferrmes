//! `/stop`: it ends the work of the agent in this chat, and the programs that the agent started here.

use std::collections::{BTreeSet, HashMap};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{
    agents::is_starting,
    command::Place,
    loose::{Items, text},
    step::{Step, except},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{Set, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_stop_command",
        stop
    ),
    function!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._revoke_slash_confirm_for_stop",
        |call| {
            let questions = Questions::of(&call);
            let keys: Items<Option<String>> = call.get("keys")?;
            let keys: Vec<_> = keys.into_vec().into_iter().flatten().collect();
            let known: Option<HashMap<String, Value>> = call.get("expected_ids")?;
            questions.drop_all(&keys, known.as_ref()).await
        }
    ),
];

/// The questions about a command, such as "reload now?", that the sender of `/stop` can answer.
struct Questions<'a> {
    gateway: Live<'a>,
    event: Live<'a>,
}

impl<'a> Questions<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            gateway: Live::argument(call, "self"),
            event: Live::argument(call, "event"),
        }
    }

    /// The keys that this `/stop` did not look at before, each one once.
    async fn new_keys<'k>(&self, keys: &'k [String]) -> Step<Vec<&'k String>> {
        let seen: Items<String> = self.event.field("_stop_revoked_confirm_keys").await?;
        let mut seen: BTreeSet<_> = seen.into_vec().into_iter().collect();
        let is_new = |key: &&String| !key.is_empty() && seen.insert((*key).clone());
        Ok(keys.iter().filter(is_new).collect())
    }

    /// The question that is open in the chat. `None` is also one that the sender cannot answer.
    async fn open(&self, key: &str) -> Step<Option<Value>> {
        let question: Option<HashMap<String, Value>> = self
            .gateway
            .function("approval.slash_confirm:get_pending", [key])
            .await?;
        let Some(question) = question.filter(|question| !question.is_empty()) else {
            return Ok(None);
        };
        let id = question.get("confirm_id").cloned().unwrap_or_default();
        if let Some(refused) = self.gateway.child("_refused_slash_confirm").await? {
            let id = if is_true(&id) { id.clone() } else { "".into() };
            let refused: Value = refused.call("", (&self.event, key, id)).await?;
            if is_true(&refused) {
                return Ok(None);
            }
        }
        Ok(Some(id))
    }

    /// The questions that are open now. Nothing is dropped.
    async fn list(&self, keys: &[String]) -> Step<HashMap<String, Value>> {
        let mut open = HashMap::new();
        for key in self.new_keys(keys).await? {
            if let Some(id) = self.open(key).await?.filter(is_true) {
                open.insert(key.clone(), id);
            }
        }
        Ok(open)
    }

    /// Drops the questions, and says whether there was one. With `known`, only these questions: another one can
    /// have come while `/stop` waited. Each key is looked at once.
    async fn drop_all(
        &self,
        keys: &[String],
        known: Option<&HashMap<String, Value>>,
    ) -> Step<bool> {
        let mut is_dropped = false;
        for key in self.new_keys(keys).await? {
            self.event
                .call::<Value>("_stop_revoked_confirm_keys.add", [key])
                .await?;
            let id = match known {
                Some(known) => known.get(key).filter(|id| is_true(id)).cloned(),
                None => self.open(key).await?,
            };
            let Some(id) = id else { continue };
            let clear = self.gateway.other("approval.slash_confirm:clear");
            let cleared: Value = clear
                .call_named("", [key], json!({"confirm_id": id}))
                .await?;
            is_dropped |= is_true(&cleared);
        }
        Ok(is_dropped)
    }
}

/// An agent that works, and the chat that it works for. It is still the same run when both are the same.
struct Run<'a> {
    agent: Live<'a>,
    chat: Option<Value>,
}

/// One `/stop`.
struct Stop<'p, 'a> {
    place: &'p Place<'a>,
    gateway: &'p Live<'a>,
}

async fn stop(place: &Place<'_>) -> Step<Value> {
    // The person can use the command, so the app can end the answer that it writes now.
    place.event().call::<Value>("accept_interrupt", ()).await?;
    let gateway = &place.gateway;
    Stop { place, gateway }.run().await
}

impl<'a> Stop<'_, 'a> {
    async fn run(&self) -> Step<Value> {
        let Self { place, gateway } = self;
        let source = &place.source;
        let questions = Questions {
            gateway: (*gateway).clone(),
            event: place.event(),
        };
        let first_key: String = place.ask("_session_key_for_source", [source]).await?;
        let first_run_key: String = self
            .function("chat_running_key", (gateway, &first_key))
            .await?;
        let mut keys = vec![first_key.clone(), first_run_key.clone()];
        let near = self.others(&first_key).await?;
        let near = self.keys("_chat_scoped_run_keys", near.as_ref()).await?;
        // Before the first wait: a question or a run that comes later is not one that the person means.
        let all: Vec<_> = [keys.as_slice(), &near].concat();
        let open = questions.list(&all).await?;
        let mut runs = HashMap::new();
        for key in &near {
            if let Some(run) = self.run_of(key).await? {
                runs.insert(key.clone(), run);
            }
        }
        let mut later = HashMap::new();
        if !near.is_empty() && self.is_allowed().await? {
            if self.agent(&first_run_key).await?.is_none() {
                keys.extend(near);
            } else {
                later = open.clone();
                later.retain(|key, _| near.contains(key) && !keys.contains(key));
            }
        }
        let is_dropped = questions.drop_all(&keys, Some(&open)).await?;
        let chat = place.chat().await?;
        let key: String = chat.entry.field("session_key").await?;
        // A turn that a desktop app started keeps its own key.
        let run_key: String = self
            .function("chat_running_key", (gateway, &key, &chat.entry))
            .await?;
        // Before the next wait: a program that a later turn starts goes on.
        let agent = self.agent(&run_key).await?;
        let agent_chat = match &agent {
            Some(agent) => agent.known_field::<Value>("session_id").await?,
            None => None,
        };
        let mut programs = self
            .programs(&[&key, &run_key], &[Some(&chat.id), agent_chat.as_ref()])
            .await?;
        let arrival: Option<Value> = place.event().known_field("_relay_arrival").await?;
        gateway
            .call_named::<Value>("_hm_stop_owner_turn", [&key], json!({"arrival": arrival}))
            .await?;
        if let Some(agent) = self.agent(&run_key).await? {
            // The lock of the chat goes too, because an agent that hangs would keep it.
            if is_starting(&agent).await? {
                self.end(&run_key, "stop_command_pending").await?;
                tracing::info!("STOP (pending) for session {run_key} — sentinel cleared");
                return self.answer("gateway.stop.stopped_pending", &programs).await;
            }
            self.end(&run_key, "stop_command_handler").await?;
            return self.answer("gateway.stop.stopped", &programs).await;
        }
        let near = self.end_near(&key, runs, &later, &questions, &mut programs);
        if near.await? {
            return self.answer("gateway.stop.stopped", &programs).await;
        }
        let named = json!({
            "session_key": key, "reason": "stop_command",
            "parent_session_id": text(&chat.id),
        });
        let helpers: Value = gateway
            .other("agent.subagents.background:interrupt_for_session")
            .call_named("", (), named)
            .await?;
        let killed = self.kill(&programs).await?;
        if killed != 0 || is_true(&helpers) || is_dropped {
            return self.stopped("gateway.stop.stopped", killed).await;
        }
        self.clear_typing().await?;
        Ok(place
            .text("gateway.stop.no_active", json!({}))
            .await?
            .into())
    }

    /// Calls a function by its name in the module of the command.
    async fn function<T: DeserializeOwned>(&self, name: &str, args: impl Serialize) -> Step<T> {
        let name = format!("gateway.slash_commands:{name}");
        self.place.function(&name, args).await
    }

    async fn agent(&self, key: &str) -> Step<Option<Live<'a>>> {
        self.gateway.make("_running_agents.get", [key]).await
    }

    async fn run_of(&self, key: &str) -> Step<Option<Run<'a>>> {
        let Some(agent) = self.agent(key).await? else {
            return Ok(None);
        };
        let chat = agent.known_field("session_id").await?;
        Ok(Some(Run { agent, chat }))
    }

    async fn is_allowed(&self) -> Step<bool> {
        let source = [&self.place.source];
        let is_allowed: Value = self.place.ask("_authorize_source_prepared", source).await?;
        Ok(is_true(&is_allowed))
    }

    /// The other runs in the same chat of the app. Their key can have another form than that of the person.
    async fn others(&self, key: &str) -> Step<Option<Live<'a>>> {
        let args = (&self.place.source, key);
        self.gateway.make("_same_chat_runs", args).await
    }

    /// The keys of some of these runs. The method of the gateway says which ones.
    async fn keys(&self, method: &str, runs: Option<&Live<'a>>) -> Step<Vec<String>> {
        let args = (&self.place.source, runs);
        let keys: Items<String> = self.gateway.call(method, args).await?;
        Ok(keys.into_vec())
    }

    /// Ends the runs of the same chat that have another key. All of them end: "Stopped" is wrong when one goes on.
    async fn end_near(
        &self,
        key: &str,
        mut runs: HashMap<String, Run<'a>>,
        questions_there: &HashMap<String, Value>,
        questions: &Questions<'_>,
        programs: &mut Vec<String>,
    ) -> Step<bool> {
        let others = self.others(key).await?;
        let in_thread = self
            .keys("_sibling_thread_run_keys", others.as_ref())
            .await?;
        let in_chat = self.keys("_chat_scoped_run_keys", others.as_ref()).await?;
        let reason = if in_chat == in_thread {
            "stop_command_thread_sibling"
        } else {
            "stop_command_chat_scope"
        };
        for key in &in_chat {
            if !runs.contains_key(key)
                && let Some(run) = self.run_of(key).await?
            {
                runs.insert(key.clone(), run);
            }
        }
        if in_chat.is_empty() || !self.is_allowed().await? {
            return Ok(false);
        }
        let mut live = Vec::new();
        for key in in_chat {
            if self.is_same_run(&key, &runs).await? {
                live.push(key);
            }
        }
        if live.is_empty() {
            return Ok(false);
        }
        if !questions_there.is_empty() {
            questions.drop_all(&live, Some(questions_there)).await?;
        }
        let keys: Vec<_> = live.iter().collect();
        programs.extend(self.programs(&keys, &[]).await?);
        let mut ended = Vec::new();
        for key in live {
            if self.is_same_run(&key, &runs).await? {
                self.end(&key, reason).await?;
                ended.push(key);
            }
        }
        if ended.is_empty() {
            return Ok(false);
        }
        let (count, names) = (ended.len(), ended.join(", "));
        tracing::info!("STOP ({reason}) by {key} — interrupted {count} run(s): {names}");
        Ok(true)
    }

    async fn is_same_run(&self, key: &str, runs: &HashMap<String, Run<'a>>) -> Step<bool> {
        let (Some(run), Some(now)) = (runs.get(key), self.run_of(key).await?) else {
            return Ok(false);
        };
        Ok(run.chat == now.chat && run.agent.same(&now.agent).await?)
    }

    async fn end(&self, key: &str, reason: &str) -> Step<()> {
        let why = self.gateway.other("gateway.run:_INTERRUPT_REASON_STOP");
        let named = json!({"interrupt_reason": why, "invalidation_reason": reason});
        let args = (key, &self.place.source);
        self.gateway
            .call_named::<Value>("_interrupt_and_clear_session", args, named)
            .await?;
        Ok(())
    }

    /// The programs that the agent of these chats started and that run now.
    async fn programs(&self, keys: &[&String], chats: &[Option<&Value>]) -> Step<Vec<String>> {
        let find = "gateway.stop_processes:chat_process_ids";
        let programs: Items<String> = self.place.function(find, (keys, chats)).await?;
        Ok(programs.into_vec())
    }

    async fn kill(&self, programs: &[String]) -> Step<i64> {
        let items = programs.iter().collect();
        let programs = Set {
            items,
            is_frozen: true,
        };
        let kill = "gateway.stop_processes:stop_chat_processes";
        self.place.function(kill, [programs]).await
    }

    async fn stopped(&self, key: &str, killed: i64) -> Step<Value> {
        let reply = "gateway.stop_processes:stopped_reply";
        let reply = self.gateway.made_by(reply, (key, killed)).await?;
        Ok(json!(reply))
    }

    async fn answer(&self, key: &str, programs: &[String]) -> Step<Value> {
        self.stopped(key, self.kill(programs).await?).await
    }

    /// The app can still show "is thinking...", for example after a restart. It goes away with `/stop`.
    async fn clear_typing(&self) -> Step<()> {
        let Self { place, gateway } = self;
        let clear = async {
            let app = &place.from.platform;
            let app = gateway.make("adapters.get", [app]).await?;
            let Some(app) = app else { return Ok(()) };
            let Some(stop) = app.child("_stop_typing_with_metadata").await? else {
                return Ok(());
            };
            let metadata: Value = place.ask("_reply_metadata", [place.event()]).await?;
            stop.call::<Value>("", (&place.from.chat_id, metadata))
                .await
                .map(drop)
        };
        if except(clear.await)?.is_err() {
            tracing::debug!("Failed to clear typing on /stop with no active agent");
        }
        Ok(())
    }
}
