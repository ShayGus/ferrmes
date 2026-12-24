//! A service from outside starts a timed job over the control socket of the gateway. The dashboard starts one by hand
//! in the same way.

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    delivery::objects::shown,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    turn::tools::{all_of, attributes, each_of, in_new_thread, tell},
};

const HANDLER: &str = "gateway.cron_fire:_profile_verb.<locals>._handler";
const WORK: &str = "gateway.cron_fire:_run_detached.<locals>._fire";
const DETACHED: &str = "gateway.cron_fire:_run_detached";
const VERB: &str = "gateway.cron_fire:_profile_verb";
const COUNTER: &str = "gateway.cron_fire:_ADMISSIONS";
const PROVIDERS: &str = "cron.scheduler_provider";
const SERVICE_ERROR: &str = "gateway unreachable; retry";
const OWN: &[&str] = &[
    "runner", "loop", "admit", "params", "release", "fire_fn", "args", "kwargs",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.cron_fire:admissions_in_flight", |call| async {
        Live::name(call, COUNTER).call::<usize>("count", ()).await
    }),
    flow!(
        "gateway.cron_fire:_served_profile",
        |call, home: Value| async {
            let items = served_profile(&Live::argument(call, "runner"), &home).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.cron_fire:_wait_for_scheduler",
        |call, received_at: f64| async {
            let run = Live::argument(call, "runner");
            let longest: f64 = run
                .other("gateway.cron_fire:FIRE_STARTUP_WAIT_SECONDS")
                .field("")
                .await?;
            loop {
                let ready = "gateway.cron_fire:startup_verdict";
                let is_ready: Option<bool> = run.function(ready, [&run]).await?;
                let provider = run.child("_cron_provider").await?;
                if is_ready == Some(true) && provider.is_some() {
                    return Ok(provider);
                }
                let now: f64 = run.function("gateway.cron_fire:time.monotonic", ()).await?;
                if is_ready == Some(false) || now >= received_at + longest {
                    return Ok(None);
                }
                let pause = Object::name("gateway.cron_fire:_POLL_SECONDS");
                let sleep = run.other("gateway.cron_fire:time.sleep");
                tell(&sleep, "", [pause]).await?;
            }
        }
    )
    .keeps(OWN),
    flow!(DETACHED, |call, job_id: Value| async {
        let near = Live::argument(call, "fire_fn");
        let known = json!({
            "job_id": job_id,
            "release": Object::argument("release"),
            "fire_fn": near,
            "args": Object::argument("args"),
            "kwargs": Object::argument("kwargs"),
        });
        let work = must(near.callback(WORK, known, &[]).await?)?;
        let name = format!("cron-fire-{}", shown(&job_id));
        in_new_thread(&near, work, vec![], json!({}), &name).await
    })
    .keeps(OWN),
    inner!(WORK, |call, job_id: Value| async {
        let work = Live::argument(call, "fire_fn");
        let args = each_of(&Live::argument(call, "args")).await?;
        let named = json!(all_of(call, "kwargs").await?);
        let result = work.later_named("", args, named).await;
        tell(&Live::argument(call, "release"), "", ()).await?;
        if let Err(error) = except(result)? {
            tracing::error!("cron fire for {} failed: {}", shown(&job_id), error.text());
        }
        Ok(())
    })
    .keeps(OWN),
    flow!("gateway.cron_fire:_delivery_adapters", |call| async {
        let run = Live::argument(call, "runner");
        let names = [
            "_primary_profile_name",
            "_profile_adapters",
            "_profile_bot_platforms",
        ];
        let [name, adapters, bots] =
            names.map(|name| made("builtins:getattr", &(&run, name, Value::Null)));
        let own = match run.child("adapters").await? {
            Some(own) if own.is_true().await? => Some(own),
            _ => None,
        };
        let find = run.other(&format!("{PROVIDERS}:profile_delivery_adapters"));
        let named = json!({
            "adapters": own,
            "default_profile": name,
            "profile_adapters": adapters,
            "profile_bot_platforms": bots,
        });
        find.make_named("", [Object::argument("profile")], named)
            .await
    })
    .keeps(OWN),
    flow!(
        "gateway.cron_fire:_admit",
        |call, params: Dictionary, received_at: Value| async {
            let run = Live::argument(call, "runner");
            let job = params.value("job_id");
            if run
                .other("gateway.run_sessions_only:runner_sessions_only")
                .says("", [&run])
                .await?
            {
                let id = shown(&job);
                tracing::info!("cron fire for {id} refused: this gateway serves sessions only");
                let error = Object::name("gateway.run_sessions_only:SESSIONS_ONLY_FIRE_ERROR");
                return Ok(answer(409, json!({"error": error, "job_id": job})));
            }
            let count = run.other(COUNTER).open("reserve", (), json!({})).await?;
            let fire = Fire {
                run: &run,
                handoff: count.object()?,
                job,
                received: received_at,
            };
            let result = fire.take(&params).await;
            count.leave(result).await
        }
    )
    .keeps(OWN),
    flow!(VERB, |call| async {
        let run = Live::argument(call, "runner");
        let known = ["runner", "loop", "admit"].map(|name| (name, Object::argument(name)));
        let known = json!(std::collections::BTreeMap::from(known));
        let handler = must(run.callback(HANDLER, known, &["params"]).await?)?;
        // The socket looks at the names of the arguments, and gives the request only to a function with this one.
        let kind = Object::name("inspect:Parameter.POSITIONAL_OR_KEYWORD");
        let argument = made("inspect:Parameter", &("params", kind));
        let shape = made("inspect:Signature", &[[argument]]);
        handler.set("__signature__", shape).await?;
        Ok(handler)
    })
    .keeps(OWN),
    flow!("gateway.cron_fire:cron_fire_verb", |call| async {
        verb(&Live::argument(call, "runner"), "gateway.cron_fire:_admit").await
    })
    .keeps(OWN),
    flow!("gateway.cron_fire:cron_run_now_verb", |call| async {
        verb(
            &Live::argument(call, "runner"),
            "gateway.cron_fire:_run_now",
        )
        .await
    })
    .keeps(OWN),
    inner!(HANDLER, |call| async {
        let (run, admit) = (
            Live::argument(call, "runner"),
            Live::argument(call, "admit"),
        );
        let received: Value = run.function("time:monotonic", ()).await?;
        let params: Dictionary = run.given("params").field("").await?;
        let home = params.value("home");
        let (is_served, profile) = served_profile(&run, &home).await?;
        if !is_served {
            let error = "profile not served by this gateway; retry";
            let body = json!({"error": error, "job_id": params.value("job_id")});
            return Ok(answer(503, body));
        }
        let [r#loop, params] = ["loop", "params"].map(Object::argument);
        let args = (&run, r#loop, params, &profile, received);
        if profile.is_none() {
            return admit.call("", args).await;
        }
        let scope = run.other("gateway.run:_profile_runtime_scope");
        let home = made("pathlib:Path", &[home]);
        scope.within("", [home], admit.call("", args)).await
    })
    .keeps(OWN),
    flow!(
        "gateway.cron_fire:_run_now",
        |call, params: Dictionary, received_at: Value| async {
            let run = Live::argument(call, "runner");
            let job = params.value("job_id");
            if !is_name(&job) {
                return Ok(answer(400, json!({"error": "missing job_id"})));
            }
            let is_forced = params.named("force") == Some(&Value::Bool(true));
            let count = run.other(COUNTER).open("reserve", (), json!({})).await?;
            let fire = Fire {
                run: &run,
                handoff: count.object()?,
                job,
                received: received_at,
            };
            let result = fire.take_by_hand(is_forced).await;
            count.leave(result).await
        }
    )
    .keeps(OWN),
];

/// The answer for the dashboard, which gives it to the caller without a change. `gateway.cron_fire:_answer` of Hermes.
fn answer(status: u16, body: impl Into<Value>) -> Value {
    json!({"status": status, "body": body.into()})
}

fn is_name(job: &Value) -> bool {
    job.as_str().is_some_and(|name| !name.is_empty())
}

/// The function that the control socket calls. It runs `admit` in the profile of the job.
async fn verb<'a>(run: &Live<'a>, admit: &str) -> Done<Option<Live<'a>>> {
    let args = (run, Object::argument("loop"), Object::name(admit));
    run.made_by(VERB, args).await
}

