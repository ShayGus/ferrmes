//! The status of the gateway, and how a dashboard learns whether it works. It is a part of `gateway/status.py` and
//! `gateway/status_served.py` of Hermes.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    homes::{AnyPath, HOME, HOMES, PID_FILE, STATUS_FILE, USER, as_path, own},
    records::{ARGV, CODE, PID, Record, first_status, object, own_record, read},
    state::{store, turns},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{float_text, is_true, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{self, HermesPath, Object, Plain, Set, Tuple, is_word, members, to_text},
    },
    time::{now, seconds},
};

const UNSET: &str = "gateway.status:_UNSET";
const STATE: &str = "gateway.status:_runtime_status_state";
const STATE_PATH: &str = "gateway.status:_runtime_status_state_path";
const STATE_LOCK: &str = "gateway.status:_runtime_status_state_lock";
const LISTENERS: &str = "gateway.config:SHARED_LISTENER_MIRROR_PLATFORMS";
const SHARED: &str = "gateway.config:SERVED_PROFILE_MIRROR_PLATFORMS";
const PATHS: &str = "gateway.config:SHARED_LISTENER_MIRROR_PATHS";

const UPDATE: &[&str] = &[UNSET, STATE, STATE_PATH, PID, ARGV, HOME, USER, CODE];
const LIVENESS: &[&str] = &[UNSET, HOMES[0]];

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.status:record_start_and_check_storm",
        &["gateway.status:get_hermes_home()"],
        |call, max_starts: usize, window_s: f64, backoff_cap_s: f64| {
            let HermesPath { path } = call.need("gateway.status:get_hermes_home()")?;
            let count = count_starts(&path, max_starts, window_s);
            count.filter(|count| *count > max_starts).map(|count| {
                let doubled = u32::try_from((count - max_starts).min(6)).unwrap_or(6);
                let pause = f64::from(5 * 2_u32.pow(doubled)).min(backoff_cap_s);
                values::Record {
                    class: "gateway.status:StormInfo".to_owned(),
                    fields: json!({"count": count, "window_s": window_s, "backoff_s": pause}),
                }
            })
        }
    )
    .alone(),
    flow!(
        "gateway.status:_prepare_runtime_status_update",
        UPDATE,
        |call| update(call)
    )
    .alone(),
    flow!(
        "gateway.status:_emit_runtime_status_transition",
        |call, previous_payload: Value, payload: Value| async {
            let near = Live::argument(call, "payload");
            let emit = "agent.monitoring.gateway_health:emit_runtime_status_transition";
            except(
                near.function::<Value>(emit, (previous_payload, payload))
                    .await,
            )
            .map(|_| ())
        }
    ),
    flow!(
        "gateway.status:write_runtime_status",
        |call, reload_existing: bool, wait_timeout: Option<f64>, fields: Map<String, Value>| async {
            let mut fields = fields;
            fields.insert("reload_existing".to_owned(), reload_existing.into());
            let (writer, number) = submit(call, fields).await?;
            writer
                .call_named::<Value>("wait", [number], json!({"timeout": wait_timeout}))
                .await
        }
    ),
    flow!("gateway.status:publish_runtime_status", |call,
                                                    fields: Map<
        String,
        Value,
    >| async {
        let mut fields = fields;
        fields.insert("load_existing".to_owned(), false.into());
        Ok::<_, HermesError>(submit(call, fields).await?.1)
    }),
    flow!(
        "gateway.status:multiplexer_liveness_for_profile",
        |call, profile_dir: AnyPath| async {
            let near = Live::argument(call, "profile_dir");
            served_by(&near, profile_dir.0)
                .await
                .map(|found| found.map(|items| Tuple { items }))
        }
    ),
    plain!(
        "gateway.status:shared_listener_mirror_platforms",
        &[LISTENERS, SHARED, PATHS],
        |call, runtime: Option<Record>, profile: String| {
            Mirrors::of(call)?.entries(runtime.as_ref(), &profile)
        }
    )
    .alone(),
    plain!(
        "gateway.status_served:served_profile_mirror_platforms",
        &[LISTENERS, SHARED, PATHS],
        |call, runtime: Option<Record>, profile: String| {
            Mirrors::of(call)?.entries(runtime.as_ref(), &profile)
        }
    ),
    plain!(
        "gateway.status:profile_platforms_from_multiplexer",
        &[LISTENERS, SHARED, PATHS],
        |call, runtime: Option<Record>, profile: String| {
            Mirrors::of(call)?.of_profile(runtime.as_ref(), &profile)
        }
    )
    .alone(),
    flow!(
        "gateway.status_served:served_profile_runtime",
        &[LISTENERS, SHARED, PATHS],
        |call| { projected(call) }
    ),
    flow!("gateway.status_served:local_liveness_pid", |call| async {
        let found = Live::argument(call, "liveness");
        if found.field::<Value>("source").await? == "health" {
            return Ok(Value::Null);
        }
        found.field("pid").await
    }),
    flow!(
        "gateway.status:resolve_gateway_liveness",
        LIVENESS,
        |call, profile_dir: Option<HermesPath>, use_cache: bool| async {
            Ladder::of(call, profile_dir.map(|dir| dir.path))
                .climb(call, use_cache)
                .await
        }
    ),
];

