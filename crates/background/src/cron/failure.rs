//! What a person reads when a timed job fails: `cron/scheduler_failure_copy.py` and its callers in `cron.scheduler`.

use std::sync::LazyLock;

use ferrmes_access::access::ask::{Done, ask, except, make, must};
use ferrmes_base::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Plain, Truth, Tuple},
    },
    time::Moment,
};
use ferrmes_delivery::delivery::python_text;
use regex::Regex;
use serde_json::{Value, json};

use super::{Job, clock, errors, get, log_to, output::setting, record};

const LOG: &str = "cron.scheduler";
const MARKER: &str = "[CRON_FAILURE]";

/// The most hours between two alerts for the same trouble.
const REPEAT_HOURS: f64 = 6.0;

/// Troubles that go away without a person.
const PASSING: &[&str] = &[
    "timeout",
    "rate_limit",
    "upstream_rate_limit",
    "overloaded",
    "server_error",
];

static STATUS: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(r"(?i)(?:\bHTTP\b|\bError code\b|\bstatus(?: code)?\b)\W{0,3}(\b[45]\d\d\b)")
});
static CLASS: LazyLock<Regex> =
    LazyLock::new(|| python::pattern(r"^(?:[\w.]+\.)?([A-Z]\w*(?:Error|Timeout|Exception))\s*:"));
static IDLE: LazyLock<Regex> = LazyLock::new(|| python::pattern(r"idle for \d+s\s*\(limit \d+s\)"));
static COMMON_CLASS: LazyLock<Regex> =
    LazyLock::new(|| python::pattern(r"^(RuntimeError|Exception|ValueError|HTTPStatusError):\s*"));
static OLD_CODE: LazyLock<Regex> =
    LazyLock::new(|| python::pattern(r"cannot import name|modulenotfounderror|importerror"));
static YIELD: LazyLock<Regex> =
    LazyLock::new(|| python::pattern(r"stale code: booted on (\S+), disk is at (\S+)\)"));

/// What the script of a job can say when it does not run.
const SOURCE: &[&str] = &[
    "script exited with code",
    "script execution failed",
    "script not found",
    "script path is not a file",
    "script cancelled",
    "blocked: script path",
    "interpreter must be ",
    "interpreter not found:",
    "interpreter path is not a file:",
    "interpreter is not executable:",
    "unable to resolve interpreter path",
    "cannot run .sh/.bash script",
    "monitor_url fetch failed",
    "monitor_url must be http(s):",
    "monitor_url blocked:",
    "monitor_url redirect without a location header",
    "monitor_url exceeded ",
    "monitor job has neither",
];
static PATH_TROUBLE: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(
        r"(?s)^(Script not found|Script path is not a file|Interpreter not found|Interpreter path is not a file|Interpreter is not executable): (.*?)(?:\. Cron scripts .*)?$",
    )
});
static PLAIN_PATH: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(
        r"^(?:(?:(?:[A-Za-z]:)?[\w.~+\\/-]*[\\/])?(?:[\w.+-]+\.(?:py|sh|bash)|pythonw?(?:\d+(?:\.\d+)*)?(?:\.exe)?))$",
    )
});
static FIXED: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(
        r"^(?:monitor_url exceeded \d+ redirects|monitor_url redirect without a Location header|monitor_url blocked: private/internal or unsafe destination \(intranet monitors need security\.allow_private_urls: true\))$",
    )
});
static RUNNER: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(
        r"^(Script exited with code -?\d+|Script timed out after \d+s|Script cancelled)",
    )
});

/// The job in a message: its name and its id.
struct Named {
    name: String,
    id: String,
    folder: String,
}

impl Named {
    async fn new(near: &Live<'_>, name: String, id: String) -> Done<Self> {
        let home = "cron.scheduler_failure_copy:display_hermes_home";
        let home: String = ask(near, home, json!([])).await?;
        let folder = format!("{home}/cron/output/{id}/");
        Ok(Self { name, id, folder })
    }

    async fn of(near: &Live<'_>, job: &Job) -> Done<Self> {
        let known = |name: &str| Some(get(job, name)).filter(|value| python::is_true(value));
        let name = known("name").or_else(|| known("id"));
        let name = name.map_or_else(|| "cron job".to_owned(), python::str_of);
        let id = known("id").map_or_else(|| name.clone(), python::str_of);
        Self::new(near, name, id).await
    }

