//! One turn in the thread of the agent, from the settings of the chat to the result for the client.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    super::tools::{attributes, or_nothing, set_all, some, tell},
    failure,
    work::{API, Work},
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{NONE, made, partial, values},
    delivery::objects::shown,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true, members},
    },
};

const REFUSED: &str = "persistence.core.errors:AuthorityRefusal";
const LOCAL: &str = "gateway.run_turn_progress:local_viewer_turn";

/// These parts of the result go to the client without a change. The first list is for the account of the tokens, and
/// the second one is for the card that explains a failure.
const LEDGER: &str = "gateway.run_turn_runner:_LEDGER_PASSTHROUGH_KEYS";
const FAILURE: &str = "gateway.run_turn_runner:_FAILURE_DESCRIPTOR_KEYS";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:TurnRunner.run_sync",
        |call| async {
            let work = Work::of(Live::argument(call, "self"));
            Box::pin(work.run()).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._run_sync_scoped",
        |call| async {
            let work = Work::of(Live::argument(call, "self"));
            Box::pin(work.turn()).await
        }
    ),
];

/// What Hermes chose for this turn.
struct Chosen<'a> {
    model: Value,
    /// The provider, the key and the address.
    route: Live<'a>,
    /// The text for the person when Hermes took the backup model, and the model that failed.
    backup: (Value, Value),
    /// Why the first login failed.
    login_error: Option<Live<'a>>,
}

/// The settings of the chat for this turn.
struct Plan<'a> {
    policy: Option<Live<'a>>,
    platform: Value,
    prompt: Value,
    /// How many steps the agent can take.
    limit: Value,
}

/// `dictionary.get(key, usual)`. Python reads it when it needs the value.
fn part(dictionary: impl Serialize, key: &str, usual: impl Serialize) -> Value {
    made("builtins:dict.get", &(dictionary, key, usual))
}

/// The scope of a turn: the settings of the chat and its folder.
impl<'a> Work<'a> {
    async fn run(&self) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let session: Value = self.context.field("session_id").await?;
        let begin = run.other("gateway.run_turn_runner:turn_trace_begin");
        let named = json!({"session_id": or_nothing(&session)});
        begin.call_named::<()>("", ["worker_start"], named).await?;
        let policy = self.policy().await?;
        let stack = run.other("contextlib:ExitStack");
        let stack = stack.open("", (), json!({})).await?;
        let scope = stack.object()?;
        let done = Box::pin(self.run_in(&scope, policy.as_ref(), &session)).await;
        stack.leave(done).await
    }

    async fn enter(&self, scope: &Live<'a>, policy: Option<&Live<'a>>) -> Done<()> {
        let make = self.run.other("gateway.session_policy:policy_scope");
        let named = json!({"authority": self.owner().await?});
        let part = make.make_named("", [policy], named).await?;
        scope.make("enter_context", [part]).await.map(drop)
    }

    async fn run_in(
        &self,
        scope: &Live<'a>,
        policy: Option<&Live<'a>>,
        session: &Value,
    ) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let mut entered = self.enter(scope, policy).await;
        if let Err(error) = &entered
            && is_a(run, error, &[REFUSED]).await?
            && *error.field("reason") == "workspace_unavailable"
        {
            // Somebody removed the folder of the chat. Hermes makes it again, if it can.
            let owner = self.owner().await?;
            let repair = "gateway.session_policy:recover_workspace";
            if run
                .made_by(repair, (owner, session, policy))
                .await?
                .is_some()
            {
                entered = self.enter(scope, policy).await;
            }
        }
        let result = match entered {
            Ok(()) => self.run_in_folder(scope, policy, session).await?,
            Err(error) if is_a(run, &error, &[REFUSED]).await? => {
                let result = "gateway.session_policy:refused_turn_result";
                let result = run.made_by(result, (policy, &error)).await?;
                Some(result.ok_or(error)?)
            }
            Err(error) => return Err(error),
        };
        let captured = "gateway.session_results:execution_result.get";
        if let Some(captured) = run.made_by(captured, ()).await? {
            let fields = ("_cli_result_fields", Value::Null);
            let fields = run.make("__dict__.pop", fields).await?;
            captured
                .put("", "result", Self::receipt(result.as_ref(), fields).await?)
                .await?;
        }
        Ok(result)
    }

    /// The result for the program in the terminal has some more fields than the one for the chat.
    async fn receipt(result: Option<&Live<'a>>, fields: Option<Live<'a>>) -> Done<Value> {
        let (Some(result), Some(fields)) = (result, fields) else {
            return Ok(json!(result));
        };
        if !fields.is_true().await? {
            return Ok(json!(result));
        }
        let all = result.part_of("copy", ()).await?;
        tell(&all, "update", [fields]).await?;
        if result.says("get", ["response_previewed"]).await? {
            all.put("", "response_previewed", true).await?;
        }
        Ok(json!(all))
    }

    async fn run_in_folder(
        &self,
        scope: &Live<'a>,
        policy: Option<&Live<'a>>,
        session: &Value,
    ) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let api = "gateway.session_api_turn:api_policy_scope";
        let api = run.made_by(api, ()).await?;
        scope.make("enter_context", [api]).await?;
        let bind = "gateway.session_policy:bind_turn_workspace";
        run.made_by(bind, (policy, session)).await?;
        let key = self.key().await?;
        let restore = "gateway.session_terminal_cwd:restore_turn_cwd";
        let folder = run.made_by(restore, (&self.runner, &key, policy)).await?;
        let result = run.make("_run_sync_scoped", ()).await;
        let keep = "gateway.session_terminal_cwd:persist_turn_cwd";
        run.made_by(keep, (&self.runner, &key, folder)).await?;
        result
    }
}

