//! `/bg`, `/btw` and the restart of a preview. Another agent does the work while the chat goes on, and the answer comes
//! later. The chat itself has no line of it.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    super::{
        client::not_open,
        loose::{is_text, text, to_text},
        step::{Explain, Step, except, new, refusal, wrong},
    },
    Params, authorize, bound, check_names,
    keep::{messages, store},
};
use crate::{
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_side:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [
            ("prompt.background", BACKGROUND),
            ("prompt.btw", QUESTION),
            ("preview.restart", PREVIEW),
        ];
        Ok(bound(&client, &all))
    }),
    function!("gateway.session_tui_side:_admit", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        let params: Params = call.get("params")?;
        let optional: Option<Tuple<Vec<String>>> = call.get("optional");
        let optional = optional.map_or_else(Vec::new, |names| names.items);
        let required: Option<String> = call.get("required");
        let wanted = Wanted {
            prefix: call.get("prefix")?,
            text: required.as_deref().unwrap_or("text"),
            optional: &optional.iter().map(String::as_str).collect::<Vec<_>>(),
            has_files: call.get("attachments").unwrap_or_default(),
        };
        admit(&client, &chat, &params, &wanted).await
    }),
    function!("gateway.session_tui_side:_side_text", |call| {
        let authority = Live::argument(&call, "authority");
        let live = Live::argument(&call, "live");
        with_files(&authority, Some(&live), call.get("text")?).await
    })
    .in_step(),
    function!("gateway.session_tui_side:_side_files", |call| {
        let authority = Live::argument(&call, "authority");
        files(&authority, &call.get("params")?).await
    })
    .in_step(),
    function!(ROUTE, |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let route = "gateway.run_turn_prepare:_resolve_policy_agent_runtime";
        let find = async {
            let args = (authority.child("runner").await?, policy);
            Ok(json!(authority.made_by(route, args).await?))
        };
        find.await
    }),
    function!(AGENT, |call| {
        let side = Side {
            authority: Live::argument(&call, "authority"),
            live: Live::argument(&call, "live"),
            policy: Live::argument(&call, "policy"),
            task: call.get("task_id")?,
            text: String::new(),
        };
        let own = call.get("overrides").unwrap_or_default();
        side.new_agent(own).await.map(|agent| json!(agent))
    }),
    inner!(SCOPE, |call, task_id: String| async {
        let authority = Live::argument(call, "authority");
        give_scope(call, &authority, &Live::argument(call, "policy"), &task_id).await
    }),
    inner!(
        "gateway.session_tui_side:_SideQuestionStop.__init__",
        |call| async {
            let made = |class| new(class, (), json!({}));
            let first = json!({"stopped": made("threading:Event"), "_lock": made("threading:Lock"), "_fork": null});
            Live::argument(call, "self")
                .call::<()>("__dict__.update", [first])
                .await
        }
    ),
    inner!(
        "gateway.session_tui_side:_SideQuestionStop.set_fork",
        |call| async {
            let stop = Live::argument(call, "self");
            let agent = Live::optional(call, "fork");
            stop.hold("_lock", stop.set("_fork", &agent)).await?;
            if agent.is_some() && stop.call("stopped.is_set", ()).await? {
                stop.call::<Value>("hard_interrupt", ["Profile runtime is stopping"])
                    .await?;
            }
            Ok(())
        }
    ),
    inner!(
        "gateway.session_tui_side:_SideQuestionStop.hard_interrupt",
        |call, message: Value| async { end_question(&Live::argument(call, "self"), message).await }
    ),
    inner!(
        "gateway.session_tui_side:_SideQuestionStop.abandoned",
        |call| async {
            // It publishes nothing and writes nothing any more.
            let stop = Live::argument(call, "self");
            let look = async {
                Ok(stop.call("stopped.is_set", ()).await? && stop.child("_fork").await?.is_none())
            };
            stop.hold("_lock", look).await
        }
    ),
    function!("gateway.session_tui_side:_abandoned", |call| {
        is_given_up(Live::optional(&call, "holder").as_ref()).await
    }),
    function!(START, |call| {
        let start = Start {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            task: call.get("task_id")?,
            event: call.get("event_type")?,
            body: Live::argument(&call, "body"),
            holder: Live::optional(&call, "holder"),
        };
        start.now(call.get("extra").unwrap_or_default()).await
    }),
    function!(RUN, |call| {
        let start = Start {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            task: call.get("task_id")?,
            event: call.get("event_type")?,
            body: Live::argument(&call, "body"),
            holder: Live::optional(&call, "holder"),
        };
        let all = Live::argument(&call, "ledger");
        let ended = start.run(call.get("extra")?).await;
        let after = start.end(&all, Live::optional(&call, "loop")).await;
        ended.and(after).map(|()| Value::Null)
    }),
    function!(BACKGROUND, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        background(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(DO_BACKGROUND, |call| {
        let side = Side::given(&call)?;
        let holder = Live::argument(&call, "holder");
        side.do_task(&holder, call.get("files")?).await
    }),
    function!(QUESTION, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        question(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(DO_QUESTION, |call| {
        let question = Question {
            side: Side::given(&call)?,
            id: call.get("session_id")?,
            agent: Live::optional(&call, "agent"),
            stop: Live::argument(&call, "handle"),
            files: call.get("files")?,
        };
        let known = Live::argument(&call, "snapshot");
        question.answer(known, call.get("target")?).await
    }),
    function!(PREVIEW, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        preview(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(TELL, |call| {
        let authority = Live::argument(&call, "authority");
        let said: Value = call.get("text")?;
        let (id, task): (Value, String) = (call.get("session_id")?, call.get("task_id")?);
        tell(&authority, &id, &task, &text(&said)).await
    }),
    function!(TELL_TOOL, |call| {
        let progress = Live::argument(&call, "progress");
        let name: Value = call.get("name")?;
        let line = format!("Running {}", to_text(&name));
        progress.call::<Value>("", [line]).await
    }),
    function!(DO_PREVIEW, |call| {
        let restart = Restart {
            side: Side::given(&call)?,
            holder: Live::argument(&call, "holder"),
            progress: Live::argument(&call, "progress"),
            folder: call.get("cwd")?,
            context: call.get("context")?,
        };
        restart.run(call.get("target")?).await
    }),
];

/// The settings, the keys and the folder of the chat for the thread of another agent.
async fn give_scope(call: &Call, authority: &Live<'_>, policy: &Live<'_>, task: &str) -> Step<()> {
    let home: Value = authority.field("profile_id").await?;
    let is_served = "terminal_backends.local:_is_routed_home";
    // The profile of the program itself has no name here, as in its own answers. The name decides which container the
    // tools use.
    let profile: Value = if is_true(&authority.function(is_served, [&home]).await?) {
        let name = "gateway.session_authorities:served_profile_name";
        authority.function(name, [home]).await?
    } else {
        "".into()
    };
    let of_policy = |name| authority.other(&format!("gateway.session_policy:{name}"));
    let of_chat = |name| authority.other(&format!("gateway.session_context:{name}"));
    let give = async {
        // The answer of this agent is one event, so nothing may end later than the agent.
        let named = json!({
            "session_key": task, "session_id": task, "cwd": policy.field::<Value>("cwd").await?, "profile": profile,
            "async_delivery": false,
        });
        let before = of_chat("set_session_vars")
            .part_of_named("", (), named)
            .await?;
        let work = async {
            let bind = of_policy("bind_turn_workspace");
            bind.call::<IgnoredAny>("", (policy, task)).await?;
            call.give::<IgnoredAny>(Value::Null).await
        };
        let done = work.await;
        let unbind = of_policy("unbind_turn_workspace");
        unbind.call::<IgnoredAny>("", [task]).await?;
        let clear = of_chat("clear_session_vars");
        clear.call::<IgnoredAny>("", [before]).await?;
        done.map(drop)
    };
    let named = json!({"authority": authority});
    let rules = of_policy("policy_scope");
    let in_rules = rules.within_named("", [policy], named, give);
    let owner = authority.other("gateway.session_authorities:owner_scope");
    let named = json!({"hydrate_secrets": true});
    owner.within_named("", [authority], named, in_rules).await
}

/// Ends the agent of a side question.
async fn end_question(stop: &Live<'_>, why: Value) -> Step<()> {
    stop.call::<IgnoredAny>("stopped.set", ()).await?;
    let agent = stop.hold("_lock", stop.child("_fork")).await?;
    let Some(agent) = agent else {
        return Ok(());
    };
    let end = "agent.interrupt_compat:request_hard_interrupt";
    stop.function::<IgnoredAny>(end, (agent, why))
        .await
        .map(drop)
}

const ROUTE: &str = "gateway.session_tui_side:_resolve_runtime";
const AGENT: &str = "gateway.session_tui_side:_side_agent";
const SCOPE: &str = "gateway.session_tui_side:_side_scope";
const START: &str = "gateway.session_tui_side:_spawn";
const RUN: &str = "gateway.session_tui_side:_spawn.<locals>.run";
const BACKGROUND: &str = "gateway.session_tui_side:background";
const DO_BACKGROUND: &str = "gateway.session_tui_side:background.<locals>.body";
const QUESTION: &str = "gateway.session_tui_side:btw";
const DO_QUESTION: &str = "gateway.session_tui_side:btw.<locals>.body";
const PREVIEW: &str = "gateway.session_tui_side:preview_restart";
const TELL: &str = "gateway.session_tui_side:preview_restart.<locals>.progress";
const DO_PREVIEW: &str = "gateway.session_tui_side:preview_restart.<locals>.body";
const TELL_TOOL: &str = "gateway.session_tui_side:preview_restart.<locals>.body.<locals>.<lambda>";
const FINAL_TEXT: &str = "tui_gateway.methods_prompt:_final_response_text";

/// What a request must have.
struct Wanted<'a> {
    prefix: String,
    /// The parameter with the text for the agent.
    text: &'a str,
    optional: &'a [&'a str],
    has_files: bool,
}

/// Checks a request for another agent. A client without the right, or without the chat, is refused. The result has the
/// chat, its settings, the text and a name for the work.
async fn admit(
    client: &Live<'_>,
    chat: &Live<'_>,
    params: &Params,
    wanted: &Wanted<'_>,
) -> Step<Value> {
    let mut names = vec!["session_id", "profile", wanted.text];
    names.extend(wanted.optional);
    names.extend(wanted.has_files.then_some("attachments"));
    check_names(params, &names)?;
    let id: Value = chat.field("session_id").await?;
    let said = params.get(wanted.text).and_then(Value::as_str);
    let is_good = |name: &&str| {
        let value = params.get(*name).filter(|value| !value.is_null());
        value.is_none_or(is_text)
    };
    let said = said.filter(|said| !strip(said).is_empty());
    let has_id = id.as_str().is_some_and(|id| !id.is_empty());
    let Some(said) = said.filter(|_| has_id && wanted.optional.iter().all(is_good)) else {
        return Err(refusal("invalid_params"));
    };
    let authority = client.part("authority").await?;
    let live = authority.make("sessions.get", [&id]).await?;
    let Some(live) = live else {
        return Err(refusal("not_found"));
    };
    authorize(client, chat, params, "session:submit").await?;
    // The answer goes to the clients that have the chat open.
    if !is_true(&client.call("subscriptions.__contains__", [id]).await?) {
        return Err(not_open(client).await?);
    }
    authority
        .call::<Value>("_require_admission_open", ())
        .await?;
    let policy = "gateway.session_policy:policy_for_source";
    let args = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    let Some(policy) = client.made_by(policy, args).await? else {
        return Err(refusal("permission_denied"));
    };
    let id = uuid::Uuid::new_v4().simple().to_string();
    let task = format!("{}_{}", wanted.prefix, &id[..6]);
    let items = (live, policy, said, task);
    Ok(json!(Tuple { items }))
}

/// A request that is good, before the thread for it starts.
pub(super) struct Asked<'a> {
    pub(super) authority: Live<'a>,
    pub(super) live: Option<Live<'a>>,
    pub(super) policy: Option<Live<'a>>,
    /// Its name, such as `bg_1a2b3c`.
    pub(super) task: String,
    pub(super) text: String,
}

impl<'a> Asked<'a> {
    async fn of(
        client: &Live<'a>,
        chat: &Live<'_>,
        params: &Params,
        wanted: &Wanted<'_>,
    ) -> Step<Self> {
        let mut named = json!({});
        if wanted.has_files {
            named["attachments"] = true.into();
        }
        if wanted.text != "text" {
            named["required"] = wanted.text.into();
        }
        if !wanted.optional.is_empty() {
            let items = wanted.optional;
            named["optional"] = json!(Tuple { items });
        }
        let admit = client.other("gateway.session_tui_side:_admit");
        let args = (client, chat, params, &wanted.prefix);
        let found = admit.part_of_named("", args, named).await?;
        Ok(Self {
            authority: client.part("authority").await?,
            live: found.item(0).await?,
            policy: found.item(1).await?,
            text: found.value(2).await?,
            task: found.value(3).await?,
        })
    }

    pub(super) fn known(&self) -> Value {
        json!({
            "authority": self.authority, "live": self.live, "policy": self.policy, "task_id": self.task,
            "text": self.text,
        })
    }

    /// Starts the work in another thread. The client gets the name of the work at once.
    pub(super) async fn start(
        &self,
        chat: &Live<'_>,
        event: &str,
        body: Option<Live<'_>>,
        named: Value,
    ) -> Step<Value> {
        let start = self.authority.other(START);
        let args = (&self.authority, chat, &self.task, event, body);
        start.call_named("", args, named).await
    }
}

/// The work of one other agent for an open chat, in its thread.
pub(super) struct Side<'a> {
    pub(super) authority: Live<'a>,
    pub(super) live: Live<'a>,
    pub(super) policy: Live<'a>,
    /// Its name, such as `bg_1a2b3c`.
    pub(super) task: String,
    pub(super) text: String,
}

impl<'a> Side<'a> {
    pub(super) fn given(call: &'a crate::rules::Call) -> Option<Self> {
        Some(Self {
            authority: Live::argument(call, "authority"),
            live: Live::argument(call, "live"),
            policy: Live::argument(call, "policy"),
            task: call.get("task_id")?,
            text: call.get("text")?,
        })
    }

    /// Does the work in the folder of the chat, with the settings and the keys of its profile.
    pub(super) async fn in_scope<T>(&self, work: impl Future<Output = Step<T>>) -> Step<T> {
        let args = (&self.authority, &self.policy, &self.task);
        self.authority.other(SCOPE).within("", args, work).await
    }

    /// An agent with the model and the tools of the chat. Its own chat is in the storage under the name of the work.
    pub(super) async fn agent(&self, own: Value) -> Step<Live<'a>> {
        let args = (&self.authority, &self.policy, &self.live, &self.task);
        self.authority
            .other(AGENT)
            .part_of_named("", args, own)
            .await
    }

    async fn route(&self) -> Step<(Value, Params)> {
        let args = (&self.authority, &self.policy);
        let route: Tuple<(Value, Params)> = self.authority.function(ROUTE, args).await?;
        Ok(route.items)
    }

    async fn new_agent(&self, own: Params) -> Step<Live<'a>> {
        let (authority, policy) = (&self.authority, &self.policy);
        let runner = authority.part("runner").await?;
        let (model, runtime) = self.route().await?;
        let config = policy.part_of("config", [authority]).await?;
        let from = "gateway.session_worker_construct:session_routing";
        let from: Params = authority.function(from, (authority, policy)).await?;
        let from = |name: &str| from.get(name).cloned().unwrap_or_default();
        let checkpoints = "gateway.run:_checkpoint_agent_kwargs";
        let mut named: Params = authority.function(checkpoints, [&config]).await?;
        for name in [
            "api_key",
            "base_url",
            "provider",
            "requested_provider",
            "api_mode",
            "command",
            "args",
            "credential_pool",
            "max_tokens",
            "capabilities",
        ] {
            if let Some(value) = runtime.get(name) {
                named.insert(name.to_owned(), value.clone());
            }
        }
        let of_agent: Value = config.call("get", ["agent"]).await?;
        let off = "agent.skill_utils:parse_config_string_list";
        let off: Value = authority
            .function(off, [&of_agent["disabled_toolsets"]])
            .await?;
        let route: Value = self.live.field("route").await?;
        let other_model = match runner.child("_refresh_fallback_model").await? {
            Some(find) => find.call("", ()).await?,
            None => Value::Null,
        };
        let extra = runtime.get("request_overrides").filter(|it| is_true(it));
        let is_bare: Value = policy.field("ignore_rules").await?;
        let must_have = from("require_parameters");
        let more = json!({
            "model": model, "max_iterations": policy.field::<Value>("max_turns").await?, "quiet_mode": true,
            "verbose_logging": false,
            "enabled_toolsets": new("builtins:list", [policy.make("current_toolsets", [&config]).await?], json!({})),
            "disabled_toolsets": Some(off).filter(is_true),
            "reasoning_config": policy.call::<Value>("current_reasoning_config", (&runner, &route)).await?,
            "service_tier": policy.call::<Value>("current_service_tier", (&runner, &route)).await?,
            "request_overrides": extra.cloned().unwrap_or_else(|| json!({})),
            "providers_allowed": from("only"), "providers_ignored": from("ignore"), "providers_order": from("order"),
            "provider_sort": from("sort"),
            "provider_require_parameters": if must_have.is_null() { false.into() } else { must_have },
            "provider_data_collection": from("data_collection"), "session_id": self.task,
            "platform": policy.field::<Value>("platform").await?, "persistence": authority.child("persistence").await?,
            "fallback_model": other_model, "load_soul_identity": !is_true(&is_bare), "skip_memory": is_bare,
            "side_agent": true,
        });
        named.extend(more.as_object().cloned().unwrap_or_default());
        named.extend(own);
        let class = authority.other("run_agent:AIAgent");
        class.part_of_named("", (), named.into()).await
    }

    /// `/bg`: the agent does what the text says, to the end.
    async fn do_task(&self, holder: &Live<'_>, files: Value) -> Step<Value> {
        let any = &self.authority;
        let work = async {
            let agent = self.agent(json!({})).await?;
            holder.call::<Value>("__setitem__", (0, &agent)).await?;
            let run = async {
                let message = "tui_gateway.side_attachments:side_run_message";
                let message = new(message, (&agent, &self.text, files), json!({}));
                let named = json!({"user_message": message, "task_id": self.task});
                agent.make_named("run_conversation", (), named).await
            };
            let result = run.await;
            // The memory, the programs and the connections of the agent end here.
            except(agent.call::<Value>("close", ()).await)?.ok();
            result
        };
        let result = self.in_scope(work).await?;
        any.function(FINAL_TEXT, [result]).await
    }
}

