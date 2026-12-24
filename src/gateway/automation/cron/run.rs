//! The run of a timed job in the program that owns the profile.

use serde_json::{Value, json};

use super::owner::{cancellations, request_of};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::{Dictionary, is_dictionary},
    },
    busy::{NONE, made, values},
    delivery::objects::translated,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true, is_word, members},
    },
    turn::tools::{all_of, attributes, tell},
};

const RUN: &str = "gateway.session_cron:_run_identified";
const REFUSES: &str = "gateway.session_cron:refuses_input";
const OWN: &[&str] = &[
    "authority",
    "ref",
    "policy",
    "source",
    "row",
    "run_job",
    "job",
];
/// What a run tells the timer about itself. The timer waits longer, or tries again.
const FLAGS: [&str; 3] = [
    "_model_unreachable",
    "_session_storage_busy",
    "_quota_hold_seconds",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_cron:scheduler_execution_id",
        |call, job_id: Value, request_id: String| async {
            let name = Live::name(call, "gateway.session_cron:cron_request_id");
            let start: String = name.call("", (job_id, "")).await?;
            Ok(match request_id.strip_prefix(&start) {
                Some(id) => id.to_owned(),
                None => request_id,
            })
        }
    ),
    flow!(RUN, |call, execution_id: Value| async {
        let run = Live::argument(call, "run_job");
        let identity = |name: &str| run.other(&format!("cron.execution_identity:{name}"));
        let find = "cron.executions:get_execution";
        let row: Option<Value> = run.function(find, [&execution_id]).await?;
        let row = row.filter(is_true).unwrap_or_else(|| json!({}));
        let job = Object::argument("job");
        // Another thread asked for this run, so the name of the run must come to this thread too.
        let enter = identity("enter_cron_execution");
        let token = enter.part_of("", (&job, &execution_id, row)).await?;
        let mut named = all_of(call, "kwargs").await?;
        named.put("execution_id", execution_id);
        let result = run.make_named("", [job], json!(named)).await;
        tell(&identity("exit_cron_execution"), "", [token]).await?;
        result
    })
    .keeps(&["run_job", "job", "kwargs"]),
    flow!("gateway.session_cron:_local_cron_policy", |call| async {
        match Live::optional(call, "source") {
            Some(source) => local_policy(&Live::argument(call, "authority"), &source).await,
            None => Ok(None),
        }
    })
    .keeps(OWN),
    flow!(REFUSES, |call| async {
        let owner = Live::argument(call, "authority");
        let chat = Object::argument("ref.session_id");
        let open = owner.make("sessions.get", [chat]).await?;
        let source = match open {
            Some(open) => open.child("source").await?,
            None => None,
        };
        let mut policy = Live::optional(call, "policy");
        if policy.is_none() {
            let find = "gateway.session_cron:_local_cron_policy";
            policy = owner.made_by(find, (&owner, &source)).await?;
        }
        let Some(policy) = policy else {
            return Ok(false);
        };
        let request = request_of(&policy).await?;
        let row = Live::argument(call, "row");
        let keys = ["payload", "request_id", "principal_id"];
        let [content, id, principal]: [Value; 3] = values(&row, &keys).await?;
        let text = request.some("extra_prompt").cloned();
        let text = text.unwrap_or_else(|| "".into());
        if content != json!({"text": text}) || id != request.value("request_id") {
            return Ok(true);
        }
        Ok(match source {
            Some(source) => source.field::<Value>("user_id").await? != principal,
            None => true,
        })
    })
    .keeps(OWN),
    flow!("gateway.session_cron:execute", |call| async {
        execute(&Live::argument(call, "authority")).await
    })
    .keeps(OWN),
];

/// The rules of a chat that belongs to a timed job. It only looks, and changes nothing.
async fn local_policy<'a>(owner: &Live<'a>, source: &Live<'_>) -> Done<Option<Live<'a>>> {
    let [app, chat] = attributes(source, ["platform", "chat_id"]).await?;
    if !is_word(&app, "local") || chat.is_null() {
        return Ok(None);
    }
    let run = owner.part("runner").await?;
    let profile: Value = match run.child("session_authorities").await? {
        Some(all) => all.call("profile_name", [owner]).await?,
        None => Value::Null,
    };
    let apps = if profile.is_null() {
        run.child("adapters").await?
    } else {
        match run.child("_profile_adapters").await? {
            Some(all) => all.make("get", [profile]).await?,
            None => None,
        }
    };
    let app = match apps {
        Some(apps) => apps.make("get", [app]).await?,
        None => None,
    };
    let policies = match app {
        Some(app) => app.child("policies").await?,
        None => None,
    };
    let policy = match policies {
        Some(policies) => policies.make("get", [chat]).await?,
        None => None,
    };
    let Some(policy) = policy else {
        return Ok(None);
    };
    let source: Value = policy.field("source").await?;
    Ok((source == "cron").then_some(policy))
}

