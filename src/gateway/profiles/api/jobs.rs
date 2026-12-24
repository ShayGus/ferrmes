//! The timed jobs over HTTP: `/api/jobs`. The jobs themselves are still in the Python part of Hermes.

use serde_json::{Map, Value, json};

use crate::gateway::{
    profiles::http::{Halt, Made, Reply, ask, finish, is_a, or_python, tell, text_of},
    python::{is_true, repr, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, Truth, Tuple, members},
    },
};

const IS_THERE: &str = ":_CRON_AVAILABLE";
const PLACE: &str = ".request.match_info";
const QUERY: &str = ".request.query";
const LONGEST_NAME: &str = "_MAX_NAME_LENGTH";
const LONGEST_PROMPT: &str = "_MAX_PROMPT_LENGTH";
const SCAN: &str = ":_scan_cron_prompt";
const LIST: &str = ":_cron_list";
const CREATE: &str = ":_cron_create";
const REMOVE: &str = ":_cron_remove";
const TRIGGER: &str = ":_cron_trigger";
const UPDATE: &str = "gateway.platforms.api_server:_cron_update";
const HIS_LONGEST_NAME: &str = ".adapter._MAX_NAME_LENGTH";
const FIELDS: &str = ".adapter._UPDATE_ALLOWED_FIELDS";
const TELL_PROVIDER: &str = "gateway.platforms.api_server:_notify_cron_provider_jobs_changed";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._cron_request_guard",
        &[IS_THERE, PLACE],
        |call| Box::pin(async move { finish(guard(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._cron_error_response",
        &[],
        |call| {
            Box::pin(async move {
                let hide = "gateway.platforms.api_server:_redact_api_error_text";
                let error = Object::argument("exc");
                let text = ask::<Value>(&call, hide, json!([error])).await;
                finish(text.map(|text| Reply::error(500, text)).map_err(Halt::from))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._validate_cron_prompt",
        &[LONGEST_PROMPT, SCAN],
        |call| Box::pin(async move { finish(check_prompt(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._job_response",
        &[],
        |call| {
            Box::pin(async move {
                let answer = Object::name("gateway.platforms.api_server_cron_jobs:job_response");
                let args = json!([
                    Object::argument("self"),
                    Object::argument("fn"),
                    Object::argument("job_id")
                ]);
                let named = json!({
                    "notify": Object::argument("notify"),
                    "invalid_input": Object::argument("invalid_input"),
                });
                Some(Answer::result(
                    call.python::<Value>(&answer, "", args, named).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._job_lookup_or_mutate",
        &[],
        |call| {
            Box::pin(async move {
                let notify = call.get("notify")?;
                finish(work_on(&call, Object::argument("fn"), notify).await)
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_cron_jobs:job_response",
        &[],
        |call| Box::pin(async move { finish(change(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_cron_jobs:_invalid_update",
        &[HIS_LONGEST_NAME],
        |call| Box::pin(async move { finish(wrong_change(&call).await) }),
    ),
    // `gateway.platforms.api_server:APIServerAdapter._handle_update_job` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_cron_jobs:handle_update_job",
        &[FIELDS, UPDATE],
        |call| Box::pin(async move { finish(update(&call).await) }),
    ),
    // The provider of the timed jobs learns that a client changed them.
    Rule::flow(TELL_PROVIDER, &[], |call| {
        Box::pin(async move {
            let tell = "cron.scheduler:_notify_provider_jobs_changed";
            let done = ask::<Value>(&call, tell, json!([])).await;
            let done = done.map(|_| Value::Null);
            Some(match done {
                Err(error) if error.is_cancel() => Answer::raises(error),
                _ => Value::Null.into(),
            })
        })
    }),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_list_jobs",
        &[QUERY, LIST],
        |call| Box::pin(async move { finish(list(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_create_job",
        &[LONGEST_NAME, CREATE],
        |call| Box::pin(async move { finish(create(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_get_job",
        &[],
        |call| Box::pin(async move { finish(work_on(&call, function("_cron_get"), false).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_pause_job",
        &[],
        |call| Box::pin(async move { finish(work_on(&call, function("_cron_pause"), true).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_resume_job",
        &[],
        |call| {
            Box::pin(async move { finish(work_on(&call, function("_cron_resume"), true).await) })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_delete_job",
        &[REMOVE],
        |call| Box::pin(async move { finish(remove(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_run_job",
        &[TRIGGER],
        |call| Box::pin(async move { finish(run(&call).await) }),
    ),
];

fn function(name: &str) -> Object {
    Object::name(&format!("gateway.platforms.api_server:{name}"))
}

/// What each request about jobs passes: the key, the end of the gateway, and the id of the job.
async fn guard(call: &Call) -> Result<Value, Halt> {
    let pair = |id: Option<&str>, refusal: Value| {
        json!(Tuple {
            items: (id, refusal)
        })
    };
    let request = json!([Object::argument("request")]);
    let mut refusal: Value = tell(call, "self", "_check_auth", request.clone()).await?;
    if refusal.is_null() && or_python(call.get("check_draining"))? {
        refusal = tell(call, "self", "_draining_response", json!([])).await?;
    }
    if !refusal.is_null() {
        return Ok(pair(None, refusal));
    }
    let Truth(is_there) = or_python(call.need(IS_THERE))?;
    if !is_there {
        let refusal = Reply::error(501, "Cron module not available");
        return Ok(pair(None, json!(refusal.response())));
    }
    if !or_python(call.get("need_job_id"))? {
        return Ok(pair(None, Value::Null));
    }
    let place: Map<String, Value> = or_python(call.need(PLACE))?;
    let id = or_python(place.get("job_id").and_then(Value::as_str))?;
    let is_id = |digit: u8| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit);
    if id.len() == 12 && id.bytes().all(is_id) {
        return Ok(pair(Some(id), Value::Null));
    }
    let sender: String = tell(call, "self", "_request_audit_log_suffix", request).await?;
    let shown = repr(&id.into());
    tracing::warn!("Cron jobs API rejected invalid job_id {shown}: {sender}");
    let refusal = Reply::error(400, "Invalid job ID format");
    Ok(pair(Some(id), json!(refusal.response())))
}

/// Asks the guard for the id of the job, if the address has one. A refusal ends the request.
async fn admitted(call: &Call, adapter: &str, named: Value) -> Result<String, Halt> {
    let adapter = Object::argument(adapter);
    let request = json!([Object::argument("request")]);
    let Tuple {
        items: (id, refusal),
    } = call
        .python::<Tuple<(Option<String>, Value)>>(&adapter, "_cron_request_guard", request, named)
        .await?;
    if refusal.is_null() {
        Ok(id.unwrap_or_default())
    } else {
        Err(Halt::Done(Box::new(refusal.into())))
    }
}

/// The answer to an error that is no mistake of the client.
async fn failure(call: &Call, adapter: &str, error: HermesError) -> Halt {
    let answer = tell::<Value>(call, adapter, "_cron_error_response", json!([error])).await;
    Halt::Done(Box::new(Answer::result(answer)))
}

/// Refuses a prompt that is too long, or that tries to change the rules of the agent.
async fn check_prompt(call: &Call) -> Result<Value, Halt> {
    let prompt: String = or_python(call.get("prompt"))?;
    let longest: usize = or_python(call.need(LONGEST_PROMPT))?;
    if prompt.chars().count() > longest {
        let text = format!("Prompt must be ≤ {longest} characters");
        return Err(Reply::error(400, text).into());
    }
    let has_scan = call.need::<Value>(SCAN).is_some_and(|scan| !scan.is_null());
    if !prompt.is_empty() && has_scan {
        let problem: Value = call.function(SCAN, json!([prompt])).await?;
        if is_true(&problem) {
            return Err(Reply::error(400, problem).into());
        }
    }
    Ok(Value::Null)
}

/// Gives the id of the request to a function of the jobs.
async fn work_on(call: &Call, function: Object, notify: bool) -> Result<Value, Halt> {
    let id = admitted(call, "self", json!({"need_job_id": true})).await?;
    let own = Object::argument("self");
    let named = json!({"notify": notify});
    Ok(call
        .python(&own, "_job_response", json!([function, id]), named)
        .await?)
}

/// Runs a function for one job, and answers with the job.
async fn change(call: &Call) -> Result<Answer, Halt> {
    let id: String = or_python(call.get("job_id"))?;
    let notify: bool = or_python(call.get("notify"))?;
    let job = Live::argument(call, "fn");
    let job = job.make("", json!([id])).await;
    let wrong_input = Some(Object::argument("invalid_input"));
    answer(call, "adapter", &id, job, notify, wrong_input).await
}

/// The answer with the job that a function gave. `wrong_input` are the errors that are a mistake of the client.
async fn answer(
    call: &Call,
    adapter: &str,
    id: &str,
    job: Result<Option<Live<'_>>, HermesError>,
    notify: bool,
    wrong_input: Option<Object>,
) -> Result<Answer, Halt> {
    let work = async {
        let job = job?;
        let is_there = job.is_some() && ask(call, "builtins:bool", json!([job])).await?;
        if !is_there {
            return Ok(Reply::error(404, "Job not found").into());
        }
        if notify {
            ask::<Value>(call, TELL_PROVIDER, json!([])).await?;
        }
        Ok(with_body(&json!({"job": job})))
    };
    let error: HermesError = match work.await {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if let Some(wrong_input) = wrong_input
        && is_a(call, &error, wrong_input).await
    {
        return Err(Reply::error(400, text_of(call, &error).await).into());
    }
    let kind = error.class_name();
    tracing::warn!("Cron jobs API store call failed for job {id}: {kind}");
    Err(failure(call, adapter, error).await)
}

/// The answer with a body that can have objects of Python in it.
fn with_body(body: &Value) -> Answer {
    json!(Made::by("aiohttp.web:json_response", [body], json!({}))).into()
}

/// Refuses new values that are wrong before the jobs see them.
async fn wrong_change(call: &Call) -> Result<Value, Halt> {
    let Plain(Value::Object(change)) = or_python(call.get("sanitized"))? else {
        return Err(Halt::ForPython);
    };
    if change.is_empty() {
        return Err(Reply::error(400, "No valid fields to update").into());
    }
    for (name, shown) in [
        ("name", "Name"),
        ("prompt", "Prompt"),
        ("schedule", "Schedule"),
    ] {
        if change.get(name).is_some_and(|value| !value.is_string()) {
            return Err(Reply::error(400, format!("{shown} must be a string")).into());
        }
    }
    let longest: usize = or_python(call.need(HIS_LONGEST_NAME))?;
    let name = change.get("name").and_then(Value::as_str);
    if name.is_some_and(|name| name.chars().count() > longest) {
        let text = format!("Name must be ≤ {longest} characters");
        return Err(Reply::error(400, text).into());
    }
    match change.get("prompt") {
        Some(prompt) => Ok(tell(call, "adapter", "_validate_cron_prompt", json!([prompt])).await?),
        None => Ok(Value::Null),
    }
}

/// The body of the request. The error is a text that is no JSON.
async fn body(call: &Call) -> Result<Result<Value, HermesError>, Halt> {
    match tell(call, "request", "json", json!([])).await {
        Ok(Plain(body)) => Ok(Ok(body)),
        // Python can read a text that Rust cannot hold.
        Err(error) if error.is("builtins:RuntimeError") => Err(Halt::ForPython),
        Err(error) => Ok(Err(error)),
    }
}

/// Changes a job. Only the known fields of the body count.
async fn update(call: &Call) -> Result<Answer, Halt> {
    let id = admitted(call, "adapter", json!({"need_job_id": true})).await?;
    let body = match body(call).await? {
        Ok(Value::Object(body)) => body,
        Ok(_) => return Err(Reply::error(400, "Request body must be a JSON object").into()),
        Err(error) if is_a(call, &error, Object::name("builtins:ValueError")).await => {
            return Err(Reply::error(400, text_of(call, &error).await).into());
        }
        Err(error) => return Err(error.into()),
    };
    let known: Value = or_python(call.need(FIELDS))?;
    let known = or_python(members(&known))?;
    let body = body.into_iter();
    let change: Map<_, _> = body
        .filter(|(name, _)| known.iter().any(|known| *known == **name))
        .collect();
    let check = "gateway.platforms.api_server_cron_jobs:_invalid_update";
    let refusal = json!([Object::argument("adapter"), change]);
    let refusal: Value = ask(call, check, refusal).await?;
    if !refusal.is_null() {
        return Ok(refusal.into());
    }
    if call
        .need::<Value>(UPDATE)
        .is_none_or(|update| update.is_null())
    {
        return Err(Reply::error(501, "Cron module not available").into());
    }
    let job = Live::name(call, UPDATE);
    let job = job.make("", json!([id, change])).await;
    let wrong_input = Some(Object::name("builtins:ValueError"));
    answer(call, "adapter", &id, job, true, wrong_input).await
}

async fn list(call: &Call) -> Result<Answer, Halt> {
    admitted(call, "self", json!({})).await?;
    let query: Map<String, Value> = or_python(call.need(QUERY))?;
    let all = query.get("include_disabled").map_or_default(str_of);
    let all = ["true", "1"].contains(&all.to_lowercase().as_str());
    let mut jobs = json!([]);
    if call.need::<Value>(LIST).is_some_and(|list| !list.is_null()) {
        let list = Live::name(call, "gateway.platforms.api_server:_cron_list");
        let list = list.make_named("", json!([]), json!({"include_disabled": all}));
        jobs = match list.await {
            Ok(list) => json!(list),
            Err(error) => return Err(failure(call, "self", error).await),
        };
    }
    Ok(with_body(&json!({"jobs": jobs})))
}

/// Makes a new job from the body of the request.
async fn create(call: &Call) -> Result<Answer, Halt> {
    admitted(call, "self", json!({})).await?;
    let body = match body(call).await? {
        Ok(Value::Object(body)) => body,
        Ok(_) => return Err(Halt::ForPython),
        Err(error) => return Err(not_made(call, error).await),
    };
    let get = |name| body.get(name).filter(|value| is_true(value));
    let text = |name| match get(name) {
        None => Ok(""),
        Some(Value::String(text)) => Ok(strip(text)),
        Some(_) => Err(Halt::ForPython),
    };
    let wrong = |text: &str| Halt::from(Reply::error(400, text));
    let (name, schedule) = (text("name")?, text("schedule")?);
    let longest: usize = or_python(call.need(LONGEST_NAME))?;
    if name.is_empty() {
        return Err(wrong("Name is required"));
    }
    if name.chars().count() > longest {
        return Err(wrong(&format!("Name must be ≤ {longest} characters")));
    }
    if schedule.is_empty() {
        return Err(wrong("Schedule is required"));
    }
    let prompt = body.get("prompt").cloned().unwrap_or_else(|| "".into());
    let refusal: Result<Value, _> =
        tell(call, "self", "_validate_cron_prompt", json!([prompt])).await;
    match refusal {
        Ok(Value::Null) => {}
        Ok(refusal) => return Ok(refusal.into()),
        Err(error) => return Err(not_made(call, error).await),
    }
    let repeat = body.get("repeat").filter(|repeat| !repeat.is_null());
    let is_count = |repeat: &Value| {
        repeat.as_i64().is_some_and(|count| count >= 1) || *repeat == Value::Bool(true)
    };
    if repeat.is_some_and(|repeat| !is_count(repeat)) {
        return Err(wrong("Repeat must be a positive integer"));
    }
    if call
        .need::<Value>(CREATE)
        .is_none_or(|create| create.is_null())
    {
        let error = HermesError::new("builtins:RuntimeError", "Cron module not available");
        return Err(failure(call, "self", error).await);
    }
    let request = json!([Object::argument("request")]);
    let origin: Value = tell(call, "self", "_cron_origin_from_request", request).await?;
    let mut job = Map::new();
    let mut add = |name: &str, value: Value| job.insert(name.to_owned(), value);
    add("prompt", prompt);
    add("schedule", schedule.into());
    add("name", name.into());
    let target = body.get("deliver").cloned();
    add("deliver", target.unwrap_or_else(|| "local".into()));
    add("origin", origin);
    for name in ["paused", "paused_reason", "timezone"] {
        if let Some(value) = body.get(name) {
            add(name, value.clone());
        }
    }
    if let Some(skills) = get("skills") {
        add("skills", skills.clone());
    }
    if let Some(repeat) = repeat {
        add("repeat", repeat.clone());
    }
    let create = Live::name(call, "gateway.platforms.api_server:_cron_create");
    match create.make_named("", json!([]), job.into()).await {
        Ok(job) => Ok(with_body(&json!({"job": job}))),
        Err(error) => Err(not_made(call, error).await),
    }
}

/// The answer when there is no new job.
async fn not_made(call: &Call, error: HermesError) -> Halt {
    let not_registered =
        Object::name("gateway.platforms.api_server:_CronSchedulerRegistrationError");
    if is_a(call, &error, not_registered).await {
        // The error knows what the client must hear.
        let read = Made::by("operator:methodcaller", ["to_dict"], json!({}));
        let body = Made::by("operator:call", json!([read, error]), json!({}));
        let answer = Made::by("aiohttp.web:json_response", [body], json!({"status": 424}));
        return Halt::Done(Box::new(json!(answer).into()));
    }
    if is_a(call, &error, Object::name("builtins:ValueError")).await {
        return Reply::error(400, text_of(call, &error).await).into();
    }
    failure(call, "self", error).await
}

async fn remove(call: &Call) -> Result<Reply, Halt> {
    let id = admitted(call, "self", json!({"need_job_id": true})).await?;
    let has_remove = call
        .need::<Value>(REMOVE)
        .is_some_and(|remove| !remove.is_null());
    let work = async {
        if !has_remove || !call.function::<Truth>(REMOVE, json!([id])).await?.0 {
            return Ok(Reply::error(404, "Job not found"));
        }
        ask::<Value>(call, TELL_PROVIDER, json!([])).await?;
        Ok(Reply::new(200, json!({"ok": true})))
    };
    match work.await {
        Ok(reply) => Ok(reply),
        Err(error) => Err(failure(call, "self", error).await),
    }
}

/// Runs a job now. The body can have a text for this one run.
async fn run(call: &Call) -> Result<Answer, Halt> {
    let named = json!({"need_job_id": true, "check_draining": true});
    let id = admitted(call, "self", named).await?;
    let body = body(call).await?.unwrap_or_default();
    let prompt = body.get("prompt").filter(|prompt| !prompt.is_null());
    let prompt = prompt.map(str_of);
    if let Some(prompt) = &prompt {
        let refusal: Value = tell(call, "self", "_validate_cron_prompt", json!([prompt])).await?;
        if !refusal.is_null() {
            return Ok(refusal.into());
        }
    }
    let prompt = prompt.filter(|prompt| !prompt.is_empty());
    let job = if call
        .need::<Value>(TRIGGER)
        .is_some_and(|run| !run.is_null())
    {
        let run = Live::name(call, "gateway.platforms.api_server:_cron_trigger");
        run.make_named("", json!([id]), json!({"extra_prompt": prompt}))
            .await
    } else {
        Ok(None)
    };
    answer(call, "self", &id, job, false, None).await
}