/// Notes this start. Returns how many there were in the last seconds, or `None` if the file does not work.
fn count_starts(home: &Path, most: usize, window: f64) -> Option<usize> {
    let work = || {
        let path = home.join("gateway-starts.log");
        fs::create_dir_all(home)?;
        let old = match fs::read_to_string(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            old => old?,
        };
        let now = seconds();
        let old = old.trim_start_matches('\u{feff}').lines();
        let mut starts: Vec<f64> = old.filter_map(|line| strip(line).parse().ok()).collect();
        starts.push(now);
        let first = starts.len().saturating_sub(40.max(most * 4));
        let lines: Vec<_> = starts[first..]
            .iter()
            .map(|start| float_text(*start))
            .collect();
        let new = path.with_extension("tmp");
        fs::write(&new, lines.join("\n") + "\n")?;
        fs::rename(&new, &path)?;
        Ok::<_, std::io::Error>(
            starts
                .iter()
                .filter(|start| now - **start <= window)
                .count(),
        )
    };
    work()
        .inspect_err(|error| {
            tracing::debug!("respawn-storm breaker bookkeeping failed (non-fatal): {error}");
        })
        .ok()
}

/// Gives a value the form that a reader expects.
type Form = fn(&Value) -> Option<Value>;

/// The new values of a status. The caller of the update gives only some of them.
struct Changes<'a> {
    call: &'a Call,
    unset: Value,
}

impl Changes<'_> {
    fn get(&self, name: &str) -> Option<Value> {
        self.call.get(name).filter(|value| *value != self.unset)
    }

    /// Puts each value that the caller gives into the record, in a form that a reader expects.
    fn put(&self, record: &mut Record, fields: &[(&str, &str, Form)]) -> Option<()> {
        for (name, parameter, form) in fields {
            if let Some(value) = self.get(parameter) {
                record.insert((*name).to_owned(), form(&value)?);
            }
        }
        Some(())
    }
}

/// A word of an enumeration counts as its text.
fn as_it_is(value: &Value) -> Option<Value> {
    if value.get("$enum").is_some() {
        return value.get("v").cloned();
    }
    Plain::deserialize(value).ok().map(|Plain(value)| value)
}

#[expect(clippy::unnecessary_wraps, reason = "each form has this type")]
fn as_answer(value: &Value) -> Option<Value> {
    Some(is_true(value).into())
}

fn as_list(value: &Value) -> Option<Value> {
    if !is_true(value) {
        return Some(json!([]));
    }
    Some(members(value)?.clone().into())
}

/// `gateway.status:_apply_set_fields` of Hermes is a part of [`Changes::put`].
fn as_list_or_none(value: &Value) -> Option<Value> {
    if is_true(value) {
        as_list(value)
    } else {
        Some(Value::Null)
    }
}

fn as_text_or_none(value: &Value) -> Option<Value> {
    if is_true(value) {
        Some(to_text(value)?.into())
    } else {
        Some(Value::Null)
    }
}