    fn failed(&self, error: &str) -> String {
        let Self { name, id, folder } = self;
        format!(
            "⚠️ Cron '{name}' failed: {error}. See the full run with `hermes cron runs {id}` (output saved under \
             {folder}); run it again with `hermes cron run {id}`, edit it with `hermes cron edit {id}`, or pause it with \
             `hermes cron pause {id}`."
        )
    }

    fn not_delivered(&self, reason: &str, is_uncertain: bool) -> String {
        let Self { name, id, folder } = self;
        let outcome = if is_uncertain {
            "its result may not have been delivered"
        } else {
            "delivering its result failed"
        };
        format!(
            "⚠️ Cron '{name}' ran, but {outcome}: {reason}. The output is saved under {folder}; see `hermes cron runs \
             {id}`, or change where it goes with `hermes cron edit {id} --deliver <target>`."
        )
    }

    fn script_too_slow(&self) -> String {
        let Self { name, id, folder } = self;
        format!(
            "⚠️ Cron '{name}' failed: its script timed out. No model was invoked. Check the script's output under \
             {folder} or `hermes cron runs {id}`, then run it again with `hermes cron run {id}`."
        )
    }

    fn stalled(&self) -> String {
        let Self { name, id, folder } = self;
        format!(
            "⚠️ Cron '{name}' failed: the job stalled — it stopped doing anything for too long and was cut off. Check \
             what it was doing in the saved output under {folder} (`hermes cron runs {id}`), then run it again with \
             `hermes cron run {id}`."
        )
    }

    fn script_failed(&self, detail: &str) -> String {
        let Self { name, id, folder } = self;
        let detail = with_stop(python::strip(detail));
        let detail = if detail.is_empty() {
            "its script or monitor source did not finish successfully."
        } else {
            &detail
        };
        format!(
            "⚠️ Cron '{name}' failed: {detail} No model was invoked. The captured output is in {folder} (`hermes cron \
             runs {id}`) and may contain credentials the script printed — read it there, then fix the script or source \
             and retry with `hermes cron run {id}` (or pause it: `hermes cron pause {id}`)."
        )
    }

    /// `source_failure_notice(…)`: the message when the script failed, and not the agent.
    fn source_failed(&self, text: &str) -> Option<String> {
        let lower = text.to_lowercase();
        if lower.starts_with("script timed out") {
            return Some(self.script_too_slow());
        }
        let is_source = SOURCE.iter().any(|start| lower.starts_with(start));
        is_source.then(|| self.script_failed(&detail(text)))
    }
}

/// A sentence with an end.
fn with_stop(text: &str) -> String {
    let is_open = text
        .chars()
        .next_back()
        .is_some_and(|last| !".!?".contains(last));
    if is_open {
        format!("{text}.")
    } else {
        text.to_owned()
    }
}

/// `_vetted_detail(text)`: the part of an error of a script that has no output of the script.
fn detail(text: &str) -> String {
    // `$` of the pattern is the end, and it must not be before a last line break.
    if let Some(found) = PATH_TROUBLE.captures(text) {
        let (kind, path) = (&found[1], &found[2]);
        return if path.chars().count() <= 200 && PLAIN_PATH.is_match(path) {
            format!("{kind}: {path}")
        } else {
            kind.to_owned()
        };
    }
    if FIXED.is_match(text) {
        text.to_owned()
    } else {
        String::new()
    }
}

/// `script_failure_summary(text)`.
fn script_summary(text: &str) -> String {
    let detail = detail(text);
    if !detail.is_empty() {
        return detail;
    }
    RUNNER.captures(python::strip(text)).map_or_else(
        || "The script did not finish successfully.".to_owned(),
        |found| found[1].to_owned(),
    )
}

/// The reason of a wrong setting without its marker, such as `[blocked_config:silent]`.
pub fn without_marker(error: &str) -> String {
    static MARKED: LazyLock<Regex> =
        LazyLock::new(|| python::pattern(r"\[blocked_config[^\]]*\]\s*"));
    python::strip(&MARKED.replace_all(error, "")).to_owned()
}

/// `blocked_config_notice(job_name, reason)`.
pub fn blocked(name: &str, reason: &str) -> String {
    let reason = with_stop(reason.trim_end_matches(python::is_space));
    format!(
        "⛔ Cron '{name}' did not run: {reason} Nothing was charged. Hermes will try again at the next scheduled time and \
         will not repeat this alert; check with `hermes cron doctor`."
    )
}