/// The steps of a turn.
impl<'a> Work<'a> {
    async fn plan(&self) -> Done<Plan<'a>> {
        let (run, context) = (&self.run, &self.context);
        let policy = self.policy().await?;
        let key = self.key().await?;
        let mut platform: Value = member(context, "source.platform").await?.into();
        if platform == "local" {
            platform = "cli".into();
        }
        let mut limit = Value::Null;
        if let Some(policy) = &policy {
            let fields = ["yolo", "platform", "max_turns", "ignore_user_config"];
            let [is_free, own, own_limit, has_no_settings] = attributes(policy, fields).await?;
            if is_true(&is_free) && is_true(&key) {
                let free = "approval.yolo:apply_launch_yolo";
                run.made_by(free, [&key]).await?;
            }
            (platform, limit) = (own, own_limit);
            if !is_true(&has_no_settings) {
                // The person can put a new key into `.env` while the gateway runs.
                let read = "gateway.run:_reload_runtime_env_preserving_config_authority";
                run.made_by(read, ()).await?;
            }
        }
        let mut prompt: Value = run.call("_combined_ephemeral_prompt", ()).await?;
        if let Some(policy) = &policy {
            let [skills] = attributes(policy, ["skills_prompt"]).await?;
            let parts = [or_nothing(&prompt), or_nothing(&skills)];
            let parts = parts.iter().filter(|part| !part.is_empty());
            let parts = parts.map(String::as_str).collect::<Vec<_>>();
            prompt = parts.join("\n\n").into();
        } else {
            limit = run
                .function("gateway.run:_current_max_iterations", ())
                .await?;
        }
        let room = "gateway.hosted_room_execution_policy:current_room_execution_policy";
        if let Some(room) = run.made_by(room, ()).await? {
            limit = room.field("max_iterations").await?;
            let tools = room.child("enabled_toolsets").await?;
            let tools: Value = run.function("builtins:list", [tools]).await?;
            context.set("enabled_toolsets", tools).await?;
        }
        Ok(Plan {
            policy,
            platform,
            prompt,
            limit,
        })
    }

    /// Finds the model and the login for it.
    async fn choose(&self, policy: Option<&Live<'a>>) -> Done<Chosen<'a>> {
        const BACKUP: &str = "agent.primary_auth_fallback";
        let (run, context) = (&self.run, &self.context);
        let backup = |name: &str| run.other(&format!("{BACKUP}:{name}"));
        let named = json!({
            "source": context.child("source").await?,
            "session_key": self.key().await?,
            "user_config": context.child("user_config").await?,
        });
        let find = "_resolve_session_agent_runtime";
        let found = self.runner.part_of_named(find, (), named).await?;
        let (first_model, first_route) = (found.value::<Value>(0).await?, found.item(1).await?);
        let pending = backup("take_pending_fallback").part_of("", ()).await?;
        let notice: Value = pending.value(0).await?;
        let login_error = backup("take_pending_primary_auth_failure")
            .make("", ())
            .await?;
        let picture = backup("route_snapshot").make("", [&first_route]).await?;
        let prepare = "gateway.session_api_turn:prepare_api_runtime";
        let found = must(run.made_by(prepare, (&first_model, first_route)).await?)?;
        let (mut model, route) = (found.value::<Value>(0).await?, found.item(1).await?);
        if let Some(policy) = policy
            && policy.is_on("model").await?
            && !is_true(&notice)
        {
            model = policy.call("current_model", [self.owner().await?]).await?;
        }
        let once = "gateway.session_cli_turn:one_turn_route";
        let found = must(run.made_by(once, (run, policy, model, route)).await?)?;
        let (model, route) = (found.value::<Value>(0).await?, must(found.item(1).await?)?);
        // Another way to the model has its own errors.
        let args = (login_error, &picture, &route);
        let login_error = backup("failure_for_route").make("", args).await?;
        let is_own = "gateway.session_cli_turn:turn_selects_route";
        let backup = if run.other(is_own).says("", [run]).await? {
            (Value::Null, Value::Null)
        } else {
            let first = Tuple {
                items: (first_model, picture),
            };
            let args = (pending, first, &model, &route);
            let pair: Tuple<_> = backup("fallback_for_route").call("", args).await?;
            pair.items
        };
        let provider: Value = route.call("get", ["provider"]).await?;
        let [model_text, provider] = [&model, &provider].map(shown);
        tracing::debug!(
            "run_agent resolved: model={model_text} provider={provider} session={}",
            or_nothing(&self.key().await?)
        );
        Ok(Chosen {
            model,
            route,
            backup,
            login_error,
        })
    }

    /// How much the model thinks, and how fast it answers. A caller of the API can choose both.
    async fn effort(
        &self,
        policy: Option<&Live<'a>>,
        model: &Value,
    ) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
        const SERVER: &str = "gateway.platforms.api_server";
        let (run, runner) = (&self.run, &self.runner);
        let key = self.key().await?;
        let (mut thinking, mut speed);
        if let Some(policy) = policy {
            let args = (runner, &key);
            thinking = policy.make("current_reasoning_config", args).await?;
            speed = None;
        } else {
            let source = self.context.child("source").await?;
            let named = json!({"source": source, "session_key": key, "model": model});
            let find = "_resolve_session_reasoning_config";
            thinking = runner.make_named(find, (), named).await?;
            speed = None;
        }
        let once = "gateway.session_cli_turn:one_turn_reasoning";
        thinking = run.made_by(once, (run, thinking)).await?;
        if let Some(policy) = policy {
            let args = (runner, &key);
            speed = policy.make("current_service_tier", args).await?;
        } else {
            let source = self.context.child("source").await?;
            let named = json!({"source": source, "session_key": key});
            let find = "_resolve_session_service_tier";
            speed = runner.make_named(find, (), named).await?.or(speed);
        }
        let Some(api) = run.made_by(API, ()).await? else {
            return Ok((thinking, speed));
        };
        let settings = api.part_of("__getitem__", ["settings"]).await?;
        let wishes = settings.make("get", ["model_options"]).await?;
        let read = run.other(&format!("{SERVER}:_request_reasoning_config"));
        thinking = read.make("", [&wishes]).await?.or(thinking);
        let read = run.other(&format!("{SERVER}:_request_service_tier"));
        let own = read.make("", [&wishes]).await?;
        let nothing = run.other(&format!("{SERVER}:_REQUEST_OPTION_MISSING"));
        let is_missing = match &own {
            Some(own) => own.same(&nothing).await?,
            None => false,
        };
        Ok((thinking, if is_missing { speed } else { own }))
    }

    async fn turn(&self) -> Done<Value> {
        let (run, runner, context) = (&self.run, &self.runner, &self.context);
        let plan = self.plan().await?;
        let policy = plan.policy.as_ref();
        let chosen = match except(Box::pin(self.choose(policy)).await)? {
            Ok(chosen) => chosen,
            Err(error) => return Ok(json!(self.no_model(&error, policy).await?)),
        };
        let routing = match policy {
            Some(policy) => {
                let find = "gateway.session_worker_construct:session_routing";
                run.made_by(find, (self.owner().await?, policy)).await?
            }
            None => runner.child("_provider_routing").await?,
        };
        let (thinking, speed) = self.effort(policy, &chosen.model).await?;
        runner.set("_reasoning_config", &thinking).await?;
        let writers = run
            .part_of("_setup_stream_consumer", [&plan.platform])
            .await?;
        let args = (
            context.child("message").await?,
            &chosen.model,
            &chosen.route,
        );
        let named = json!({"tier": speed});
        let find = "_resolve_turn_agent_config";
        let route = runner.part_of_named(find, args, named).await?;
        let start = self.now().await?;
        let args = (
            &route,
            &plan.platform,
            &plan.prompt,
            &plan.limit,
            &thinking,
            routing,
        );
        let found = run.part_of("_resolve_turn_agent", args).await?;
        let agent = must(found.item(0).await?)?;
        let is_old: Value = found.value(1).await?;
        let named = json!({"agent": if is_true(&is_old) { "cached" } else { "built" }});
        self.trace("agent_build", start, named).await?;
        run.function::<()>("gateway.run_turn_runner:turn_trace_mark", ["agent_ready"])
            .await?;
        self.tell_backup(&agent, &chosen, &route, is_true(&is_old))
            .await?;
        let args = (
            &agent,
            &route,
            &thinking,
            writers.item(1).await?,
            writers.item(2).await?,
            writers.value::<Value>(3).await?,
        );
        run.make("_wire_turn_agent_callbacks", args).await?;
        let writer = writers.item(0).await?;
        Box::pin(self.talk(&agent, is_old, writer)).await
    }

    /// The model or the login is not there, so the turn failed before it began.
    async fn no_model(
        &self,
        error: &HermesError,
        policy: Option<&Live<'a>>,
    ) -> Done<Option<Live<'a>>> {
        let key = or_nothing(&self.key().await?);
        let (run, text) = (&self.run, error.text());
        tracing::warn!("Model resolution failed for session {key}: {text}");
        let platform = self.context.child("source.platform").await?;
        failure::no_model(error, run, platform, policy).await
    }

    async fn trace(&self, what: &str, start: f64, named: Value) -> Done<()> {
        let trace = self.run.other("gateway.run_turn_runner:turn_trace_span");
        trace.call_named("", (what, start), named).await
    }

    /// The agent says it when Hermes took the backup model, but only one time.
    async fn tell_backup(
        &self,
        agent: &Live<'a>,
        chosen: &Chosen<'a>,
        route: &Live<'a>,
        is_old: bool,
    ) -> Done<()> {
        let (notice, first) = &chosen.backup;
        let changes = [
            ("_pre_agent_fallback", is_true(notice).into()),
            ("_pre_agent_primary_route", first.clone()),
        ];
        set_all(agent, &changes).await?;
        if is_true(notice) && !is_old && !self.is_told(route).await? {
            agent.set("_pending_fallback_notice", notice).await?;
        }
        let attach = "agent.primary_auth_fallback:attach_primary_auth_failure";
        let error = &chosen.login_error;
        self.run.made_by(attach, (agent, error)).await.map(drop)
    }

    /// Whether the agent before this one told the person about the same backup model.
    async fn is_told(&self, route: &Live<'a>) -> Done<bool> {
        let Some(old) = self.run.child("_displaced_agent").await? else {
            return Ok(false);
        };
        let fields = ["_provider_fallback_active", "provider", "model"];
        let [is_active, provider, model] = attributes(&old, fields).await?;
        let new = route.part_of("__getitem__", ["runtime"]).await?;
        let new_provider: Value = new.call("get", ["provider"]).await?;
        let new_model: Value = route.call("__getitem__", ["model"]).await?;
        Ok(is_active == true && provider == new_provider && model == new_model)
    }

    /// The conversation with the agent, and its result.
    async fn talk(&self, agent: &Live<'a>, is_old: Value, writer: Option<Live<'a>>) -> Done<Value> {
        let run = &self.run;
        let is_muted = self.context.is_on("mute_notification_reply").await?;
        let is_local = run.other(LOCAL).says("", [run]).await? && !is_muted;
        let mut view = None;
        if is_local {
            let connect = "gateway.local_viewer_events:wire";
            view = run.made_by(connect, (run, agent)).await?;
            let [count] = attributes(agent, ["session_output_tokens"]).await?;
            let field: String = run
                .other("gateway.session_usage:TURN_BASE_ATTR")
                .field("")
                .await?;
            agent
                .set(&field, count.as_i64().unwrap_or_default())
                .await?;
        }
        let device = "gateway.user_device_bridge";
        let bound = run.other(&format!("{device}:bind_turn"));
        let bound = bound.make("", [run]).await?;
        let done = Box::pin(self.talk_in(agent, is_old)).await;
        run.other(&format!("{device}:release_turn"))
            .make("", [bound])
            .await?;
        if let Some(view) = &view {
            let restore = "gateway.local_viewer_events:restore";
            run.made_by(restore, (agent, view)).await?;
            let publish = run.other("gateway.session_usage:publish_usage");
            let named = json!({"record": true});
            publish.make_named("", (run, agent), named).await?;
            let publish = "gateway.session_local_inventory:publish_settled_info";
            run.made_by(publish, (run, agent)).await?;
        }
        let talk = done?;
        let receipt = "gateway.run_turn_runner:_persisted_turn";
        let args = (agent, &talk.history, &talk.result, &talk.count);
        let receipt = run.made_by(receipt, args).await?;
        let args = (&talk.result, &talk.history, writer);
        run.make("_finish_stream_consumer", args).await?;
        let is_finite = run.other("gateway.run_turn_runner:_finite_viewer_turn");
        if is_finite.says("", ()).await? && agent.child("_codex_session").await?.is_some() {
            // The program of the person ends now, so the one that it started must end too.
            tell(agent, "_close_codex_session", ()).await?;
            agent.set("_codex_session_prompt", Value::Null).await?;
        }
        let end = End {
            work: self,
            talk,
            receipt,
            is_local: view.is_some(),
        };
        Box::pin(end.result()).await
    }

    async fn talk_in(&self, agent: &Live<'a>, is_old: Value) -> Done<Talk<'a>> {
        let run = &self.run;
        let start = self.now().await?;
        let loaded = run.part_of("_load_turn_history", (agent, is_old)).await?;
        let history = must(loaded.item(0).await?)?;
        let named = json!({"history_rows": history.length().await?});
        self.trace("history", start, named).await?;
        let texts = run.part_of("_prepare_turn_message", [&history]).await?;
        let count: Option<Value> = agent
            .known_field("context_compressor.compression_count")
            .await?;
        let method = run.part("_run_conversation_with_approval").await?;
        let args = (
            method,
            agent,
            &history,
            loaded.item(1).await?,
            texts.item(0).await?,
            texts.value::<Value>(1).await?,
        );
        let work = partial(run, args, json!({})).await?;
        let converse = "gateway.session_cli_turn:run_classic_cli_turn";
        let work = run.made_by(converse, (run, work));
        let scope = |name: &str| {
            run.other(&format!(
                "gateway.session_{name}_prompt:{name}_prompt_scope"
            ))
        };
        let [sudo, secret, vault] = ["sudo", "secret", "vault"].map(scope);
        let work = vault.within("", (run, agent), work);
        let work = secret.within("", (run, agent), work);
        let result = sudo.within("", (run, agent), work).await?;
        Ok(Talk {
            files: loaded.item(2).await?,
            count: count.unwrap_or_default(),
            result: must(result)?,
            history,
        })
    }
}

