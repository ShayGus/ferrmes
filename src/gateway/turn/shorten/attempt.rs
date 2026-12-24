//! One try to make a chat shorter, with an agent that only writes the summary.

use serde_json::{Value, json};

use super::{
    super::tools::{plain_name, tell},
    CLOCK, codex, main_file, settings,
};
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
        values::{Object, Tuple, is_true},
    },
};

const HOLD_ENDED: &str = main_file!("HygieneTurnHoldExceeded");
const SILENT: &str = "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_detached_attempt.<locals>.\
                      <lambda>";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_build_agent",
        |call, _hyg_model: Value| async {
            let run = Live::argument(call, "self");
            let login = Live::argument(call, "_hyg_runtime");
            let session: Value = Live::argument(call, "session_entry")
                .field("session_id")
                .await?;
            let row = match except(prompt_of(&run, &session).await)? {
                Ok(prompt) => prompt.map(|prompt| json!({"system_prompt": prompt})),
                Err(error) => {
                    tracing::warn!(
                        "Session hygiene could not restore the system prompt for session {}: {}. Preserving an empty \
                         prompt so the live turn rebuilds it with its configured providers.",
                        str_of(&session),
                        error.text()
                    );
                    None
                }
            };
            let store = run.child("persistence").await?;
            let needs_memory = needs_memory(&run).await?;
            let mut named = Dictionary::or_empty(Some(&login.field("").await?));
            named.update(Dictionary::or_empty(Some(&json!({
                "model": _hyg_model,
                "max_iterations": 4,
                "quiet_mode": true,
                "skip_memory": !needs_memory,
                "enabled_toolsets": ["memory"],
                "session_id": session,
                "persistence": store,
            }))));
            let class = run.other("run_agent:AIAgent");
            let agent = class.part_of_named("", (), named.into()).await?;
            let seed = main_file!("_seed_hygiene_system_prompt");
            run.made_by(seed, (&agent, row)).await?;
            let no_app = Object::name(main_file!("_GATEWAY_HYGIENE_PLATFORM"));
            agent.set("platform", no_app).await?;
            let refresh = "agent.prompt_caching:refresh_auto_cache_ttl";
            run.made_by(refresh, [&agent]).await?;
            Ok(Tuple {
                items: (agent, store),
            })
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_detached_attempt",
        |call, session_key: Value| async {
            let work = Try {
                run: Live::argument(call, "self"),
                attempt: Live::argument(call, "attempt"),
                key: session_key,
            };
            Box::pin(work.all()).await
        }
    )
    .keeps(KEPT),
    inner!(SILENT, |call| async {
        let _ = call;
        Ok(())
    }),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_run_session_hygiene",
        |call| async {
            let Some(history) = Live::optional(call, "history") else {
                return Ok(None);
            };
            if history.length().await? < 4 {
                return Ok(Some(history));
            }
            let run = Live::argument(call, "self");
            Box::pin(shorten(&run, &history)).await
        }
    )
    .keeps(KEPT),
];

const KEPT: &[&str] = &[
    "attempt",
    "event",
    "history",
    "hs",
    "plan",
    "session_entry",
    "source",
    "_hyg_msgs",
    "_hyg_runtime",
];

/// The chat for the agent: with a summary, or with not more messages than the limit.
async fn shorten<'a>(run: &Live<'a>, history: &Live<'a>) -> Done<Option<Live<'a>>> {
    let entry = &Object::argument("session_entry");
    let args = ["source", "session_key"].map(Object::argument);
    let hs = run.part_of("_hmwa_hygiene_settings", args).await?;
    let bound = run.make("_bound_hygiene_payload", (history, &hs, entry));
    if !hs.is_on("compression_enabled").await? {
        return bound.await;
    }
    let key = Object::argument("session_key");
    let args = (&hs, history, entry, key);
    let plan = run.part_of("_hmwa_hygiene_plan", args).await?;
    if !plan.is_on("needs_compress").await? {
        return bound.await;
    }
    let args = ["event", "source"].map(Object::argument);
    let place = run.make("_event_thread_metadata", args).await?;
    let named = json!({"agent": null, "meta": place, "history": history});
    let attempt = run.part_of_named("_HygieneAttempt", (), named).await?;
    let tried = except(Box::pin(attempt_once(run, history, &hs, &plan, &attempt)).await)?;
    if let Err(error) = tried
        && !is_a(run, &error, &[HOLD_ENDED]).await?
    {
        let error = error.text();
        tracing::warn!("Session hygiene auto-compress failed: {error}");
    }
    let new = attempt.child("history").await?;
    match new {
        Some(new) if new.same(history).await? => bound.await,
        new => Ok(new),
    }
}