/// `classify_cron_failure_reason(text)`: the kind of trouble that a provider had.
async fn reason(near: &Live<'_>, text: &str) -> Done<String> {
    let error = near.other("builtins:Exception");
    let class = match CLASS.captures(text) {
        Some(found) => {
            let bases = Tuple {
                items: vec![&error],
            };
            let args = (&found[1], bases, json!({}));
            near.other("builtins:type").part_of("", args).await?
        }
        None => error,
    };
    let error = class.part_of("", [text]).await?;
    if let Some(status) = STATUS.captures(text) {
        error
            .set("status_code", status[1].parse::<u16>().ok())
            .await?;
    }
    let found = make(
        near,
        "agent.error_classifier:classify_api_error",
        json!([error]),
    )
    .await?;
    must(found)?.field("reason.value").await
}

/// What a person can do about the trouble of a provider.
fn action(reason: &str) -> &'static str {
    match reason {
        "billing" | "billing_unverified" => {
            "Top up or wait for the limit to reset, or pin another provider with `hermes cron edit {job_id} --provider \
             <name>`."
        }
        "auth" | "auth_permanent" => {
            "Sign in again with /login (or `{relogin}` in a terminal), or pin a working provider with `hermes cron edit \
             {job_id} --provider <name>`, then `hermes cron run {job_id}` to retry."
        }
        "model_not_found" => "Pick another model with `hermes cron edit {job_id} --model <name>`.",
        "upstream_blocked" => {
            "A firewall in front of the provider blocked the request (not your key): set a User-Agent via \
             `extra_headers` on the provider's custom_providers entry, or pin another provider with `hermes cron edit \
             {job_id} --provider <name>`."
        }
        "context_overflow" | "payload_too_large" => {
            "Shorten the job's prompt with `hermes cron edit {job_id} --prompt <text>`."
        }
        "content_policy_blocked" => {
            "Reword the job's prompt with `hermes cron edit {job_id} --prompt <text>`, or pick another model with \
             `hermes cron edit {job_id} --model <name>`."
        }
        "provider_policy_blocked" => {
            "Retrying won't help: check the account's status and data/privacy settings with the provider, or pin another \
             model with `hermes cron edit {job_id} --model <name>`."
        }
        "region_blocked" => {
            "Retrying won't help from here: pin a provider or model that serves this region with `hermes cron edit \
             {job_id} --provider <name>` and `--model <name>`."
        }
        "reasoning_configuration" => {
            "Retrying won't help: set a reasoning effort this model allows (the `reasoning_effort` setting), or pin \
             another model with `hermes cron edit {job_id} --model <name>`."
        }
        "guardrail_blocked" => {
            "The provider's prompt-injection guardrail blocked the request (not your key; tool output is scanned too): \
             set it to Redact or Flag in the provider's settings (OpenRouter: Workspaces → Guardrails), or pin another \
             provider with `hermes cron edit {job_id} --provider <name>`."
        }
        _ => {
            "Run it again with `hermes cron run {job_id}`, or edit it with `hermes cron edit {job_id}`."
        }
    }
}

/// `_inherited_discontinued_login()`: a login that no longer exists, from the settings and not from the job.
async fn old_login(near: &Live<'_>) -> Done<(String, String)> {
    let load = "hermes_cli.config:load_config_readonly";
    let Plain(settings) = ask(near, load, json!([])).await?;
    let default = "cron.scheduler_preflight:cron_default_provider";
    let of_jobs: String = ask(near, default, json!([Plain(settings.clone())])).await?;
    let provider = if of_jobs.is_empty() {
        match &settings["model"]["provider"] {
            provider if python::is_true(provider) => {
                python::strip(&python::str_of(provider)).to_owned()
            }
            _ => String::new(),
        }
    } else {
        of_jobs.clone()
    };
    if remedy(near, &json!(provider), "").await?.is_empty() {
        return Ok(Default::default());
    }
    let selector: String = ask(near, "hermes_constants:profile_cli_selector", json!([])).await?;
    let command = if of_jobs.is_empty() {
        String::new()
    } else {
        format!(
            "hermes {selector}config set cron.model_provider <provider>` and its model with `hermes {selector}config set \
             cron.model <model>"
        )
    };
    Ok((provider, command))
}

