//! Watches a page or the output of a script: the agent of a job runs only when it changed.
//!
//! `cron/monitor.py`.

use std::{fs, path::PathBuf};

use ferrmes_access::access::ask::{Done, ask, except, must};
use ferrmes_base::{
    difflib::unified_diff,
    python,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Plain, Truth, Tuple},
    },
};
use ferrmes_delivery::delivery::python_text::lines;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    Job, clock, edit,
    files::{make_folder, os_at, read_text, remove},
    get, log_to,
    store::Store,
};

const LOG: &str = "cron.monitor";
/// The letters of the changes, and of the output, that the agent gets.
const MOST_OF_CHANGES: usize = 4000;
const MOST_OF_OUTPUT: usize = 8000;
/// The bytes of a page that Hermes reads.
const MOST_BYTES: usize = 262_144;
const MOST_REDIRECTS: usize = 5;

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

/// `(job.get(name) or "").strip()`.
fn text(job: &Job, name: &str) -> String {
    let text = get(job, name).as_str().unwrap_or_default();
    python::strip(text).to_owned()
}

/// `job_has_monitor(job)`.
pub fn has(job: &Job) -> bool {
    ["monitor_script", "monitor_url"]
        .iter()
        .any(|name| !text(job, name).is_empty())
}

fn hash(output: &str) -> String {
    Sha256::digest(output)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `build_monitor_diff(old, new)`.
fn diff(old: &str, new: &str) -> String {
    let ended = |text| -> Vec<String> {
        let lines = lines(text).into_iter();
        lines.map(|line| format!("{line}\n")).collect()
    };
    let (old, new) = (ended(old), ended(new));
    let [old, new] = [&old, &new].map(|lines| lines.iter().map(String::as_str).collect::<Vec<_>>());
    let changes = unified_diff(&old, &new, "previous", "current").concat();
    let changes = changes.strip_suffix('\n').unwrap_or(&changes);
    cut(changes, MOST_OF_CHANGES, "diff")
}

fn cut(text: &str, most: usize, name: &str) -> String {
    let start = python::first_letters(text, most);
    if start.len() == text.len() {
        return text.to_owned();
    }
    format!("{start}\n... [{name} truncated]")
}

/// What a look at the source found.
#[derive(Default)]
pub struct Look {
    pub is_good: bool,
    pub is_changed: bool,
    is_first: bool,
    /// What the agent gets.
    pub text: Option<String>,
    pub error: Option<String>,
    /// The new state, when the caller writes it down later.
    pub staged: Option<Value>,
}

impl Look {
    fn record(self) -> Value {
        json!({
            "ok": self.is_good, "changed": self.is_changed, "first_run": self.is_first,
            "context_block": self.text, "error": self.error, "staged": self.staged.map(Plain),
        })
    }
}

async fn place(store: &Store<'_>, id: &str) -> Done<PathBuf> {
    Ok(store.output_of(&id.into())?.join("monitor_last_output.txt"))
}

async fn last_output(near: &Live<'_>, id: &str) -> Done<String> {
    let read = async {
        let path = place(&Store::open(near).await?, id).await?;
        if !path.exists() {
            return Ok(String::new());
        }
        os_at(read_text(&path), &path)
    };
    match except(read.await)? {
        Ok(text) => Ok(text),
        Err(error) => {
            let id = python::quoted(id);
            let error = error.text();
            let text = format!("Monitor: failed to read last output for {id}: {error}");
            log_to(near, LOG, "warning", &text).await?;
            Ok(String::new())
        }
    }
}

/// `_fetch_monitor_url(url)`: each address on the way must be one that Hermes may open.
async fn fetch(near: &Live<'_>, url: &str) -> Done<(bool, String)> {
    let start = url.to_lowercase();
    if !start.starts_with("http://") && !start.starts_with("https://") {
        let url = python::quoted(url);
        return Ok((false, format!("monitor_url must be http(s): {url}")));
    }
    match except(fetch_page(near, url).await)? {
        Err(error) => Ok((false, format!("monitor_url fetch failed: {}", error.text()))),
        done => done,
    }
}

async fn fetch_page(near: &Live<'_>, url: &str) -> Done<(bool, String)> {
    let named = json!({
        "timeout": 30, "follow_redirects": false,
        "headers": Plain(json!({"User-Agent": "hermes-cron-monitor", "Accept-Encoding": "identity"})),
    });
    let new = near.other("utils.url_safety:create_ssrf_safe_client");
    let scope = new.open("", (), named).await?;
    let work = async {
        let client = scope.object()?;
        let mut url = url.to_owned();
        for _ in 0..=MOST_REDIRECTS {
            let is_safe = "utils.url_safety:is_safe_url";
            if !ask::<Truth>(near, is_safe, json!([url])).await?.0 {
                let text = "monitor_url blocked: private/internal or unsafe destination (intranet monitors need \
                            security.allow_private_urls: true)";
                return Ok((false, text.to_owned()));
            }
            let stream = client.open("stream", ("GET", &url), json!({})).await?;
            let part = async {
                let answer = stream.object()?;
                read_answer(near, &answer, &url).await
            };
            let done = part.await;
            match stream.leave(done).await? {
                Answer::Moved(next) => url = next,
                Answer::NoPlace => {
                    let text = "monitor_url redirect without a Location header";
                    return Ok((false, text.to_owned()));
                }
                Answer::Page(page) => return Ok((true, page)),
            }
        }
        Ok((
            false,
            format!("monitor_url exceeded {MOST_REDIRECTS} redirects"),
        ))
    };
    let done = work.await;
    scope.leave(done).await
}

enum Answer {
    Page(String),
    Moved(String),
    NoPlace,
}

async fn read_answer(near: &Live<'_>, answer: &Live<'_>, url: &str) -> Done<Answer> {
    if answer.field::<Truth>("is_redirect").await?.0 {
        let next: Option<String> = answer.call("headers.get", ["location"]).await?;
        let Some(next) = next.filter(|next| !next.is_empty()) else {
            return Ok(Answer::NoPlace);
        };
        let next = ask(near, "urllib.parse:urljoin", json!([url, next])).await?;
        return Ok(Answer::Moved(next));
    }
    answer.call::<Value>("raise_for_status", ()).await?;
    let mut page = Vec::new();
    let parts = must(answer.make("iter_raw", ()).await?)?;
    let next = near.other("builtins:next");
    while page.len() <= MOST_BYTES {
        let part: Option<Bytes> = next.call("", (&parts, Value::Null)).await?;
        let Some(Bytes(part)) = part else {
            break;
        };
        page.extend(part);
    }
    page.truncate(MOST_BYTES);
    Ok(Answer::Page(String::from_utf8_lossy(&page).into_owned()))
}

/// `_run_monitor_source(job)`.
async fn read_source(near: &Live<'_>, job: &Job) -> Done<(bool, String)> {
    let script = text(job, "monitor_script");
    if !script.is_empty() {
        let folder = Some(text(job, "workdir")).filter(|folder| !folder.is_empty());
        let named = json!({"workdir": folder, "interpreter": get(job, "interpreter")});
        let Tuple { items } = near
            .other("cron.scheduler_script:_run_job_script")
            .call_named("", [script], named)
            .await?;
        return Ok(items);
    }
    let url = text(job, "monitor_url");
    if !url.is_empty() {
        let fetch = "cron.monitor:_fetch_monitor_url";
        let Tuple { items } = ask(near, fetch, json!([url])).await?;
        return Ok(items);
    }
    let text = "monitor job has neither monitor_script nor monitor_url";
    Ok((false, text.to_owned()))
}

/// `check_monitor(job, commit=…)`. Without `commit`, the caller writes the new state down when the agent has it.
pub async fn check(near: &Live<'_>, job: &Job, is_written_now: bool) -> Done<Look> {
    let id = match get(job, "id") {
        id if python::is_true(id) => python::str_of(id),
        _ => String::new(),
    };
    let (is_good, output) = read_source(near, job).await?;
    if !is_good {
        return Ok(Look {
            error: Some(output),
            ..Look::default()
        });
    }
    let (new, last) = (
        hash(&output),
        &get(job, "monitor_state")["last_output_hash"],
    );
    if *last == new.as_str() {
        return Ok(Look {
            is_good,
            ..Look::default()
        });
    }
    let shown = cut(&output, MOST_OF_OUTPUT, "output");
    let current = format!("### Current output\n\n```\n{shown}\n```");
    let is_first = last.is_null();
    let text = if is_first {
        format!(
            "## Monitor Baseline (first run)\n\nThis is the first observation of the monitored source — there is no \
             previous output to diff against.\n\n{current}"
        )
    } else {
        let diff = diff(&last_output(near, &id).await?, &output);
        format!(
            "## MONITOR CHANGE DETECTED\n\nThe monitored source's output changed since the last run.\n\n### Diff \
             (previous → current)\n\n```diff\n{diff}\n```\n\n{current}"
        )
    };
    let staged = if is_written_now {
        write_now(near, &id, &new, &output).await?;
        None
    } else {
        Some(json!({"hash": new, "output": output, "baseline": last}))
    };
    Ok(Look {
        is_good,
        is_changed: true,
        is_first,
        text: Some(text),
        error: None,
        staged,
    })
}

async fn new_state(near: &Live<'_>, hash: &Value) -> Done<Job> {
    let now = clock::now(near).await?.iso();
    let state = json!({"last_output_hash": hash, "last_changed_at": now});
    Ok(Job::from_iter([("monitor_state".to_owned(), state)]))
}

/// `_persist_monitor_state(job_id, new_hash, output)`.
async fn write_now(near: &Live<'_>, id: &str, hash: &str, output: &str) -> Done<()> {
    let shown = python::quoted(id);
    let write = async {
        let path = place(&Store::open(near).await?, id).await?;
        if let Some(folder) = path.parent() {
            make_folder(folder)?;
        }
        os_at(fs::write(&path, output), &path)
    };
    if let Err(error) = except(write.await)? {
        let error = error.text();
        let text = format!("Monitor: failed to persist last output for {shown}: {error}");
        log_to(near, LOG, "warning", &text).await?;
    }
    let update = async {
        let state = new_state(near, &hash.into()).await?;
        edit::update(near, id, state).await
    };
    if let Err(error) = except(update.await)? {
        let error = error.text();
        let text = format!("Monitor: failed to persist state for {shown}: {error}");
        log_to(near, LOG, "warning", &text).await?;
    }
    Ok(())
}

/// `commit_staged_monitor_state(job_id, staged, claim_by)`: writes the new state down, unless another run did it.
pub async fn commit(near: &Live<'_>, id: &str, staged: &Value, claim: &Value) -> Done<bool> {
    let store = Store::open(near).await?;
    let path = place(&store, id).await?;
    let failed = async |error: String| {
        let id = python::quoted(id);
        let text = format!("Monitor: failed to persist last output for {id}: {error}");
        log_to(near, LOG, "warning", &text).await
    };
    let word = Uuid::new_v4().simple();
    let temporary = path.with_file_name(format!("monitor_last_output.txt.{word}.tmp"));
    let write = || {
        if let Some(folder) = path.parent() {
            make_folder(folder)?;
        }
        let output = staged["output"].as_str().unwrap_or_default();
        os_at(fs::write(&temporary, output), &temporary)
    };
    let is_ready = match write() {
        Ok(()) => true,
        Err(error) => {
            failed(error.text()).await?;
            false
        }
    };
    let publish = async {
        let job = edit::find(near, id).await?.unwrap_or_default();
        let owner = &get(&job, "fire_claim")["by"];
        let current = &get(&job, "monitor_state")["last_output_hash"];
        if !(claim.is_null() || owner == claim) || *current != staged["baseline"] {
            return Ok(false);
        }
        if is_ready && let Err(error) = os_at(fs::rename(&temporary, &path), &temporary) {
            failed(error.text()).await?;
        }
        let update = async {
            let state = new_state(near, &staged["hash"]).await?;
            edit::update(near, id, state).await
        };
        if let Err(error) = except(update.await)? {
            let (id, error) = (python::quoted(id), error.text());
            let text = format!("Monitor: failed to persist state for {id}: {error}");
            log_to(near, LOG, "warning", &text).await?;
        }
        Ok(true)
    };
    let done = store.locked(publish).await;
    super::quiet(remove(&temporary))?;
    done
}

pub static RULES: &[Rule] = &[
    plain!("cron.monitor:job_has_monitor", &[], |call, job: Plain| {
        has(job.0.as_object().unwrap_or(&Job::new()))
    }),
    plain!(
        "cron.monitor:hash_monitor_output",
        &[],
        |call, output: String| hash(&output)
    ),
    plain!(
        "cron.monitor:build_monitor_diff",
        &[],
        |call, old: String, new: String| diff(&old, &new)
    ),
    flow!(
        "cron.monitor:_fetch_monitor_url",
        |call, url: String| async {
            let items = fetch(&near!(call), &url).await?;
            Done::Ok(Tuple { items })
        }
    ),
    flow!(
        "cron.monitor:check_monitor",
        |call, job: Plain, commit: Truth| async {
            let near = near!(call);
            let job = job.0.as_object().cloned().unwrap_or_default();
            let look = check(&near, &job, commit.0).await?;
            near.other("cron.monitor:MonitorOutcome")
                .make_named("", (), look.record())
                .await
        }
    ),
    flow!(
        "cron.monitor:commit_staged_monitor_state",
        |call, job_id: String, staged: Plain, claim_by: Value| async {
            commit(&near!(call), &job_id, &staged.0, &claim_by).await
        }
    ),
];