fn as_reasons(value: &Value) -> Option<Value> {
    let Value::Object(reasons) = value else {
        return (!is_true(value)).then(|| json!({}));
    };
    let texts = reasons
        .iter()
        .map(|(name, reason)| Some((name.clone(), to_text(reason)?.into())));
    texts.collect::<Option<Record>>().map(Value::Object)
}

/// The next status, from the last one and what the caller changes. `None` is a value that only Python can read.
fn next_status(call: &Call, last: &Record) -> Option<Record> {
    let own = own_record(call)?;
    let changes = Changes {
        call,
        unset: json!(call.need::<Object>(UNSET)?),
    };
    let mut next = last.clone();
    let mut apps = match next.remove("platforms") {
        Some(Value::Object(apps)) => apps,
        _ => Map::new(),
    };
    let kept: Option<String> = call.get("drop_profile_platforms")?;
    let prefix = kept
        .filter(|name| !name.is_empty())
        .map(|name| format!("{name}:"));
    if call.get("clear_profile_platforms")? || prefix.is_some() {
        let keep: Value = call.get("keep_platforms")?;
        let keep = members(&keep)?;
        apps.retain(|name, _| {
            !name.contains(':')
                || prefix
                    .as_ref()
                    .is_some_and(|prefix| !name.starts_with(prefix))
                || keep.iter().any(|kept| kept == name)
        });
    }
    for name in ["kind", "pid", "argv", "start_time"] {
        next.insert(name.to_owned(), own[name].clone());
    }
    next.insert("updated_at".to_owned(), now().into());
    next.extend(call.need::<Record>(CODE)?);
    changes.put(
        &mut next,
        &[
            ("gateway_state", "gateway_state", as_it_is),
            ("exit_reason", "exit_reason", as_it_is),
            ("restart_requested", "restart_requested", as_answer),
            ("active_agents", "active_agents", |value| {
                Some(turns(value)?.into())
            }),
            ("active_work", "active_work", as_list_or_none),
            ("served_profiles", "served_profiles", as_list),
            // Why the gateway cannot serve a profile. A client reads it and does not wait.
            ("parked_profiles", "parked_profiles", as_reasons),
            (
                "multiplex_standalone_reason",
                "multiplex_standalone_reason",
                as_text_or_none,
            ),
            ("session_store", "session_store", |value| Some(store(value))),
        ],
    )?;
    if let Some(app) = changes.get("platform") {
        let app = as_it_is(&app)?;
        let name = app.as_str()?.to_owned();
        let mut entry = apps.get(&name).cloned().map_or_else(Record::new, object);
        if changes
            .get("platform_state")
            .is_some_and(|state| is_word(&state, "connected"))
        {
            entry.insert("needs_attention".to_owned(), false.into());
            entry.insert("retrying_since".to_owned(), Value::Null);
        }
        changes.put(
            &mut entry,
            &[
                ("state", "platform_state", as_it_is),
                ("error_code", "error_code", as_it_is),
                ("error_message", "error_message", as_it_is),
                ("needs_attention", "needs_attention", as_answer),
                ("retrying_since", "retrying_since", as_it_is),
                ("metrics", "platform_metrics", as_it_is),
                ("ingress_url", "ingress_url", as_it_is),
                ("listener_base", "listener_base", as_it_is),
            ],
        )?;
        entry.insert("updated_at".to_owned(), now().into());
        entry.insert("writer_pid".to_owned(), own["pid"].clone());
        entry.insert("writer_start_time".to_owned(), own["start_time"].clone());
        apps.insert(name, entry.into());
    }
    next.insert("platforms".to_owned(), apps.into());
    Some(next)
}