/// The answer to a message that a person writes into the chat of a job. Only the job itself runs there.
async fn refuse(owner: &Live<'_>, admission: Value) -> Done<Value> {
    let text = translated(owner, "gateway.errors.cron_session_read_only", json!({})).await?;
    let result = json!({
        "result": {
            "final_response": "",
            "messages": [],
            "failed": true,
            "completed": false,
            "error": text,
            "error_surface": {
                "layer": "gateway",
                "code": "cron_session_read_only",
                "retryable": false,
            },
        },
        "usage": {},
    });
    owner.put("pending_results", admission, result).await?;
    Ok(text.into())
}

/// One run of a job, as a turn in the chat of the job.
async fn execute(owner: &Live<'_>) -> Done<Value> {
    let (place, row, policy) = (
        owner.given("ref"),
        owner.given("row"),
        owner.given("policy"),
    );
    let request = request_of(&policy).await?;
    let [admission, id]: [Value; 2] = values(&row, &["admission_id", "request_id"]).await?;
    if owner
        .function(REFUSES, (owner, &place, &row, &policy))
        .await?
    {
        return refuse(owner, admission).await;
    }
    let all = cancellations(owner).await?;
    let event = made("threading:Event", &NONE);
    let cancel = all.part_of("setdefault", (&admission, event)).await?;
    let job = request.value("cron_job");
    let Some(mut content) = Dictionary::of(&job).filter(|_| is_dictionary(&job)) else {
        return Err(HermesError::new(
            "builtins:TypeError",
            "the job is not a dictionary",
        ));
    };
    let name = content.value("id");
    let run: String = owner
        .function("gateway.session_cron:scheduler_execution_id", (&name, id))
        .await?;
    content.put("execution_id", run.as_str());
    let job = owner.other("builtins:dict").part_of("", [content]).await?;
    let bind = owner.other("gateway.session_cron:bind_execution");
    let chat: Value = place.field("session_id").await?;
    let token = must(bind.make("", (owner, &chat, name, &run)).await?)?;
    let step = Run {
        owner,
        job: &job,
        id: &run,
        prompt: request.value("extra_prompt"),
        cancel: &cancel,
    };
    let result = step.work(&chat, &admission, &row).await;
    let progress = owner.other("cron.scheduler_liveness:owner_progress");
    tell(&progress, "pop", (&run, Value::Null)).await?;
    tell(
        &owner.other("gateway.session_cron:_execution"),
        "reset",
        [token],
    )
    .await?;
    tell(&all, "pop", (admission, Value::Null)).await?;
    result
}

struct Run<'a, 'b> {
    owner: &'b Live<'a>,
    job: &'b Live<'a>,
    id: &'b str,
    prompt: Value,
    cancel: &'b Live<'a>,
}

impl Run<'_, '_> {
    async fn work(&self, chat: &Value, admission: &Value, row: &Live<'_>) -> Done<Value> {
        let owner = self.owner;
        let home = super::super::tools::storage(owner).await?;
        let home: Value = home.field("scope.profile_dir").await?;
        let scope = owner.other("gateway.run:_profile_runtime_scope");
        let turn = owner.other("agent.runtime_scope:bind_turn");
        let fence = made("agent.runtime_scope:claim_fence", &[row]);
        let result = scope.within("", [home], async {
            turn.within("", (chat, admission, fence), self.start())
                .await
        });
        let result = result.await?;
        let part = |index: usize| result.get(index).cloned().unwrap_or_default();
        let (is_good, text) = (part(0), part(2));
        let mut flags = Dictionary::default();
        for name in FLAGS {
            // The run writes these words into its own copy of the job.
            if self.job.says("__contains__", [name]).await? {
                flags.put(name, self.job.call::<Value>("__getitem__", [name]).await?);
            }
        }
        let state = json!({
            "result": {
                "final_response": text,
                "cron_result": result,
                "cron_job_flags": flags,
                "failed": !is_true(&is_good),
                "completed": is_good,
            },
            "usage": {},
        });
        owner.put("pending_results", admission, state).await?;
        if is_true(&is_good) {
            return Ok(text);
        }
        let error = Some(part(3)).filter(is_true);
        let error = error.map_or_else(|| "cron execution failed".into(), |error| str_of(&error));
        Err(HermesError::new("builtins:RuntimeError", error))
    }

    /// Runs the agent in another thread, and gives it the stops of the person.
    async fn start(&self) -> Done<Vec<Value>> {
        let owner = self.owner;
        // A stop that a person asked for has a reason, so the run looks at it first.
        let request = made("cron.cancellation:CancelRequest", &[self.id]);
        let stop = made(
            "cron.cancellation:_CombinedCancelEvent",
            &(request, self.cancel),
        );
        let work = (
            Object::name(RUN),
            Object::name("cron.scheduler:run_job"),
            self.job,
            self.id,
        );
        let named = json!({"extra_prompt": self.prompt, "cancel_event": stop});
        let thread = owner.other("asyncio:to_thread");
        let result: Value = thread.call_named("", work, named).await?;
        members(&result).cloned().ok_or_else(|| {
            HermesError::new("builtins:TypeError", "the result of the job is not a tuple")
        })
    }
}