// ---- The text and the files of the person ----

/// The text with the content of the files that it names, for an agent without tools.
async fn with_files(authority: &Live<'_>, live: Option<&Live<'_>>, said: String) -> Step<String> {
    let has_file = said.starts_with("@file:") || said.contains("\n@file:");
    let Some(live) = live.filter(|_| has_file) else {
        return Ok(said);
    };
    let read = async {
        let read = "gateway.session_context_refs:inbound_references";
        let args = (
            authority.child("runner").await?,
            live.child("source").await?,
            live.field::<Value>("route").await?,
            said,
        );
        authority.function(read, args).await
    };
    let scope = authority.other("gateway.session_authorities:owner_scope");
    let named = json!({"hydrate_secrets": true});
    let found = scope.within_named("", [authority], named, read);
    let found: Tuple<(String, Value)> = found.await?;
    let (said, refused) = found.items;
    if refused.is_null() {
        Ok(said)
    } else {
        Err(wrong("text").explain(refused))
    }
}

/// The copies of the files of the request. A later change of a file does not change what the agent reads.
async fn files(authority: &Live<'_>, params: &Params) -> Step<Value> {
    let Some(files) = params.get("attachments") else {
        return Ok(json!([]));
    };
    let copy = "gateway.session_busy_controls:steer_attachments";
    let copies: Tuple<(Value, Value)> = authority.function(copy, (authority, files)).await?;
    Ok(copies.items.0)
}