/// What to do when the login of a provider does not exist any more.
async fn remedy(near: &Live<'_>, provider: &Value, command: &str) -> Done<String> {
    let find = near.other("agent.turn_failure_copy:discontinued_login_remedy");
    let named = if command.is_empty() {
        json!({})
    } else {
        json!({"command": command})
    };
    let remedy: Option<String> = find.call_named("", [provider], named).await?;
    Ok(remedy.unwrap_or_default())
}

/// `provider_failure_notice(…)`. `None`: it is no trouble of a provider.
async fn provider_failed(
    near: &Live<'_>,
    (name, id): (&str, &str),
    reason: &str,
    backup: &str,
    provider: &Value,
) -> Done<Option<String>> {
    let named = json!({"subject": "this job", "possessive": "the job's"});
    let cause: Option<String> = near
        .other("agent.turn_failure_copy:failure_cause_gloss")
        .call_named("", [reason], named)
        .await?;
    let Some(cause) = cause else {
        return Ok(None);
    };
    let action = if PASSING.contains(&reason) {
        format!(
            "{backup} It will run again at its next scheduled time; `hermes cron run {{job_id}}` tries now."
        )
    } else {
        let mut text = action(reason).to_owned();
        if text.contains("{relogin}") {
            let hint = "agent.turn_failure_copy:relogin_command_hint";
            let command: String = ask(near, hint, json!([provider])).await?;
            text = text.replace("{relogin}", &command);
            let remedy = if python::is_true(provider) {
                remedy(near, provider, "").await?
            } else {
                let (provider, command) = old_login(near).await?;
                remedy(near, &json!(provider), &command).await?
            };
            if !remedy.is_empty() {
                text = format!(
                    "{remedy} If this job pins its provider, change it with `hermes cron edit {{job_id}} --provider \
                     <name>`, then `hermes cron run {{job_id}}` to retry."
                );
            }
        }
        text
    };
    let action = action.replace("{job_id}", id);
    Ok(Some(format!(
        "⚠️ Cron '{name}' failed: {cause}. {action} Run log: `hermes cron runs {id}`."
    )))
}

/// `_job_route_pinned(job)`: the job names its own model or provider.
fn is_pinned(job: &Job) -> bool {
    ["provider", "model", "base_url"].iter().any(|name| {
        get(job, name)
            .as_str()
            .is_some_and(|value| !python::strip(value).is_empty())
    })
}

/// `_fallback_chain_phrase(job)`: why no other provider took the work.
async fn backup(near: &Live<'_>, job: Option<&Job>) -> Done<String> {
    if let Some(job) = job.filter(|job| is_pinned(job)) {
        let id = python::str_of(get(job, "id"));
        return Ok(format!(
            "This job is pinned to its own provider/model, so it does not fall back to `fallback_providers`; `hermes cron \
             edit {id} --unpin` lets it follow the main model and its fallback chain."
        ));
    }
    let chain = async {
        let Plain(settings) = ask(near, "cron.scheduler:load_config", json!([])).await?;
        let settings = if python::is_true(&settings) {
            settings
        } else {
            json!({})
        };
        let chain = json!([Plain(settings)]);
        ask::<Vec<Value>>(near, "cron.scheduler:get_fallback_chain", chain).await
    };
    let has_none = except(chain.await)?.is_ok_and(|chain| chain.is_empty());
    Ok(if has_none {
        "No backup provider is configured — add one with `hermes fallback add`, or set a cron-wide default via \
         `cron.model` + `cron.model_provider` in config.yaml."
    } else {
        "No backup provider succeeded either."
    }
    .to_owned())
}

/// `_failure_streak_nudge(job)`: a line more after some failures one after the other.
async fn nudge(near: &Live<'_>, job: &Job) -> Done<String> {
    if !record::is_recurring(job) {
        return Ok(String::new());
    }
    let settings = ask::<Plain>(near, "cron.scheduler:load_config", json!([])).await;
    let most = match except(settings)? {
        Ok(Plain(settings)) => match &settings["cron"]["failure_nudge_threshold"] {
            Value::Null if settings["cron"].get("failure_nudge_threshold").is_none() => 3,
            most => python::whole_number(most).unwrap_or(3),
        },
        Err(_) => 3,
    };
    let streak = match get(job, "failure_streak") {
        streak if python::is_true(streak) => python::whole_number(streak).unwrap_or(0),
        _ => 0,
    } + 1;
    if most <= 0 || streak < most {
        return Ok(String::new());
    }
    let name = ["name", "id"]
        .map(|name| get(job, name))
        .into_iter()
        .find(|name| python::is_true(name))
        .map_or_else(|| "this job".to_owned(), python::str_of);
    Ok(format!(
        "\nThis job has failed {streak} runs in a row — worth a review. Fix its prompt/config, or pause it with `hermes \
         cron pause {name}` (resume/remove also available) to stop the noise."
    ))
}