/// Makes the next status of this gateway. The caller holds the lock of the status.
async fn update(call: &Call) -> Step<Tuple<(HermesPath, Plain, Plain)>> {
    let module = Live::name(call, "importlib:import_module")
        .part_of("", ["gateway.status"])
        .await?;
    let wrong = || {
        HermesError::new(
            "builtins:TypeError",
            "a value of the status has a wrong type",
        )
    };
    let path = own(call).ok_or_else(wrong)?.join(STATUS_FILE);
    let known: Option<HermesPath> = call.need(STATE_PATH).flatten();
    let last: Option<Plain> = call.need(STATE).flatten();
    let is_old =
        call.get("reload_existing") == Some(true) || known.is_none_or(|known| known.path != path);
    let last = if let Some(Plain(last)) = last.filter(|_| !is_old) {
        object(last)
    } else {
        let loads = call.get("load_existing") != Some(false);
        let saved = if loads {
            read(&path, false).ok().flatten()
        } else {
            None
        };
        let saved = saved.filter(|saved| !saved.is_empty());
        let first = saved.or_else(|| first_status(call)).ok_or_else(wrong)?;
        module
            .set("_runtime_status_state_path", as_path(path.clone()))
            .await?;
        first
    };
    let next = next_status(call, &last).ok_or_else(wrong)?;
    let next = Plain(next.into());
    module.set("_runtime_status_state", &next).await?;
    Ok(Tuple {
        items: (as_path(path), next, Plain(last.into())),
    })
}

/// Gives a new status to the thread that writes the file. Returns that thread, and the number of this write.
async fn submit(call: &Call, fields: Map<String, Value>) -> Step<(Live<'_>, Value)> {
    let near = Live::name(call, STATE_LOCK);
    let work = async {
        let prepare = near.other("gateway.status:_prepare_runtime_status_update");
        let Tuple {
            items: (path, next, last),
        }: Tuple<(HermesPath, Value, Value)> =
            prepare.call_named("", (), Value::Object(fields)).await?;
        let writer = near
            .other("gateway.status:_get_runtime_status_writer")
            .part_of("", ())
            .await?;
        let number: Value = writer.call("submit", (path, &next)).await?;
        Ok((writer, number, next, last))
    };
    let (writer, number, next, last) = near.hold("", work).await?;
    let emit = "gateway.status:_emit_runtime_status_transition";
    near.function::<Value>(emit, (last, next)).await?;
    Ok((writer, number))
}

/// The gateway that answers for the profile with this home, and its status. One gateway can serve all profiles, and
/// then the home of a profile has no files about a gateway.
async fn served_by(near: &Live<'_>, home: PathBuf) -> Step<Option<(i64, Plain)>> {
    let find = near.other("gateway.status:profile_name_for_home");
    let name: Option<String> = find.call("", [as_path(home.clone())]).await?;
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let AnyPath(root) = near
        .function("hermes_constants:get_default_hermes_root", ())
        .await?;
    let is_default = name == "default";
    // A copy of a profile in another place has the same name, but no gateway serves it.
    let usual = as_path(root.join("profiles").join(&name));
    let same = "gateway.status:_same_hermes_home";
    if !is_default && !near.function::<bool>(same, (as_path(home), usual)).await? {
        return Ok(None);
    }
    let owner = near
        .other("gateway.host_topology:host_gateway_topology")
        .make("", ())
        .await?;
    let is_served = match &owner {
        Some(owner) => is_true(&owner.call("serves", [&name]).await?),
        None => false,
    };
    let served_by_default = "hermes_cli.gateway:named_profile_served_by_running_multiplexer";
    let (pid, home): (Option<i64>, PathBuf) = match owner {
        Some(owner) if is_served => {
            let home: Option<AnyPath> = owner.field("home").await?;
            (
                owner.field("pid").await?,
                home.map_or(root, |AnyPath(home)| home),
            )
        }
        // An old gateway does not write which profiles it serves.
        _ if !is_default && is_true(&near.function(served_by_default, [&name]).await?) => {
            let pid = "hermes_cli.gateway_multiplex_served:live_default_gateway_pid";
            (near.function(pid, ()).await?, root)
        }
        _ => return Ok(None),
    };
    let Some(pid) = pid else {
        return Ok(None);
    };
    let read = "gateway.status:read_runtime_status";
    let status: Option<Plain> = near
        .function(read, [as_path(home.join(STATUS_FILE))])
        .await?;
    Ok(Some((pid, status.unwrap_or_else(|| Plain(json!({}))))))
}

/// The chat apps that all profiles use through the default one.
struct Mirrors {
    listeners: Vec<String>,
    names: Vec<String>,
    paths: BTreeMap<String, String>,
}