// ---- The other thread ----

/// Whether the person stopped the work, and nothing of it runs any more.
async fn is_given_up(holder: Option<&Live<'_>>) -> Step<bool> {
    let Some(holder) = holder else {
        return Ok(false);
    };
    if holder.length().await? == 0 {
        return Ok(false);
    }
    let Some(work) = holder.item(0).await? else {
        return Ok(false);
    };
    match work.child("abandoned").await? {
        Some(is_given_up) => Ok(is_true(&is_given_up.call("", ()).await?)),
        None => Ok(false),
    }
}

/// The work in its thread. The gateway waits for it before it stops.
struct Start<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    task: String,
    event: String,
    /// Does the work and gives the answer.
    body: Live<'a>,
    /// A list with the agent, so that the gateway can stop it.
    holder: Option<Live<'a>>,
}

impl Start<'_> {
    async fn now(&self, extra: Value) -> Step<Value> {
        let authority = &self.authority;
        let all = if let Some(all) = authority.child("_side_agents").await? {
            all
        } else {
            let all = authority.other("builtins:dict").part_of("", ()).await?;
            authority.set("_side_agents", &all).await?;
            all
        };
        let now = authority.made_by("asyncio:get_running_loop", ()).await;
        let now = match now {
            Err(error) if error.is("builtins:RuntimeError") => None,
            now => now?,
        };
        let known = json!({
            "authority": authority, "ref": self.chat, "task_id": self.task, "event_type": self.event,
            "body": self.body, "holder": self.holder, "ledger": all, "loop": now,
            "extra": if is_true(&extra) { extra } else { json!({}) },
        });
        let run = authority.callback(RUN, known, &[]).await?;
        let named = json!({
            "target": run, "name": format!("side-agent-{}", self.task), "daemon": true,
        });
        let thread = authority.other("threading:Thread");
        let thread = thread.part_of_named("", (), named).await?;
        all.call::<Value>("__setitem__", (&thread, &self.holder))
            .await?;
        if let Err(error) = thread.call::<Value>("start", ()).await {
            all.call::<Value>("pop", (thread, Value::Null)).await?;
            return Err(error);
        }
        let tell = "gateway.session_runtime_workers:publish_work_count";
        authority.function::<Value>(tell, [authority]).await?;
        Ok(json!({"task_id": self.task}))
    }

    async fn run(&self, extra: Params) -> Step<()> {
        let answer: Value = match except(self.body.call("", ()).await)? {
            Ok(answer) => answer,
            Err(error) => {
                let why = why(&error);
                tracing::warn!("Side agent {} failed: {why}", self.task);
                format!("error: {why}").into()
            }
        };
        let id: Value = self.chat.field("session_id").await?;
        let live = self.authority.make("sessions.get", [&id]).await?;
        if let Some(live) = live
            && !is_given_up(self.holder.as_ref()).await?
        {
            let mut answer = json!({"task_id": self.task, "text": text(&answer)});
            for (name, value) in extra {
                answer[name] = value;
            }
            let named = json!({"event_type": self.event});
            let publish = "event_stream.publish";
            live.call_named::<Value>(publish, (id, answer), named)
                .await?;
        }
        Ok(())
    }

    /// The gateway does not wait for this thread any more.
    async fn end(&self, all: &Live<'_>, now: Option<Live<'_>>) -> Step<()> {
        let thread = new("threading:current_thread", (), json!({}));
        all.call::<Value>("pop", (thread, Value::Null)).await?;
        if let Some(now) = now {
            let count = "gateway.session_runtime_workers:persist_work_count";
            let count = self.authority.other(count);
            let later = now.call::<Value>("call_soon_threadsafe", (count, &self.authority));
            match later.await {
                // The gateway stopped already.
                Err(error) if error.is("builtins:RuntimeError") => {}
                later => {
                    later?;
                }
            }
        }
        Ok(())
    }
}