/// `_summarize_cron_failure_for_delivery(job, error)`.
async fn summary(near: &Live<'_>, job: &Job, error: Option<&str>) -> Done<String> {
    let named = Named::of(near, job).await?;
    let error = error
        .filter(|error| !error.is_empty())
        .unwrap_or("unknown error");
    let text = python::strip(error);
    let lower = text.to_lowercase();
    if let Some(notice) = named.source_failed(text) {
        return Ok(notice);
    }
    if IDLE.is_match(&lower) {
        return Ok(named.stalled());
    }
    let has_agent = !python::is_true(get(job, "no_agent"));
    if has_agent {
        let reason = reason(near, text).await?;
        let backup: String = ask(
            near,
            "cron.scheduler:_fallback_chain_phrase",
            json!([Plain(Value::Object(job.clone()))]),
        )
        .await?;
        let who = (named.name.as_str(), named.id.as_str());
        let notice = provider_failed(near, who, &reason, &backup, get(job, "provider"));
        if let Some(notice) = notice.await? {
            return Ok(notice);
        }
    }
    let mut message = named.failed(&cleaned(text));
    if has_agent && OLD_CODE.is_match(&lower) {
        let skew = "cron.scheduler:_detect_gateway_code_skew";
        let skew = ask::<Option<Tuple<(String, String)>>>(near, skew, json!([])).await;
        if let Ok(Some(Tuple {
            items: (boot, disk),
        })) = except(skew)?
        {
            message += &format!(
                " Likely cause: the gateway is running stale code (booted on {boot}, disk is at {disk}) — run `hermes \
                 gateway restart` to fix it."
            );
        }
    }
    Ok(message)
}

/// An error as a part of a sentence.
fn cleaned(text: &str) -> String {
    let text = COMMON_CLASS.replace(python::first_letters(text, 2000), "");
    let text = python::words(&text).collect::<Vec<_>>().join(" ");
    let text = text.trim_end_matches('.');
    if text.chars().count() > 180 {
        let start = python::first_letters(text, 177);
        format!("{}...", start.trim_end_matches(python::is_space))
    } else {
        text.to_owned()
    }
}

/// `_repeat_alert_withheld(incident)`: a person heard of this trouble not long ago.
async fn is_told(near: &Live<'_>, incident: &Value) -> Done<bool> {
    let hours = setting(near, "failure_repeat_alert_hours").await?;
    let hours = hours
        .as_ref()
        .and_then(python::number)
        .unwrap_or(REPEAT_HOURS);
    let told = &incident["alerted_at"];
    if hours <= 0.0 || !python::is_true(told) {
        return Ok(false);
    }
    let Some(told) = Moment::from_iso(&python::str_of(told)) else {
        return Ok(false);
    };
    let now = clock::now_of(near, "cron.scheduler:_hermes_now").await?;
    let told = clock::aware(near, told, now.zone()).await?;
    Ok(now.since(&told) < hours * 3600.0)
}

async fn no_store(near: &Live<'_>, id: &Value, error: &HermesError) -> Done<()> {
    let id = python::str_of(id);
    let text = format!("Incident store unavailable for job {id} (delivery unaffected): {error}");
    log_to(near, LOG, "debug", &text).await
}