impl Mirrors {
    fn of(call: &Call) -> Option<Self> {
        let Set {
            items: listeners, ..
        } = call.need(LISTENERS)?;
        let Set {
            items: mut names, ..
        } = call.need::<Set<String>>(SHARED)?;
        names.sort();
        Some(Self {
            listeners,
            names,
            paths: call.need(PATHS)?,
        })
    }

    /// The entries of the default profile that count for another one too.
    fn entries(&self, status: Option<&Record>, profile: &str) -> Record {
        let mut mirrors = Map::new();
        let apps = status.and_then(|status| status.get("platforms")?.as_object());
        let Some(apps) = apps.filter(|_| !profile.is_empty() && profile != "default") else {
            return mirrors;
        };
        for name in &self.names {
            let Some(entry) = apps.get(name).and_then(Value::as_object) else {
                continue;
            };
            let state = entry
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let is_up = ["connected", "connecting", "retrying"].contains(&state);
            if self.listeners.contains(name) && !is_up {
                continue;
            }
            // Each profile has its own address below the one of the default profile.
            let base = entry
                .get("listener_base")
                .and_then(Value::as_str)
                .filter(|base| !base.is_empty());
            let path = self.paths.get(name).map_or("", String::as_str);
            let mut entry = entry.clone();
            entry.shift_remove("listener_base");
            entry.insert(
                "ingress_url".to_owned(),
                json!(base.map(|base| format!("{base}/p/{profile}{path}"))),
            );
            entry.insert("mirrored_from".to_owned(), "default".into());
            mirrors.insert(name.clone(), entry.into());
        }
        mirrors
    }

    /// The chat apps of a profile, from the status of the gateway that serves all of them.
    fn of_profile(&self, status: Option<&Record>, profile: &str) -> Record {
        let Some(apps) = status.and_then(|status| status.get("platforms")?.as_object()) else {
            return Map::new();
        };
        let prefix = format!("{profile}:");
        let mut found = self.entries(status, profile);
        let own = apps
            .iter()
            .filter_map(|(name, entry)| Some((name.strip_prefix(&prefix)?, entry)));
        // The names of the default profile have no prefix.
        let plain = apps
            .iter()
            .filter(|(name, _)| profile == "default" && !name.contains(':'));
        let plain = plain.map(|(name, entry)| (name.as_str(), entry));
        for (name, entry) in own.chain(plain).filter(|(_, entry)| entry.is_object()) {
            found.insert(name.to_owned(), entry.clone());
        }
        found
    }
}

/// The status of the gateway for all profiles, as the one of this profile. `None` if the profile has its own gateway.
async fn projected(call: &Call) -> Step<Option<Plain>> {
    let near = Live::argument(call, "home");
    let own: Value = call.get("own_runtime").unwrap_or_default();
    if !own.is_null() {
        let find = near.other("gateway.status:get_runtime_status_running_pid");
        let args = (near.given("own_runtime"),);
        let pid: Value = find
            .call_named("", args, json!({"expected_home": near}))
            .await?;
        if !pid.is_null() {
            return Ok(None);
        }
    }
    let served: Option<Tuple<(i64, Record)>> = near
        .function("gateway.status:multiplexer_liveness_for_profile", [&near])
        .await?;
    let Some(Tuple {
        items: (pid, mut status),
    }) = served.filter(|served| !served.items.1.is_empty())
    else {
        return Ok(None);
    };
    if call
        .get::<i64>("gateway_pid")
        .is_some_and(|known| known != pid)
    {
        return Ok(None);
    }
    let name: Option<String> = near
        .function("gateway.status:profile_name_for_home", [&near])
        .await?;
    let name = name
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_owned());
    let project = "gateway.status:profile_platforms_from_multiplexer";
    let apps: Value = near.function(project, (&status, name)).await?;
    status.insert("platforms".to_owned(), apps);
    Ok(Some(Plain(status.into())))
}

/// How the dashboard learns whether a gateway works. It asks one source after the other, the best one first. A source
/// that breaks gives no answer, but the page still shows the rest.
struct Ladder<'a> {
    near: Live<'a>,
    home: Option<PathBuf>,
    is_broken: bool,
}

/// `gateway.status:resolve_gateway_liveness.guarded` of Hermes is [`Ladder::take`].
impl<'a> Ladder<'a> {
    fn of(call: &'a Call, home: Option<PathBuf>) -> Self {
        Self {
            near: Live::name(call, STATE_LOCK),
            home,
            is_broken: false,
        }
    }