/// What went wrong. A refusal names its reason, for example `workspace_unavailable (cwd: /old)`.
fn why(error: &HermesError) -> String {
    let get = |name: &str| {
        Some(error.field(name))
            .filter(|value| is_true(value))
            .map(to_text)
    };
    let reason = get("reason").unwrap_or_else(|| error.text());
    match (get("field"), get("detail")) {
        (Some(field), Some(detail)) => format!("{reason} ({field}: {detail})"),
        _ => reason,
    }
}

// ---- The three requests ----

/// A list with one place for the agent, in Python.
pub(super) async fn new_holder<'a>(any: &Live<'a>, held: Value) -> Step<Live<'a>> {
    any.other("builtins:list").part_of("", [[held]]).await
}

async fn background(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let wanted = Wanted {
        prefix: "bg".to_owned(),
        text: "text",
        optional: &[],
        has_files: true,
    };
    let mut side = Asked::of(client, chat, params, &wanted).await?;
    side.text = with_files(&side.authority, side.live.as_ref(), side.text).await?;
    let files = files(&side.authority, params).await?;
    let holder = new_holder(client, Value::Null).await?;
    let mut known = side.known();
    known["holder"] = json!(holder);
    known["files"] = files;
    let body = client.callback(DO_BACKGROUND, known, &[]).await?;
    let named = json!({"holder": holder});
    side.start(chat, "background.complete", body, named).await
}

