//! The work of a room: the turns that its members run, and the lease of the one program that may start them. Each
//! function checks its values and then calls the function of the storage.

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    checks::{Check, Given, argument, compact, strange_fields},
    files,
    storage::Verb,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::{Dictionary, is_dictionary},
    },
    busy::made,
    python::number,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Tuple},
    },
    turn::tools::inside,
};

const CHECK: Check<'_> = Check("persistence.gateway.hosted_rooms:DriverValidationError");
/// The part of the storage.
const PART: &str = "hosted_room_driver";
const MOST_IN_ID: usize = 128;
pub(super) const PROMPT_BYTES: usize = 128 * 1024;
const RESULT_BYTES: usize = 256 * 1024;
/// The messages that one turn reads.
const MOST_INPUTS: usize = 128;
/// The keys of the payload of a turn.
pub(super) const REQUIRED: [&str; 3] = ["target_profile", "prompt", "source_event_seq"];
pub(super) const OPTIONAL: [&str; 4] = [
    "target_member_id",
    "input_context",
    "attachments",
    "lead_routing",
];
const STATUSES: &str = "gateway.hosted_room_driver:TASK_STATUSES";

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "attempt", "clock", "compute", "identity", "lease", "op", "self", "store",
];

/// A step on a turn that another program may have left behind. The caller says which attempt it means.
macro_rules! steps {
    ($name:literal) => {
        flow!(
            concat!("gateway.hosted_room_driver:", $name),
            |call, expected_execution_generation: Value, expected_cancel_generation: Value| async {
                let numbers =
                    Numbers::new(expected_execution_generation, expected_cancel_generation);
                numbers.check(call).await?;
                numbers.on(on_task(call, $name)).at_now(call).await
            }
        )
        .keeps(KEPT)
    };
}

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_task_input:validate_task_input",
        |_call, value: Value| async { task_input(&value) }
    ),
    flow!(
        "gateway.hosted_room_driver:_finite",
        |call, message: String, positive: bool| async {
            finite(&Live::argument(call, "compute"), &message, positive).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:_timestamp", |call| async { timestamp(call).await })
        .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:_lease_window",
        |call, ttl_seconds: Value| async {
            let items = window(call, &ttl_seconds).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:validate_bound_task_manifest",
        |_call, value: Value| async { task_files(&value) }
    ),
    flow!("gateway.hosted_room_driver:_task_payload", |call, value: Value| async {
        let payload = payload(&value)?;
        let near = Live::name(call, "json:dumps");
        let value = json!(payload);
        let text = compact(&near, &value, &value, true).await?;
        let hash = base16ct::lower::encode_string(&Sha256::digest(&text));
        Ok(Tuple {
            items: (payload, text, hash),
        })
    }),
    flow!("gateway.hosted_room_driver:_check_same_room", |call| async {
        same_room(call).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:_cancel_generation",
        |_call, value: Value| async {
            cancel_number(&value)?;
            Ok(value)
        }
    ),
    flow!(
        "gateway.hosted_room_driver:_expected_generations",
        |call, execution_generation: Value, cancel_generation: Value| async {
            Numbers::new(execution_generation, cancel_generation).check(call).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:_terminal_settlement_id",
        |_call, settlement_id: Value, status: Value| async { end_id(&settlement_id, &status) }
    ),
    flow!(
        "gateway.hosted_room_driver:_settlement",
        |call, settlement_id: Value, status: Value, result: Value| async {
            let id = End::new(settlement_id, status, result).check(call).await?;
            let now = timestamp(call).await?;
            Ok(Tuple { items: (id, now) })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:acquire_lease",
        |call,
         room_id: Value,
         gateway_id: Value,
         authority_epoch: Value,
         process_generation: Value,
         ttl_seconds: Value| async {
            let room = id(&room_id, "room_id")?;
            let gateway = id(&gateway_id, "gateway_id")?;
            let message = "authority_epoch must be a positive integer";
            let epoch = CHECK.number(&authority_epoch, message, 1, None)?;
            let process = id(&process_generation, "process_generation")?;
            let (now, seconds) = window(call, &ttl_seconds).await?;
            let verb = Verb::new(call, PART, "acquire_lease")
                .with("room_id", room)
                .with("gateway_id", gateway)
                .with("authority_epoch", epoch)
                .with("process_generation", process)
                .with("ttl_seconds", seconds);
            verb.with("now", now).run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:renew_lease",
        |call, ttl_seconds: Value| async {
            let (now, seconds) = window(call, &ttl_seconds).await?;
            let verb = Verb::new(call, PART, "renew_lease").on(argument("lease"));
            verb.with("ttl_seconds", seconds).with("now", now).run().await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:release_lease", |call| async {
        let verb = Verb::new(call, PART, "release_lease").on(argument("lease"));
        let Some(done) = verb.at_now(call).await? else {
            return Ok(Value::Null);
        };
        Ok(json!({"lease": inside(&done, "lease"), "idempotent": inside(&done, "idempotent")}))
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:admit_task",
        |call, payload: Value| async {
            self::payload(&payload)?;
            let verb = Verb::new(call, PART, "admit_task").on(argument("identity"));
            verb.with("payload", argument("payload")).at_now(call).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:start_task",
        |call, expected_cancel_generation: Value| async {
            same_room(call).await?;
            cancel_number(&expected_cancel_generation)?;
            let verb = on_task(call, "start_task");
            let verb = verb.with("expected_cancel_generation", expected_cancel_generation);
            verb.at_now(call).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:settle_task",
        |call,
         settlement_id: Value,
         status: Value,
         result: Value,
         allow_expired_lease: Value| async {
            let end = End::new(settlement_id, status, result);
            let id = end.check(call).await?;
            let verb = Verb::new(call, PART, "settle_task").on(argument("attempt"));
            let verb = end.on(verb, id);
            verb.with("allow_expired_lease", allow_expired_lease)
                .at_now(call)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:settle_stopping_task",
        |call,
         expected_execution_generation: Value,
         expected_cancel_generation: Value,
         settlement_id: Value,
         status: Value,
         result: Value| async {
            // An error about the settlement comes before one about the numbers.
            end_id(&settlement_id, &status)?;
            let numbers = Numbers::new(expected_execution_generation, expected_cancel_generation);
            let is_below = |value: &Value| number(value).is_none_or(|value| value < 1.0);
            if is_below(&numbers.execution) || is_below(&numbers.cancel) {
                return Err(CHECK.fail("stopping settlement generations are invalid"));
            }
            let end = End::new(settlement_id, status, result);
            let id = end.check(call).await?;
            let verb = numbers.on(on_task(call, "settle_stopping_task"));
            end.on(verb, id).at_now(call).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:resolve_indeterminate_task",
        |call,
         expected_execution_generation: Value,
         expected_cancel_generation: Value,
         settlement_id: Value,
         status: Value,
         result: Value| async {
            let numbers = Numbers::new(expected_execution_generation, expected_cancel_generation);
            numbers.check(call).await?;
            let end = End::new(settlement_id, status, result);
            let id = end.check(call).await?;
            let verb = numbers.on(on_task(call, "resolve_indeterminate_task"));
            end.on(verb, id).at_now(call).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:resolve_indeterminate_cancellation",
        |call,
         expected_execution_generation: Value,
         expected_cancel_generation: Value,
         cancel_id: Value| async {
            let numbers = Numbers::new(expected_execution_generation, expected_cancel_generation);
            numbers.check(call).await?;
            let id = id(&cancel_id, "cancel_id")?;
            let verb = numbers.on(on_task(call, "resolve_indeterminate_cancellation"));
            verb.with("cancel_id", id).at_now(call).await
        }
    )
    .keeps(KEPT),
    steps!("requeue_indeterminate_task"),
    steps!("requeue_deferred_task"),
    steps!("reopen_deferred_task"),
    flow!(
        "gateway.hosted_room_driver:defer_indeterminate_task",
        |call,
         expected_execution_generation: Value,
         expected_cancel_generation: Value,
         reason: Value| async {
            let numbers = Numbers::new(expected_execution_generation, expected_cancel_generation);
            numbers.defer(call, "defer_indeterminate_task", &reason).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:defer_unconfirmed_stop",
        |call,
         expected_execution_generation: Value,
         expected_cancel_generation: Value,
         reason: Value| async {
            let numbers = Numbers::new(expected_execution_generation, expected_cancel_generation);
            numbers.defer(call, "defer_unconfirmed_stop", &reason).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:requeue_not_admitted_task", |call| async {
        let now = timestamp(call).await?;
        let attempt = Live::argument(call, "attempt");
        one_room(&attempt, [inside(&attempt, "lease"), inside(&attempt, "identity")]).await?;
        let verb = Verb::new(call, PART, "requeue_not_admitted_task").on(argument("attempt"));
        verb.with("now", now).run().await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:cancel_task",
        |call, cancel_id: Value, expected_cancel_generation: Value| async {
            let id = id(&cancel_id, "cancel_id")?;
            cancel_number(&expected_cancel_generation)?;
            cancel(call, "cancel_task", id, expected_cancel_generation).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:begin_task_cancel",
        |call, cancel_id: Value, expected_cancel_generation: Value| async {
            let id = id(&cancel_id, "cancel_id")?;
            cancel_number(&expected_cancel_generation)?;
            cancel(call, "begin_task_cancel", id, expected_cancel_generation).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:complete_task_cancel",
        |call, cancel_id: Value, expected_cancel_generation: Value| async {
            let id = id(&cancel_id, "cancel_id")?;
            cancel(call, "complete_task_cancel", id, expected_cancel_generation).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:mark_attempt_indeterminate", |call| async {
        let attempt = Live::argument(call, "attempt");
        one_room(&attempt, [argument("lease"), inside(&attempt, "identity")]).await?;
        let verb = Verb::new(call, PART, "mark_attempt_indeterminate")
            .on(argument("attempt"))
            .on(argument("lease"));
        verb.at_now(call).await.map(drop)
    })
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:recover_room", |call| async {
        let verb = Verb::new(call, PART, "recover_room").on(argument("lease"));
        let Some(done) = verb.at_now(call).await? else {
            return Ok(Value::Null);
        };
        let list = |name: &str| made("builtins:list", &[inside(&done, name)]);
        Ok(json!({"queued": list("queued"), "indeterminate": list("indeterminate")}))
    })
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:get_task", |call| async {
        Verb::new(call, PART, "get_task").on(argument("identity")).run().await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:list_tasks",
        |call, room_id: Value, status: Value| async {
            let room = id(&room_id, "room_id")?;
            if !status.is_null() {
                known_statuses(call, std::slice::from_ref(&status)).await?;
            }
            let verb = Verb::new(call, PART, "list_tasks").with("room_id", room);
            let rows = verb.with("status", status).run().await?;
            Ok(made("builtins:list", &[rows]))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:room_task_summary",
        |call, room_id: Value| async {
            let room = id(&room_id, "room_id")?;
            let near = Live::argument(call, "store");
            let statuses = argument("statuses");
            let statuses: Tuple<Vec<Value>> = near.function("builtins:tuple", [statuses]).await?;
            known_statuses(call, &statuses.items).await?;
            let verb = Verb::new(call, PART, "room_task_summary").with("room_id", room);
            let done = verb.with("statuses", json!(statuses)).run().await?;
            let part = |index: usize| made("operator:getitem", &(&done, index));
            let counts = made("builtins:dict", &[part(0)]);
            let tasks = made("builtins:list", &[part(1)]);
            Ok(Tuple {
                items: (counts, tasks),
            })
        }
    )
    .keeps(&["store", "statuses"]),
    flow!(
        "gateway.hosted_room_driver:room_change_rows",
        |call, statuses: Value| async {
            let verb = Verb::new(call, PART, "room_change_rows");
            let rows = verb.with("statuses", statuses).run().await?;
            Ok(made("builtins:dict", &[rows]))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_driver:prune_published_terminal_tasks",
        |call, room_id: Value, retention_seconds: Value, retain: Value| async {
            let room = id(&room_id, "room_id")?;
            let now = timestamp(call).await?;
            if number(&retention_seconds).is_none_or(|seconds| seconds <= 0.0) {
                return Err(CHECK.fail("retention_seconds must be positive"));
            }
            CHECK.number(&retain, "retain must be a non-negative integer", 0, None)?;
            let verb = Verb::new(call, PART, "prune_published_terminal_tasks")
                .with("room_id", room)
                .with("now", now)
                .with("retention_seconds", retention_seconds)
                .with("retain", retain);
            verb.run().await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_room_driver:get_task_for_turn", |call| async {
        let verb = Verb::new(call, PART, "get_task_for_turn");
        verb.on(argument("identity")).run().await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.__init__",
        |call, placement: Value, max_active_events: Value| async {
            let most = max_active_events.as_i64().filter(|most| *most >= 1);
            if most.is_none() {
                let text = "max_active_events must be a positive integer";
                return Err(HermesError::new("builtins:ValueError", text));
            }
            let point = Live::argument(call, "self");
            let rows = [
                ("store", argument("store")),
                ("placement", placement),
                ("max_active_events", max_active_events),
            ];
            crate::gateway::turn::tools::set_all(&point, &rows).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.sync",
        |call, room_id: Value, latest_seq: Value| async {
            let point = Live::argument(call, "self");
            let named = json!({"room_id": room_id, "latest_seq": latest_seq});
            let snapshot = point.part_of_named("snapshot", (), named).await?;
            snapshot.field::<Value>("through_seq").await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.snapshot",
        |call, room_id: Value, latest_seq: Value| async {
            let verb = checkpoint(call, "snapshot").with("room_id", room_id);
            verb.with("latest_seq", latest_seq).run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.publication_exists",
        |call, room_id: Value, task_id: Value, status: Value, execution_generation: Value| async {
            let verb = checkpoint(call, "publication_exists")
                .with("room_id", room_id)
                .with("task_id", task_id)
                .with("status", status)
                .with("execution_generation", execution_generation);
            verb.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.events_for_task",
        |call, room_id: Value, source_event_seq: Value, task_id: Value| async {
            let verb = checkpoint(call, "events_for_task")
                .with("room_id", room_id)
                .with("source_event_seq", source_event_seq)
                .with("input_context", argument("input_context"))
                .with("task_id", task_id);
            Ok(made("builtins:list", &[verb.run().await?]))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_policy_checkpoint:HostedRoomPolicyCheckpoint.compact_completed",
        |call, room_id: Value| async {
            let verb = checkpoint(call, "compact_completed").with("room_id", room_id);
            verb.run().await.map(drop)
        }
    )
    .keeps(KEPT),
];

/// A call of the storage for the state of the talk in a room.
fn checkpoint<'a>(call: &'a Call, name: &str) -> Verb<'a> {
    let point = Live::argument(call, "self");
    let (placement, most) = (
        inside(&point, "placement"),
        inside(&point, "max_active_events"),
    );
    let path = format!("store.hosted_room_policy.{name}");
    Verb::of(point, placement, path).with("max_active_events", most)
}

/// A call about one turn, with the lease of the room.
fn on_task<'a>(call: &'a Call, name: &str) -> Verb<'a> {
    Verb::new(call, PART, name)
        .on(argument("identity"))
        .on(argument("lease"))
}

impl<'a> Verb<'a> {
    /// The call at the time of the clock.
    async fn at_now(self, call: &'a Call) -> Done<Option<Live<'a>>> {
        let now = timestamp(call).await?;
        self.with("now", now).run().await
    }
}

fn id(value: &Value, label: &str) -> Done<String> {
    CHECK.name(value, label, MOST_IN_ID)
}

/// The time of the clock.
async fn timestamp(call: &Call) -> Done<f64> {
    let Some(clock) = Live::optional(call, "clock") else {
        return Err(CHECK.fail("clock must be callable"));
    };
    let now = except(finite(&clock, "clock must return a finite number", false).await)?;
    if now.is_err()
        && !clock
            .function::<bool>("builtins:callable", [&clock])
            .await?
    {
        return Err(CHECK.fail("clock must be callable"));
    }
    now
}

/// The number that a function gives.
async fn finite(compute: &Live<'_>, message: &str, is_positive: bool) -> Done<f64> {
    let value = async {
        let value: Value = compute.call("", ()).await?;
        match value {
            Value::Number(value) => Ok(value.as_f64().unwrap_or(f64::INFINITY)),
            value => {
                let value = compute.function::<Value>("builtins:float", [value]).await?;
                Ok(value.as_f64().unwrap_or(f64::NAN))
            }
        }
    };
    match value.await {
        Err(error) => {
            let classes = [
                "builtins:TypeError",
                "builtins:ValueError",
                "builtins:OverflowError",
            ];
            Err(if is_a(compute, &error, &classes).await? {
                CHECK.fail(message).because(&error)
            } else {
                error
            })
        }
        Ok(value) => is_finite(value, message, is_positive),
    }
}

fn is_finite(value: f64, message: &str, is_positive: bool) -> Done<f64> {
    if !value.is_finite() || (is_positive && value <= 0.0) {
        return Err(CHECK.fail(message));
    }
    Ok(value)
}

/// The time of now, and the seconds that a lease holds.
async fn window(call: &Call, seconds: &Value) -> Done<(f64, f64)> {
    let message = "ttl_seconds must be a finite positive number";
    let seconds = is_finite(number(seconds).unwrap_or(f64::NAN), message, true)?;
    let now = timestamp(call).await?;
    if !(now + seconds).is_finite() {
        return Err(CHECK.fail("lease expiry must be finite"));
    }
    Ok((now, seconds))
}

/// The messages that a turn reads, by their numbers in the log.
pub(super) fn task_input(value: &Value) -> Done<Dictionary> {
    let fail = |text: &str| Err(HermesError::new("builtins:ValueError", text));
    let given = Dictionary::of(value)
        .filter(|given| given.0.len() == 2 && given.has("watermark") && given.has("event_seqs"));
    let Some(given) = given else {
        return fail("invalid task input context");
    };
    let Some(watermark) = given.value("watermark").as_i64().filter(|seen| *seen >= 0) else {
        return fail("invalid task input watermark");
    };
    let numbers = given.value("event_seqs");
    let numbers = numbers.as_array();
    let Some(numbers) = numbers.filter(|all| (1..=MOST_INPUTS).contains(&all.len())) else {
        return fail("task input context exceeded its bound");
    };
    let mut last = watermark;
    for number in numbers {
        let Some(number) = number.as_i64().filter(|number| *number > last) else {
            return fail("task input sequences must be increasing after the watermark");
        };
        last = number;
    }
    let mut input = Dictionary::default();
    input.put("watermark", watermark);
    input.put("event_seqs", numbers.clone());
    Ok(input)
}

/// The files of a turn, each with the message that it came with.
pub(super) fn task_files(value: &Value) -> Done<Vec<Dictionary>> {
    let Some(files) = value.as_array().filter(|files| !files.is_empty()) else {
        return Err(CHECK.fail("attachments must be a non-empty list"));
    };
    let files: Option<Vec<_>> = files
        .iter()
        .map(|file| Dictionary::of(file).filter(|file| file.has("event_id")))
        .collect();
    let Some(mut files) = files else {
        return Err(CHECK.fail("task attachment requires event_id"));
    };
    let events: Vec<_> = files
        .iter_mut()
        .map(|file| id(&file.take("event_id"), "attachment event_id"))
        .collect::<Done<_>>()?;
    let mut files =
        files::of_task(&json!(files)).map_err(|error| CHECK.fail(error.text()).because(&error))?;
    for (file, event) in files.iter_mut().zip(events) {
        file.put("event_id", event);
    }
    Ok(files)
}

/// What a turn of a member needs, with checked values.
fn payload(value: &Value) -> Done<Dictionary> {
    let Some(given) = Dictionary::of(value).filter(|_| is_dictionary(value)) else {
        return Err(CHECK.fail("payload must be an object"));
    };
    let unknown = strange_fields(&given, &[&REQUIRED[..], &OPTIONAL[..]].concat());
    if !unknown.is_empty() {
        return Err(CHECK.fail(format!("unknown payload fields: {}", unknown.join(", "))));
    }
    let mut missing: Vec<_> = REQUIRED
        .into_iter()
        .filter(|name| !given.has(name))
        .collect();
    if !missing.is_empty() {
        missing.sort_unstable();
        return Err(CHECK.fail(format!("missing payload fields: {}", missing.join(", "))));
    }
    let mut payload = Dictionary::default();
    let profile = id(&given.value("target_profile"), "target_profile")?;
    payload.put("target_profile", profile);
    let prompt = given.value("prompt");
    payload.put(
        "prompt",
        CHECK.text(&prompt, "prompt", PROMPT_BYTES, false)?,
    );
    let message = "source_event_seq must be a positive integer";
    let source = CHECK.number(&given.value("source_event_seq"), message, 1, None)?;
    payload.put("source_event_seq", source);
    if let Some(input) = given.named("input_context") {
        let input = task_input(input);
        payload.put(
            "input_context",
            input.map_err(|error| CHECK.fail(error.text()).because(&error))?,
        );
    }
    if let Some(member) = given.named("target_member_id") {
        payload.put("target_member_id", id(member, "target_member_id")?);
    }
    if let Some(files) = given.named("attachments") {
        payload.put("attachments", json!(task_files(files)?));
    }
    if let Some(routing) = given.named("lead_routing") {
        // Only a turn in which the lead gives the message to others has this key.
        if *routing != true {
            return Err(CHECK.fail("lead_routing must be true when present"));
        }
        payload.put("lead_routing", true);
    }
    Ok(payload)
}

async fn same_room(call: &Call) -> Done<()> {
    let near = Live::argument(call, "identity");
    one_room(&near, [argument("lease"), argument("identity")]).await
}

/// Both things must be of one room.
async fn one_room(near: &Live<'_>, things: [Value; 2]) -> Done<()> {
    let get = made("operator:attrgetter", &["room_id"]);
    let rooms = made("builtins:map", &(get, things));
    let rooms: Vec<Value> = near.function("builtins:list", [rooms]).await?;
    if rooms.windows(2).any(|pair| pair[0] != pair[1]) {
        return Err(CHECK.fail("lease and task belong to different rooms"));
    }
    Ok(())
}

/// Python counts `True` as 1 here.
fn whole(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_bool().map(i64::from))
}

fn cancel_number(value: &Value) -> Done<()> {
    let is_right = whole(value).is_some_and(|value| value >= 0);
    let error = || CHECK.fail("expected_cancel_generation must be non-negative");
    is_right.then_some(()).ok_or_else(error)
}

/// The attempt of a turn that the caller means.
struct Numbers {
    execution: Value,
    cancel: Value,
}

impl Numbers {
    fn new(execution: Value, cancel: Value) -> Self {
        Self { execution, cancel }
    }

    async fn check(&self, call: &Call) -> Done<()> {
        same_room(call).await?;
        if whole(&self.execution).is_none_or(|number| number < 1) {
            let text = "expected_execution_generation must be a positive integer";
            return Err(CHECK.fail(text));
        }
        cancel_number(&self.cancel)
    }

    fn on(self, verb: Verb<'_>) -> Verb<'_> {
        verb.with("expected_execution_generation", self.execution)
            .with("expected_cancel_generation", self.cancel)
    }

    /// A turn that nobody can see any more. The other work of the room goes on.
    /// `gateway.hosted_room_driver:_defer` of Hermes.
    async fn defer<'a>(self, call: &'a Call, name: &str, reason: &Value) -> Done<Option<Live<'a>>> {
        self.check(call).await?;
        let reason = id(reason, "defer_reason")?;
        let verb = self.on(on_task(call, name)).with("reason", reason);
        verb.at_now(call).await
    }
}

fn end_id(value: &Value, status: &Value) -> Done<String> {
    let id = id(value, "settlement_id")?;
    if status != "settled" && status != "failed" {
        return Err(CHECK.fail("status must be 'settled' or 'failed'"));
    }
    Ok(id)
}

/// The end of a turn.
struct End {
    id: Value,
    status: Value,
    result: Value,
}

impl End {
    fn new(id: Value, status: Value, result: Value) -> Self {
        Self { id, status, result }
    }

    /// The id of the end, when all of its values are right.
    async fn check(&self, call: &Call) -> Done<String> {
        let id = end_id(&self.id, &self.status)?;
        let near = Live::name(call, "json:dumps");
        let given = Given {
            value: &self.result,
            object: argument("result"),
        };
        CHECK
            .json(&near, given, "result", RESULT_BYTES, true)
            .await?;
        Ok(id)
    }

    fn on(self, verb: Verb<'_>, id: String) -> Verb<'_> {
        verb.with("settlement_id", id)
            .with("status", self.status)
            .with("result", argument("result"))
    }
}

async fn cancel<'a>(
    call: &'a Call,
    name: &str,
    id: String,
    generation: Value,
) -> Done<Option<Live<'a>>> {
    let verb = Verb::new(call, PART, name).on(argument("identity"));
    let verb = verb.with("cancel_id", id);
    verb.with("expected_cancel_generation", generation)
        .at_now(call)
        .await
}

async fn known_statuses(call: &Call, statuses: &[Value]) -> Done<()> {
    let near = Live::name(call, STATUSES);
    let known: Items<Value> = near.function("builtins:list", [&near]).await?;
    if statuses.iter().any(|status| !known.0.contains(status)) {
        return Err(CHECK.fail("invalid task status"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_reads_new_messages_only() {
        let input = task_input(&json!({"watermark": 3, "event_seqs": [4, 7]})).unwrap();
        assert_eq!(json!(input), json!({"watermark": 3, "event_seqs": [4, 7]}));
        let text = |value: Value| task_input(&value).unwrap_err().text();
        let order = "task input sequences must be increasing after the watermark";
        assert_eq!(text(json!({"watermark": 3, "event_seqs": [3]})), order);
        assert_eq!(text(json!({"watermark": 3, "event_seqs": [5, 5]})), order);
        let bound = "task input context exceeded its bound";
        assert_eq!(text(json!({"watermark": 3, "event_seqs": []})), bound);
        assert_eq!(
            text(json!({"watermark": true, "event_seqs": [4]})),
            "invalid task input watermark"
        );
        assert_eq!(text(json!({"watermark": 3})), "invalid task input context");
    }

    #[test]
    fn a_payload_has_known_keys() {
        let text = |value: Value| payload(&value).unwrap_err().text();
        assert_eq!(text(json!([])), "payload must be an object");
        assert_eq!(
            text(json!({"x": 1, "b": 2})),
            "unknown payload fields: b, x"
        );
        assert_eq!(
            text(json!({"prompt": "a"})),
            "missing payload fields: source_event_seq, target_profile"
        );
        let right = json!({"target_profile": "ops", "prompt": " a ", "source_event_seq": 2});
        assert_eq!(json!(payload(&right).unwrap()), right);
        let mut wrong = right;
        wrong["lead_routing"] = json!(false);
        assert_eq!(text(wrong), "lead_routing must be true when present");
    }

    #[test]
    fn true_is_the_number_one_for_an_attempt() {
        assert_eq!(whole(&json!(true)), Some(1));
        cancel_number(&json!(false)).unwrap();
        cancel_number(&json!(-1)).unwrap_err();
        cancel_number(&json!(1.0)).unwrap_err();
    }
}