/// `_upsert_incident_for_failure(job, error, …)`: whether the person must not hear of it again, and the id of the
/// trouble.
async fn note(
    near: &Live<'_>,
    job: &Job,
    error: &Value,
    output: Option<Live<'_>>,
    kind: Option<String>,
) -> Done<(bool, Option<String>)> {
    let id = get(job, "id");
    let work = async {
        let error = if python::is_true(error) {
            python::str_of(error)
        } else {
            String::new()
        };
        let named =
            json!({"job_name": get(job, "name"), "output_file": output, "failure_type": kind});
        let Tuple {
            items: (trouble, _),
        } = near
            .other("cron.incidents:upsert_incident")
            .call_named::<Tuple<(String, bool)>>("", json!([id, error]), named)
            .await?;
        let incident: Option<Plain> =
            ask(near, "cron.incidents:get_incident", json!([trouble])).await?;
        let is_quiet = match incident {
            Some(Plain(incident)) if incident["state"] == "closed" => true,
            Some(Plain(incident)) if incident["state"] == "alerted" => {
                let told = "cron.scheduler:_repeat_alert_withheld";
                ask(near, told, json!([Plain(incident)])).await?
            }
            _ => false,
        };
        Ok((is_quiet, Some(trouble)))
    };
    match except(work.await)? {
        Ok(found) => Ok(found),
        Err(error) => {
            no_store(near, id, &error).await?;
            Ok((false, None))
        }
    }
}

/// `_mark_incident_alerted(incident_id)`.
async fn mark_told(near: &Live<'_>, id: Option<String>) -> Done<()> {
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let set = "cron.incidents:set_incident_state";
    let done = ask::<Value>(near, set, json!([id, "alerted"])).await;
    if let Err(error) = except(done)? {
        let text = format!("Failed marking incident {id} alerted: {error}");
        log_to(near, LOG, "debug", &text).await?;
    }
    Ok(())
}

/// `_cron_failure_marker_error(text)`: the agent says in its first line that the job failed.
pub fn marked(text: &str) -> Option<String> {
    let mut lines = python_text::lines(text).into_iter();
    let first = lines.next()?;
    if first.trim_end_matches(python::is_space) != MARKER {
        return None;
    }
    let evidence = lines.collect::<Vec<_>>().join("\n");
    let evidence = python::strip(&evidence);
    Some(if evidence.is_empty() {
        "Cron agent reported failure.".to_owned()
    } else {
        evidence.to_owned()
    })
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

macro_rules! copy {
    ($name:literal) => {
        concat!("cron.scheduler_failure_copy:", $name)
    };
}

pub static RULES: &[Rule] = &[
    flow!(
        copy!("cron_output_dir_display"),
        |call, job_id: String| async {
            Named::new(&near!(call), String::new(), job_id)
                .await
                .map(|job| job.folder)
        }
    ),
    flow!(
        copy!("classify_cron_failure_reason"),
        |call, text: String| async { reason(&near!(call), &text).await }
    ),
    flow!(
        copy!("provider_failure_notice"),
        |call,
         job_name: String,
         job_id: String,
         reason: String,
         backup_provider_phrase: String,
         provider: Value| async {
            let near = near!(call);
            let who = (job_name.as_str(), job_id.as_str());
            provider_failed(&near, who, &reason, &backup_provider_phrase, &provider).await
        }
    ),
    flow!(
        copy!("generic_failure_notice"),
        |call, job_name: String, job_id: String, cleaned_error: String| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.failed(&cleaned_error))
        }
    ),
    flow!(
        copy!("delivery_failed_notice"),
        |call, job_name: String, job_id: String, reason: String, uncertain: Truth| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.not_delivered(&reason, uncertain.0))
        }
    ),
    flow!(
        copy!("script_timeout_notice"),
        |call, job_name: String, job_id: String| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.script_too_slow())
        }
    ),
    flow!(
        copy!("inactivity_notice"),
        |call, job_name: String, job_id: String| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.stalled())
        }
    ),
    flow!(
        copy!("script_failed_notice"),
        |call, job_name: String, job_id: String, detail: String| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.script_failed(&detail))
        }
    ),
    plain!(
        copy!("script_failure_summary"),
        &[],
        |call, text: String| { script_summary(&text) }
    ),
    flow!(
        copy!("source_failure_notice"),
        |call, job_name: String, job_id: String, text: String| async {
            let job = Named::new(&near!(call), job_name, job_id).await?;
            Ok(job.source_failed(&text))
        }
    ),
    plain!(
        copy!("blocked_config_notice"),
        &[],
        |call, job_name: String, reason: String| blocked(&job_name, &reason)
    ),
    plain!(
        "cron.scheduler:_job_route_pinned",
        &[],
        |call, job: Plain| { is_pinned(job.0.as_object()?) }
    ),
    flow!("cron.scheduler:_fallback_chain_phrase", |call,
                                                    job: Option<
        Plain,
    >| async {
        let job = job.map(|Plain(job)| job);
        backup(&near!(call), job.as_ref().and_then(Value::as_object)).await
    }),
    flow!(
        "cron.scheduler:_failure_streak_nudge",
        |call, job: Plain| async {
            let near = near!(call);
            match job.0.as_object() {
                Some(job) => nudge(&near, job).await,
                None => Ok(String::new()),
            }
        }
    ),
    flow!(
        "cron.scheduler:_summarize_cron_failure_for_delivery",
        |call, job: Plain, error: Option<String>| async {
            let near = near!(call);
            let job = job.0.as_object().cloned().unwrap_or_default();
            summary(&near, &job, error.as_deref()).await
        }
    ),
    flow!(
        "cron.scheduler:_repeat_alert_withheld",
        |call, incident: Plain| async { is_told(&near!(call), &incident.0).await }
    ),
    flow!(
        "cron.scheduler:_upsert_incident_for_failure",
        |call, job: Plain, error: Value, failure_type: Option<String>| async {
            let near = near!(call);
            let job = job.0.as_object().cloned().unwrap_or_default();
            let output = Live::optional(call, "output_file");
            let items = note(&near, &job, &error, output, failure_type).await?;
            Done::Ok(Tuple { items })
        }
    ),
    flow!(
        "cron.scheduler:_resolve_incidents_for_recovered_job",
        |call, job: Plain| async {
            let near = near!(call);
            let id = &job.0["id"];
            let close = "cron.incidents:close_incidents_for_recovered_job";
            let done = ask::<Value>(&near, close, json!([id])).await;
            match except(done)? {
                Ok(_) => Ok(()),
                Err(error) => no_store(&near, id, &error).await,
            }
        }
    ),
    flow!(
        "cron.scheduler:_mark_incident_alerted",
        |call, incident_id: Option<String>| async { mark_told(&near!(call), incident_id).await }
    ),
    plain!(
        "cron.scheduler:stale_code_yield_labels",
        &[],
        |call, recorded_error: Option<String>| {
            recorded_error
                .filter(|error| error.starts_with("CronTickYielded"))
                .and_then(|error| {
                    let found = YIELD.captures(&error)?;
                    Some(Tuple {
                        items: (found[1].to_owned(), found[2].to_owned()),
                    })
                })
        }
    ),
    plain!(
        "cron.scheduler_turn_verdict:_cron_failure_marker_error",
        &[],
        |call, text: Option<String>| marked(&text.unwrap_or_default())
    ),
    flow!(
        "cron.quota_hold:hold_notice",
        |call, job: Plain, hold_seconds: Value| async {
            let near = near!(call);
            let job = job.0.as_object().cloned().unwrap_or_default();
            super::hold::notice(&near, &job, &hold_seconds).await
        }
    ),
    flow!(
        "cron.jobs_error_text:sanitize_persisted_error",
        |call, error: Value| async { errors::sanitize(&near!(call), &error).await }
    ),
];