/// `/btw`: a question about the chat, and the chat stays as it is.
async fn question(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let wanted = Wanted {
        prefix: "btw".to_owned(),
        text: "text",
        optional: &[],
        has_files: true,
    };
    let mut side = Asked::of(client, chat, params, &wanted).await?;
    let said = side.text.clone();
    let authority = side.authority.clone();
    side.text = with_files(&authority, side.live.as_ref(), side.text).await?;
    let files = files(&authority, params).await?;
    let agent = authority.make("agent", [chat]).await?;
    let lines = match &agent {
        Some(agent) => agent.child("_session_messages").await?,
        None => None,
    };
    let lines = match lines {
        Some(lines) if lines.is_true().await? => json!([lines]),
        _ => json!([]),
    };
    // A copy, because the agent of the chat goes on.
    let copy = client.other("builtins:list").part_of("", lines).await?;
    // A chat without an agent has its lines only in the storage.
    let target = if copy.is_true().await? {
        Value::Null
    } else {
        let target = "gateway.session_local_recovery:transcript_target";
        client.function(target, (&authority, chat)).await?
    };
    let stop = client.other("gateway.session_tui_side:_SideQuestionStop");
    let stop = stop.part_of("", ()).await?;
    let mut known = side.known();
    let more = json!({
        "session_id": chat.field::<Value>("session_id").await?, "agent": agent, "snapshot": copy, "target": target,
        "handle": stop, "files": files,
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        known[name] = value.clone();
    }
    let body = client.callback(DO_QUESTION, known, &[]).await?;
    let holder = new_holder(client, json!(stop)).await?;
    let named = json!({"extra": {"question": said}, "holder": holder});
    side.start(chat, "btw.complete", body, named).await
}

struct Question<'a> {
    side: Side<'a>,
    id: Value,
    /// The agent of the chat. The answer comes from a copy of it.
    agent: Option<Live<'a>>,
    stop: Live<'a>,
    files: Value,
}