async fn attempt_once(
    run: &Live<'_>,
    history: &Live<'_>,
    hs: &Live<'_>,
    plan: &Live<'_>,
    attempt: &Live<'_>,
) -> Done<()> {
    let found = settings::login(run, hs).await?;
    let model: Value = found.value(0).await?;
    let login = must(found.item(1).await?)?;
    let given = |name| json!(Object::argument(name));
    let (kind, key): (Value, Value) =
        crate::gateway::busy::values(&login, &["api_mode", "api_key"]).await?;
    if plain_name(&kind) == "codex_app_server" {
        let args = [
            json!(hs),
            json!(plan),
            json!(history),
            given("session_entry"),
            given("session_key"),
            json!(login),
        ];
        return tell(run, "_hmwa_hygiene_codex_compaction", args).await;
    }
    if !is_true(&key) {
        return Ok(());
    }
    let role = made("operator:methodcaller", &("get", "role"));
    let roles = made("builtins:map", &(role, history));
    let roles: Vec<Value> = run.function("builtins:list", [roles]).await?;
    let known = ["user", "assistant", "tool"];
    let known = roles
        .iter()
        .map(|role| role.as_str().is_some_and(|role| known.contains(&role)));
    let known: Vec<bool> = known.collect();
    if known.iter().filter(|is_known| **is_known).count() < 4 {
        return Ok(());
    }
    let messages = made("itertools:compress", &(history, known));
    let messages = run.made_by("builtins:list", [messages]).await?;
    let args = [
        json!(attempt),
        json!(hs),
        json!(plan),
        json!(history),
        json!(messages),
        model,
        json!(login),
        given("source"),
        given("session_entry"),
        given("session_key"),
        given("_quick_key"),
        given("run_generation"),
    ];
    tell(run, "_hmwa_hygiene_detached_attempt", args).await
}

/// The instructions that the chat already has.
async fn prompt_of(run: &Live<'_>, session: &Value) -> Done<Option<Value>> {
    let find = "persistence.aio.sessions.get";
    match run.make(find, [session]).await? {
        Some(row) => row.field("system_prompt").await.map(Some),
        None => Ok(None),
    }
}

/// Whether the memory of the agent must save the chat before the summary.
async fn needs_memory(run: &Live<'_>) -> Done<bool> {
    let data: Value = run.function("hermes_cli.config:load_config", NONE).await?;
    let rules = Dictionary::or_empty(Some(&data)).part("compression");
    let is_yes = run.other("utils:is_truthy_value");
    let value = [rules.value("checkpoint_required")];
    is_yes
        .call_named("", value, json!({"default": false}))
        .await
}

struct Try<'a> {
    run: Live<'a>,
    attempt: Live<'a>,
    key: Value,
}

impl<'a> Try<'a> {
    async fn all(&self) -> Done<()> {
        let run = &self.run;
        let args = ["_hyg_model", "_hyg_runtime", "session_entry"].map(Object::argument);
        let built = run.part_of("_hmwa_hygiene_build_agent", args).await?;
        let agent = must(built.item(0).await?)?;
        self.attempt.set("agent", &agent).await?;
        let done = Box::pin(self.work(&agent, built.item(1).await?)).await;
        // The next turn builds its agent again, because the instructions can be other ones now.
        tell(run, "_evict_cached_agent", [&self.key]).await?;
        if !self.attempt.is_on("cleanup_deferred").await? {
            let release = "gateway.run_turn_hygiene:release_for_agent";
            run.made_by(release, [&agent]).await?;
            let clean = "_cleanup_agent_resources_off_loop";
            let why = json!({"context": "session hygiene"});
            run.call_named::<()>(clean, [&agent], why).await?;
        }
        done
    }