/// Whether this gateway serves the folder, and the name of its profile. The own profile has no name here.
async fn served_profile(run: &Live<'_>, home: &Value) -> Done<(bool, Option<Value>)> {
    if !is_true(home) {
        return Ok((true, None));
    }
    let path = made("pathlib:Path", &[home]);
    let key = |path: Value| made("hermes_constants:hermes_home_key", &[path]);
    let own = made("hermes_constants:get_routing_process_hermes_home", &NONE);
    if run
        .function("operator:eq", (key(path.clone()), key(own)))
        .await?
    {
        return Ok((true, None));
    }
    let name: Option<Value> = run.call("_served_profile_for_home", [path]).await?;
    Ok((name.is_some(), name))
}

/// One start of a job. The gateway counts it as work until its run ends, so it does not stop between the two.
struct Fire<'a, 'b> {
    run: &'b Live<'a>,
    handoff: Live<'a>,
    job: Value,
    received: Value,
}

impl<'a> Fire<'a, '_> {
    fn body(&self, key: &str, value: impl Into<Value>) -> Value {
        json!({key: value.into(), "job_id": self.job})
    }

    fn unreachable(&self) -> Value {
        answer(503, self.body("error", SERVICE_ERROR))
    }

    /// The part that starts the jobs, when the gateway is ready.
    async fn provider(&self) -> Done<Option<Live<'a>>> {
        let wait = "gateway.cron_fire:_wait_for_scheduler";
        self.run.made_by(wait, (self.run, &self.received)).await
    }

    async fn supports(&self, what: &str, provider: &Live<'_>) -> Done<bool> {
        let ask = self.run.other(&format!("{PROVIDERS}:{what}"));
        ask.says("", [provider]).await
    }

    /// A start from the service outside.
    async fn take(&self, params: &Dictionary) -> Done<Value> {
        let (run, id) = (self.run, shown(&self.job));
        let Some(provider) = self.provider().await? else {
            return Ok(self.unreachable());
        };
        let class = Object::name(&format!("{PROVIDERS}:InProcessCronScheduler"));
        if run
            .function("builtins:isinstance", (&provider, class))
            .await?
        {
            let name = shown(&provider.field("name").await?);
            tracing::info!(
                "cron fire for {id} answered gone: scheduler {name} takes no external fires"
            );
            return Ok(answer(200, self.body("status", "gone")));
        }
        let token = params.value("token");
        let claims = if is_name(&token) {
            // When the check fails, nobody may start the job.
            except(provider.make("verify_fire", [token]).await)?.unwrap_or_else(|error| {
                let error = error.text();
                tracing::error!("cron fire: verifier crashed; rejecting token: {error}");
                None
            })
        } else {
            None
        };
        if claims.is_none() {
            let name = shown(&provider.field("name").await?);
            tracing::warn!("cron fire: rejected invalid token (control socket, scheduler {name})");
            return Ok(answer(401, json!({"error": "invalid fire token"})));
        }
        if !is_name(&self.job) {
            return Ok(answer(400, json!({"error": "missing job_id"})));
        }
        let paused = run.other("agent.estop:check_paused");
        let log = Object::name("gateway.cron_fire:logger");
        if paused.says("", ("cron-webhook", log)).await? {
            return Ok(answer(503, self.body("error", "hermes is paused (ESTOP)")));
        }
        let accepted = answer(202, self.body("status", "accepted"));
        if !self
            .supports("provider_supports_split_fire", &provider)
            .await?
        {
            // An older provider does both steps in one, and the two steps would go around it.
            self.start(
                &provider,
                "fire_due",
                json!(self.job),
                Dictionary::default(),
            )
            .await?;
            return Ok(accepted);
        }
        let named = json!({"occurrence": params.value("fire_at")});
        let claim = run.other(&format!("{PROVIDERS}:provider_claim_fire_kwargs"));
        let claim = async {
            let named: Value = claim.call_named("", [&provider], named).await?;
            provider.make_named("claim_fire", [&self.job], named).await
        };
        match except(claim.await)? {
            Err(error) => {
                tracing::error!("cron fire admission failed for {id}: {}", error.text());
                Ok(answer(
                    503,
                    self.body("error", "cron fire admission failed"),
                ))
            }
            Ok(None) => Ok(answer(200, self.body("status", "duplicate"))),
            Ok(Some(job)) => {
                self.start(&provider, "fire_claimed", json!(job), Dictionary::default())
                    .await?;
                Ok(accepted)
            }
        }
    }

    /// A start by hand from the dashboard.
    async fn take_by_hand(&self, is_forced: bool) -> Done<Value> {
        let Some(provider) = self.provider().await? else {
            return Ok(self.unreachable());
        };
        if is_forced
            && !self
                .supports("provider_supports_force_fire", &provider)
                .await?
        {
            let [name] = attributes(&provider, ["name"]).await?;
            let name = if name.is_null() {
                "custom".into()
            } else {
                shown(&name)
            };
            let error = format!(
                "Cron provider '{name}' does not support atomic forced firing of paused jobs"
            );
            return Ok(answer(409, json!({"error": error})));
        }
        let mut claim = Dictionary::default();
        // A start by hand is not one of the planned times.
        let accepts = self
            .run
            .other(&format!("{PROVIDERS}:provider_fire_due_accepts"));
        if is_forced {
            claim.put("force", true);
        } else if accepts.says("", (&provider, "manual")).await? {
            claim.put("manual", true);
        }
        let taken = answer(202, self.body("claimed", true));
        if !self
            .supports("provider_supports_split_fire", &provider)
            .await?
        {
            self.start(&provider, "fire_due", json!(self.job), claim)
                .await?;
            return Ok(taken);
        }
        let job = provider
            .make_named("claim_fire", [&self.job], json!(claim))
            .await;
        match except(job)? {
            Err(error) => {
                let id = shown(&self.job);
                tracing::error!("cron run-now admission failed for {id}: {}", error.text());
                Ok(answer(503, self.body("error", "cron run admission failed")))
            }
            Ok(None) => Ok(answer(200, self.body("claimed", false))),
            Ok(Some(job)) => {
                self.start(&provider, "fire_claimed", json!(job), Dictionary::default())
                    .await?;
                Ok(taken)
            }
        }
    }

    /// Runs the job in its own thread. From here on the thread says when the work ends.
    async fn start(
        &self,
        provider: &Live<'_>,
        method: &str,
        job: Value,
        named: Dictionary,
    ) -> Done<()> {
        let mut named = named;
        let adapters = (self.run, Object::argument("profile"));
        named.put(
            "adapters",
            made("gateway.cron_fire:_delivery_adapters", &adapters),
        );
        named.put("loop", json!(Object::argument("loop")));
        let release = Object::name(&format!("{COUNTER}.release"));
        let work = made("builtins:getattr", &(provider, method));
        let args = (&self.job, release, work, job);
        let run = self.run.other(DETACHED);
        run.call_named::<()>("", args, json!(named)).await?;
        tell(&self.handoff, "__setitem__", ("detached", true)).await
    }
}