impl<'a> Question<'a> {
    async fn answer(&self, known: Live<'a>, target: Value) -> Step<Value> {
        let side = &self.side;
        let any = &side.authority;
        let lines = if known.is_true().await? {
            known
        } else {
            messages(&store(any).await?, &target, json!({})).await?
        };
        let work = async {
            let (model, runtime) = side.route().await?;
            let mut route = json!({"model": model, "session_id": self.id});
            for name in ["provider", "base_url", "api_key", "api_mode"] {
                route[name] = runtime.get(name).cloned().unwrap_or_default();
            }
            // A helper that reads only text cannot see a picture, so a new agent of the chat answers.
            let own = if is_true(&self.files) && self.agent.is_none() {
                Some(side.agent(json!({})).await?)
            } else {
                None
            };
            let named = json!({
                "parent_agent": self.agent.as_ref().or(own.as_ref()), "main_runtime": route,
                "on_fork": self.stop.part("set_fork").await?, "should_stop": self.stop.part("stopped.is_set").await?,
                "attachments": self.files,
            });
            let answer = any.other("agent.side_question:answer_side_question");
            let answer = answer.call_named::<Value>("", (&side.text, lines), named);
            let answer = answer.await;
            if let Some(own) = own {
                own.call::<Value>("close", ()).await?;
            }
            answer
        };
        let answer = side.in_scope(work).await?;
        Ok(if is_true(&answer) { answer } else { "".into() })
    }
}