    /// Gives the agent what it needs for the summary of this chat.
    async fn prepare(&self, agent: &Live<'a>, store: Option<Live<'a>>) -> Done<()> {
        let run = &self.run;
        agent.set("compression_in_place", true).await?;
        if let Some(engine) = agent.child("context_compressor").await?
            && let Some(bind) = engine.method("bind_session_state").await?
        {
            let store = json!(store);
            let session = Object::argument("session_entry.session_id");
            let named = "agent.conversation_compression:context_engine_persistence";
            let named: Value = run.function(named, (&bind, &store)).await?;
            let old = "agent.conversation_compression:context_engine_session_db";
            let old = run.made_by(old, (agent, store)).await?;
            let named = Dictionary::or_empty(Some(&named));
            bind.call_named::<()>("", (old, session), named.into())
                .await?;
        }
        let cached = main_file!("_cached_agent_for_hygiene");
        let cached = run.made_by(cached, (run, &self.key)).await?;
        // The agent of the chat can have a summary that is ready.
        let give = "gateway.run_turn_hygiene:hand_over";
        run.made_by(give, (cached, agent)).await?;
        // The end of this agent is not the end of the chat.
        agent.set("_end_session_on_close", false).await?;
        let silent = run.callback(SILENT, json!({}), &[]).await?;
        agent.set("_print_fn", silent).await
    }

    async fn work(&self, agent: &Live<'a>, store: Option<Live<'a>>) -> Done<()> {
        let (run, attempt) = (&self.run, &self.attempt);
        self.prepare(agent, store).await?;
        let most = json!({"total_ceiling_seconds": Object::argument("hs.total_ceiling_seconds")});
        let fence = run.other("agent.conversation_compression:CompressionCommitFence");
        let fence = fence.part_of_named("", (), most).await?;
        attempt.set("commit_fence", &fence).await?;
        let session: Value = run.given("session_entry").field("session_id").await?;
        let named = json!({
            "approx_tokens": Object::argument("plan.approx_tokens"),
            "commit_fence": fence,
            "task_id": codex::task_of(&session),
            "trigger": "gateway_hygiene",
        });
        let messages = Object::argument("_hyg_msgs");
        let future = codex::start(agent, (messages, ""), named).await?;
        attempt.set("future", &future).await?;
        // The end of the gateway waits for this worker, because it can write to the database.
        tell(run, "_track_deferred_agent_worker", (&future, agent)).await?;
        let now: f64 = run.function(CLOCK, NONE).await?;
        attempt.set("wait_started", now).await?;
        let summary = self.wait().await?;
        let [hs, history, plan] = ["hs", "history", "plan"].map(Object::argument);
        let more = [
            "session_entry",
            "session_key",
            "source",
            "_quick_key",
            "run_generation",
        ];
        let more = more.map(|name| (name.to_owned(), json!(Object::argument(name))));
        let args = (attempt, hs, summary, history, plan);
        let apply = "_hmwa_hygiene_apply_result";
        run.call_named(apply, args, more.into_iter().collect())
            .await
    }

    async fn wait(&self) -> Done<Option<Live<'a>>> {
        let (run, attempt) = (&self.run, &self.attempt);
        let [hs, entry, key, source] =
            ["hs", "session_entry", "session_key", "source"].map(Object::argument);
        let wait = "_hmwa_hygiene_wait_for_summary";
        let error = match run.make(wait, (attempt, &hs, &entry)).await {
            Ok(summary) => return Ok(summary),
            Err(error) => error,
        };
        let args = (attempt, &hs, &entry, &key, source, &error);
        if !error.is_cancel() {
            if is_a(run, &error, &[HOLD_ENDED]).await? {
                return run.make("_hmwa_hygiene_on_turn_hold", args).await;
            }
            if is_a(run, &error, &["builtins:TimeoutError"]).await? {
                return run.make("_hmwa_hygiene_on_timeout", args).await;
            }
        }
        let args = (attempt, hs, entry, key);
        tell(run, "_hmwa_hygiene_on_unwind", args).await?;
        Err(error)
    }
}