#[cfg(test)]
mod tests {
    use super::{cleaned, detail, marked, script_summary, with_stop};

    #[test]
    fn the_output_of_a_script_stays_out_of_the_message() {
        assert_eq!(
            detail("Script not found: /srv/jobs/check.py. Cron scripts live elsewhere"),
            "Script not found: /srv/jobs/check.py"
        );
        assert_eq!(
            detail("Script not found: password is x"),
            "Script not found"
        );
        assert_eq!(detail("Script exited with code 2\nsecret"), "");
        assert_eq!(
            script_summary("Script exited with code 2\nsecret"),
            "Script exited with code 2"
        );
        assert_eq!(
            script_summary("nothing"),
            "The script did not finish successfully."
        );
    }

    #[test]
    fn a_marker_in_the_first_line_is_a_failure() {
        assert_eq!(
            marked("[CRON_FAILURE] \nno disk\n"),
            Some("no disk".to_owned())
        );
        assert_eq!(
            marked("[CRON_FAILURE]"),
            Some("Cron agent reported failure.".to_owned())
        );
        assert_eq!(marked("All good\n[CRON_FAILURE]"), None);
    }

    #[test]
    fn an_error_becomes_one_short_line() {
        assert_eq!(cleaned("ValueError:  bad\n value.."), "bad value");
        assert_eq!(cleaned(&"x".repeat(200)), format!("{}...", "x".repeat(177)));
        assert_eq!(with_stop("Bad"), "Bad.");
        assert_eq!(with_stop("Bad?"), "Bad?");
    }
}