/// The desktop app shows a web page of the project, and its server is not there. A hidden agent starts the server again.
async fn preview(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let wanted = Wanted {
        prefix: "preview".to_owned(),
        text: "url",
        optional: &["cwd", "context"],
        has_files: false,
    };
    let side = Asked::of(client, chat, params, &wanted).await?;
    let id: Value = chat.field("session_id").await?;
    let target = "gateway.session_local_recovery:transcript_target";
    let target: Value = client.function(target, (&side.authority, chat)).await?;
    let holder = new_holder(client, Value::Null).await?;
    let known = json!({"authority": side.authority, "session_id": id, "task_id": side.task});
    let progress = client.callback(TELL, known, &["text"]).await?;
    let word = |name: &str| {
        let word = params.get(name).map_or_else(String::new, text);
        strip(&word).to_owned()
    };
    let mut known = side.known();
    known["holder"] = json!(holder);
    known["progress"] = json!(progress);
    known["target"] = target;
    known["cwd"] = word("cwd").into();
    known["context"] = word("context").into();
    let body = client.callback(DO_PREVIEW, known, &[]).await?;
    let named = json!({"holder": holder});
    side.start(chat, "preview.restart.complete", body, named)
        .await
}

/// Tells the desktop app what the hidden agent does now.
async fn tell(authority: &Live<'_>, id: &Value, task: &str, said: &str) -> Step<Value> {
    let said = strip(said);
    if said.is_empty() {
        return Ok(Value::Null);
    }
    if let Some(live) = authority.make("sessions.get", [id]).await? {
        let frame = json!({"task_id": task, "text": said});
        let named = json!({"event_type": "preview.restart.progress"});
        let publish = "event_stream.publish";
        live.call_named::<Value>(publish, (id, frame), named)
            .await?;
    }
    Ok(Value::Null)
}