/// What the agent did in this turn.
struct Talk<'a> {
    history: Live<'a>,
    result: Live<'a>,
    files: Option<Live<'a>>,
    /// How many times the agent made the conversation shorter, before this turn.
    count: Value,
}

/// The end of a turn that ran.
struct End<'w, 'a> {
    work: &'w Work<'a>,
    talk: Talk<'a>,
    receipt: Option<Live<'a>>,
    is_local: bool,
}

impl<'a> End<'_, 'a> {
    async fn names(&self, list: &str) -> Done<Vec<String>> {
        let names: Value = self.work.run.other(list).field("").await?;
        Ok(members(&names).into_iter().flatten().map(str_of).collect())
    }

    /// The tokens, the model and the provider.
    async fn usage(&self, agent: Option<&Live<'a>>) -> Done<Dictionary> {
        let [
            mut read,
            mut written,
            mut last,
            mut size,
            mut model,
            mut provider,
        ] = [0, 0, 0, 0, 0, 0].map(Value::from);
        (model, provider) = (std::mem::take(&mut model), std::mem::take(&mut provider));
        if let Some(agent) = agent {
            let fields = ["model", "provider"];
            [model, provider] = attributes(agent, fields).await?;
            if agent
                .known_field::<Value>("context_compressor")
                .await?
                .is_some()
            {
                let number = |value: Option<Value>| value.unwrap_or_else(|| 0.into());
                let count = |path| agent.known_field::<Value>(path);
                last = number(count("context_compressor.last_prompt_tokens").await?);
                let full = number(count("context_compressor.context_length").await?);
                size = some(&full).cloned().unwrap_or_else(|| 0.into());
                read = number(count("session_prompt_tokens").await?);
                written = number(count("session_completion_tokens").await?);
            }
        }
        Ok(Dictionary::or_empty(Some(&json!({
            "last_prompt_tokens": last,
            "input_tokens": read,
            "output_tokens": written,
            "model": model,
            "provider": provider,
            "context_length": size,
        }))))
    }

    /// The part of the answer that is the same for each kind of turn.
    async fn common(&self, agent: Option<&Live<'a>>) -> Done<Dictionary> {
        let (work, result) = (self.work, &self.talk.result);
        let known: Vec<Value> = work.run.function("builtins:list", [result]).await?;
        let has = |key: &str| known.iter().any(|known| known == key);
        let mut usage = self.usage(agent).await?;
        for key in self.names(LEDGER).await? {
            if has(&key) {
                usage.put(&key, part(result, &key, Value::Null));
            }
        }
        let synced = [&self.talk.history];
        let synced = work.run.part_of("_sync_session_after_run", synced).await?;
        let (is_shorter, session, count): (Value, Value, Value) = (
            synced.value(0).await?,
            synced.value(1).await?,
            synced.value(2).await?,
        );
        let mut all = Dictionary::default();
        all.put("messages", part(result, "messages", NONE));
        all.put("api_calls", part(result, "api_calls", 0));
        for key in [
            "failure_reason",
            "turn_exit_reason",
            "usage_limit",
            "completed",
            "interrupt_message",
            "error",
        ] {
            all.put(key, part(result, key, Value::Null));
        }
        for key in [
            "failed",
            "partial",
            "interrupted",
            "compression_exhausted",
            "compression_deferred",
        ] {
            all.put(key, part(result, key, false));
        }
        let mut passed = self.names(FAILURE).await?;
        passed.extend(
            [
                "silence_turn_id",
                "current_turn_user_idx",
                "current_turn_message_uid",
                "current_turn_message_uids",
            ]
            .map(str::to_owned),
        );
        for key in passed {
            if has(&key) {
                all.put(&key, part(result, &key, Value::Null));
            }
        }
        let tools = work.context.part("tools_holder").await?.item(0).await?;
        let tools = match tools {
            Some(tools) if tools.is_true().await? => json!(tools),
            _ => json!([]),
        };
        let old: Value = work.context.field("session_id").await?;
        if is_true(&is_shorter) || session != old {
            // The client gets all messages of this result, because the old ones changed too.
            all.put("_compressed", true);
        }
        for (key, value) in [
            ("tools", tools),
            ("history_offset", count),
            ("compacted_in_place", is_shorter),
            ("session_id", session),
        ] {
            all.put(key, value);
        }
        all.update(usage);
        if let Some(receipt) = &self.receipt
            && receipt.is_true().await?
        {
            all.put("persisted_turn", json!(receipt));
        }
        Ok(all)
    }

    /// Whether the person saw the last text before the end of the turn, as a remark.
    async fn was_shown(&self, agent: Option<&Live<'a>>, text: Option<&Live<'a>>) -> Done<Value> {
        let shown: Value = self
            .talk
            .result
            .call("get", ("response_previewed", false))
            .await?;
        if !self.is_local {
            return Ok(shown);
        }
        if is_true(&shown) {
            return Ok(true.into());
        }
        let (Some(agent), Some(text)) = (agent, text) else {
            return Ok(false.into());
        };
        let Some(was_shown) = agent.method("_interim_text_was_delivered").await? else {
            return Ok(false.into());
        };
        let is_there = text.is_true().await?;
        Ok((is_there && was_shown.call::<Value>("", [text]).await? == true).into())
    }

    /// Notes that only an app on this computer shows.
    async fn notes(&self) -> Done<Dictionary> {
        let mut notes = Dictionary::default();
        if !self.is_local {
            return Ok(notes);
        }
        let keys = ["billing_block", "warning", "unsaved"];
        let [block, warning, unsaved]: [Value; 3] = values(&self.talk.result, &keys).await?;
        notes.put("local_viewer", true);
        if Dictionary::of(&block).is_some() {
            notes.put("billing_block", block);
        }
        if warning.is_string() && is_true(&warning) {
            notes.put("warning", warning);
        }
        if unsaved.is_string() {
            notes.put("unsaved", unsaved);
        }
        Ok(notes)
    }

    async fn result(&self) -> Done<Value> {
        let (work, result) = (self.work, &self.talk.result);
        let run = &work.run;
        let text = result.make("get", ["final_response"]).await?;
        let holder = work.context.part("agent_holder").await?;
        let agent = holder.item(0).await?;
        let mut all = self.common(agent.as_ref()).await?;
        let was_shown = self.was_shown(agent.as_ref(), text.as_ref()).await?;
        all.update(self.notes().await?);
        let has_text = match &text {
            Some(text) => text.is_true().await?,
            None => false,
        };
        let is_silent = "gateway.response_filters:is_intentional_silence_agent_result";
        let is_empty = !has_text && !run.other(is_silent).says("", (result, &text)).await?;
        let args = (result, &agent);
        let is_saved = "gateway.run_turn_runner:_agent_persisted_flag";
        if is_empty {
            all.put("final_response", self.words_for_nothing(text).await?);
            if self.is_local {
                let is_changed = result.says("get", ["response_transformed"]).await?;
                all.put(
                    "last_reasoning",
                    part(result, "last_reasoning", Value::Null),
                );
                all.put("response_previewed", was_shown);
                all.put("response_transformed", is_changed);
            }
        } else {
            let args = (&text, result, &self.talk.history, &self.talk.files);
            let text: Value = run.call("_append_auto_media_tags", args).await?;
            all.put("final_response", text);
            all.put(
                "last_reasoning",
                part(result, "last_reasoning", Value::Null),
            );
            all.put("response_previewed", was_shown);
            for key in ["response_transformed", "response_reused"] {
                all.put(key, part(result, key, false));
            }
        }
        all.put(
            "agent_persisted",
            run.function::<Value>(is_saved, args).await?,
        );
        Ok(all.into())
    }

    /// The agent wrote no answer. The person gets a text that says why.
    async fn words_for_nothing(&self, text: Option<Live<'a>>) -> Done<Value> {
        let (work, result) = (self.work, &self.talk.result);
        let run = &work.run;
        let text = text.map_or_else(|| "".into(), |text| json!(text));
        let named = json!({"history_len": self.talk.history.length().await?});
        let write = run.other("gateway.run:_normalize_empty_agent_response");
        let text: Value = write.call_named("", (result, text), named).await?;
        let platform = work.context.child("source.platform").await?;
        let clean = "gateway.run:_sanitize_gateway_final_response";
        let text: Value = run.function(clean, (platform, text)).await?;
        if is_true(&text) {
            return Ok(text);
        }
        let error: Value = result.call("get", ["error"]).await?;
        if !is_true(&error) {
            return Ok("".into());
        }
        let say = run.other("gateway.run_turn_runner:t");
        let named = json!({"error": error});
        say.call_named("", ["gateway.shared.warn_passthrough"], named)
            .await
    }
}