    fn take<T>(&mut self, answer: Step<T>) -> Step<Option<T>> {
        let answer = except(answer)?;
        self.is_broken |= answer.is_err();
        Ok(answer.ok())
    }

    /// The function that the caller gives, or the usual one.
    fn probe(&self, call: &'a Call, parameter: &str, usual: &str) -> Live<'a> {
        let usual = || self.near.other(&format!("gateway.status:{usual}"));
        Live::optional(call, parameter).unwrap_or_else(usual)
    }

    fn file(&self, name: &str) -> Option<HermesPath> {
        self.home.as_ref().map(|home| as_path(home.join(name)))
    }

    async fn climb(mut self, call: &'a Call, is_cached: bool) -> Step<values::Record<Value>> {
        let usual = if is_cached {
            "get_running_pid_cached"
        } else {
            "get_running_pid"
        };
        let probe = self.probe(call, "pid_probe", usual);
        let answer: Step<Value> = match self.file(PID_FILE) {
            Some(path) => probe.call("", [path]).await,
            None => probe.call("", ()).await,
        };
        let pid = self.take(answer)?.unwrap_or_default();
        if !pid.is_null() {
            return Ok(liveness(
                json!({"running": true, "pid": pid, "source": "pid"}),
            ));
        }
        let mut body = Value::Null;
        if let Some(probe) = Live::optional(call, "health_probe") {
            // The gateway can be in another container. Its number says nothing here.
            let answer: Step<Tuple<(Value, Value)>> = probe.call("", ()).await;
            if let Some(Tuple {
                items: (is_alive, found),
            }) = self.take(answer)?
            {
                body = found;
                if is_true(&is_alive) {
                    let pid = body.get("pid").cloned().unwrap_or_default();
                    let found = json!({"running": true, "pid": pid, "source": "health", "health_body": body});
                    return Ok(liveness(found));
                }
            }
        }
        let given: Value = call.get("runtime").unwrap_or_default();
        let mut status = given;
        if call
            .need::<Object>(UNSET)
            .is_some_and(|unset| status == json!(unset))
        {
            let reader = self.probe(call, "runtime_reader", "read_runtime_status");
            let named = self
                .file(STATUS_FILE)
                .map_or_else(|| json!({}), |path| json!({"path": path}));
            let answer = reader.call_named("", (), named).await;
            status = self.take(answer)?.unwrap_or_default();
        }
        let probe = self.probe(call, "runtime_pid_probe", "get_runtime_status_running_pid");
        let named = self
            .home
            .clone()
            .map(|home| json!({"expected_home": as_path(home)}));
        // Without a record the probe takes the one of this gateway, and that is another home.
        let status = if self.home.is_some() && status.is_null() {
            json!({})
        } else {
            status
        };
        let answer = probe
            .call_named("", [status], named.unwrap_or_else(|| json!({})))
            .await;
        let pid: Value = self.take(answer)?.unwrap_or_default();
        if !pid.is_null() {
            let found = json!({"running": true, "pid": pid, "source": "runtime_status", "health_body": body});
            return Ok(liveness(found));
        }
        let home = self.home.clone().or_else(|| own(call)).map(as_path);
        let served = "gateway.status:multiplexer_liveness_for_profile";
        let answer: Step<Option<Tuple<(Value, Value)>>> = self.near.function(served, [home]).await;
        if let Some(Tuple {
            items: (pid, status),
        }) = self.take(answer)?.flatten()
        {
            return Ok(liveness(json!({
                "running": true, "pid": pid, "source": "multiplexer", "health_body": body, "runtime": status,
            })));
        }
        Ok(liveness(json!({
            "running": false, "pid": null, "source": "none", "health_body": body, "probe_error": self.is_broken,
        })))
    }
}

fn liveness(found: Value) -> values::Record<Value> {
    let mut fields = object(json!({"health_body": null, "probe_error": false, "runtime": null}));
    fields.extend(object(found));
    values::Record {
        class: "gateway.status:GatewayLiveness".to_owned(),
        fields: fields.into(),
    }
}