struct Restart<'a> {
    side: Side<'a>,
    holder: Live<'a>,
    progress: Live<'a>,
    folder: String,
    /// What the desktop app knows about the page.
    context: String,
}

impl Restart<'_> {
    async fn run(&self, target: Value) -> Step<Value> {
        let (side, folder) = (&self.side, &self.folder);
        let any = &side.authority;
        let checked = "tui_gateway.methods_prompt:_validated_preview_cwd";
        let checked: Value = any.function(checked, [folder]).await?;
        let lines = if is_true(&target) {
            json!(messages(&store(any).await?, &target, json!({})).await?)
        } else {
            json!([])
        };
        let history = "tui_gateway.agent_callbacks:_preview_restart_history";
        let history = any.other(history).part_of("", [lines]).await?;
        let has_history = history.is_true().await?;
        let prompt = "tui_gateway.methods_prompt:_preview_restart_prompt";
        let args = (&side.text, folder, &self.context, has_history);
        let prompt: Value = any.function(prompt, args).await?;
        let work = async {
            if is_true(&checked) {
                let set = "tools.terminal_tool:register_task_env_overrides";
                let args = (&side.task, json!({"cwd": checked}));
                any.function::<Value>(set, args).await?;
            }
            let run = async {
                let start = "Starting hidden restart agent";
                self.progress.call::<Value>("", [start]).await?;
                let known = json!({"progress": self.progress});
                let wanted = ["_id", "name", "_args"];
                let tell = any.callback(TELL_TOOL, known, &wanted).await?;
                // Nobody closes this agent, because its programs would end with it, and the server is one of them.
                let agent = side.agent(json!({
                    "enabled_toolsets": ["terminal", "file"], "disabled_toolsets": null, "session_db": null,
                    "skip_memory": true, "tool_start_callback": tell,
                }));
                let agent = agent.await?;
                let hold = self.holder.call::<Value>("__setitem__", (0, &agent));
                hold.await?;
                let named = json!({
                    "user_message": prompt, "task_id": side.task,
                    "conversation_history": has_history.then_some(&history),
                });
                agent.make_named("run_conversation", (), named).await
            };
            let result = run.await;
            let clear = "tools.terminal_tool:clear_task_env_overrides";
            except(any.function::<Value>(clear, [&side.task]).await)?.ok();
            result
        };
        let result = side.in_scope(work).await?;
        any.function(FINAL_TEXT, [result]).await
    }
}
