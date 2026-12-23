//! The stored list of the questions of each chat. After a restart of the gateway it says which questions are still
//! open. The store keeps how an answer came, and never the answer itself.
//!
//! - A question takes one answer, and only from the turn that asked.
//! - Nobody can allow a command that an earlier gateway asked for.
//! - A question of an earlier gateway comes back while nobody knows how its turn ended, and while it still has time.

use serde_json::{Map, Value, json};
use tokio::sync::Mutex;

use super::super::{
    loose::Items,
    step::{Step, new, refusal},
};
use crate::gateway::{
    python::{NoValue, json_dumps_compact, parse, sorted},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Member, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_ledger:_decode", |call| {
        decode(&call.get("raw")?).map(|records| json!(records))
    }),
    function!("gateway.session_prompt_ledger:_bounded", |call| {
        Ok(json!(newest(call.get("records")?)))
    }),
    function!("gateway.session_prompt_ledger:_find", |call| {
        let records: Vec<Record> = call.get("records")?;
        let id: Value = call.get("prompt_id")?;
        let found = records.into_iter().find(|record| record["prompt_id"] == id);
        Ok(json!(found))
    }),
    function!("gateway.session_prompt_ledger:record_open", |call| {
        let mut record = Record::new();
        for (field, name) in [
            ("kind", "kind"),
            ("prompt_id", "prompt_id"),
            ("session_id", "session_id"),
            ("execution_generation", "generation"),
            ("owner_epoch", "epoch"),
        ] {
            record.insert(field.to_owned(), call.get(name)?);
        }
        let choices: Option<Items<Value>> = call.get("choices")?;
        let choices = choices.map_or_else(Vec::new, Items::into_vec);
        record.insert("choices".to_owned(), choices.into());
        for name in ["created_at", "deadline_at"] {
            record.insert(name.to_owned(), call.get(name)?);
        }
        record.insert("state".to_owned(), OPEN.into());
        for name in ["question", "multi_select"] {
            let value: Value = call.get(name)?;
            if !value.is_null() {
                record.insert(name.to_owned(), value);
            }
        }
        List::of(&call)?.open(record).await
    }),
    function!("gateway.session_prompt_ledger:settle", |call| {
        let (id, state): (Value, String) = (call.get("prompt_id")?, call.get("state")?);
        List::of(&call)?.settle(&id, &state).await
    }),
    function!(CHECK, |call| {
        let (id, asked) = (call.get("prompt_id")?, Asked::of(&call)?);
        List::of(&call)?
            .check(&id, &asked)
            .await
            .map(|()| Value::Null)
    }),
    function!(TAKEN, |call| {
        let (id, now): (Value, Value) = (call.get("prompt_id")?, call.get("now")?);
        List::of(&call)?.take(&id, &now).await.map(|()| Value::Null)
    }),
    function!("gateway.session_prompt_ledger:answer", |call| {
        let given = Given {
            asked: Asked::of(&call)?,
            person: call.get("principal")?,
            lost: call.get::<Items<Value>>("lost_generations")?.into_vec(),
            is_skipped: is_true(&call.get("skipped")?),
        };
        let id = call.get("prompt_id")?;
        let answered = List::of(&call)?.answer(&id, &given).await;
        answered.map(|items| json!(Tuple { items }))
    }),
    function!(RELEASE, |call| {
        let (id, person): (Value, Value) = (call.get("prompt_id")?, call.get("principal")?);
        let opened = List::of(&call)?.open_again(&id, &person).await;
        opened.map(|()| Value::Null)
    }),
    function!("gateway.session_prompt_ledger:reconcile_at_boot", |call| {
        let store = Live::argument(&call, "state_meta");
        end_old(&store, &call.get("epoch")?, &call.get("now")?).await
    }),
    function!("gateway.session_prompt_ledger:restorable", |call| {
        let lost = call.get::<Items<Value>>("lost_generations")?.into_vec();
        let epoch = call.get("epoch")?;
        let open = List::of(&call)?
            .of_earlier(&epoch, call.get("now")?, &lost)
            .await;
        open.map(|items| json!(Tuple { items }))
    }),
];

pub(super) const CHECK: &str = "gateway.session_prompt_ledger:check_live_answer";
pub(super) const TAKEN: &str = "gateway.session_prompt_ledger:record_live_answer";
pub(super) const RELEASE: &str = "gateway.session_prompt_ledger:release";

const PREFIX: &str = "gateway.prompts.v1.";
pub(super) const OPEN: &str = "open";
const ANSWERED: &str = "answered";
const SETTLED: &str = "settled";
const EXPIRED: &str = "expired";
const INVALID: &str = "invalidated";
/// How an answer came: to the turn that waits, or as a new message after a restart.
const LIVE: &str = "live";
pub(super) const RESTORED: &str = "restored";
/// So many old questions stay, to know a second answer. An open question always stays.
const KEPT: usize = 16;
const TRIES: usize = 8;

/// One writer at a time in this gateway.
static WRITER: Mutex<()> = Mutex::const_new(());

pub(super) type Record = Map<String, Value>;

fn decode(raw: &Value) -> Step<Vec<Record>> {
    let Some(raw) = raw.as_str() else {
        return Ok(Vec::new());
    };
    let records = match parse(raw) {
        Ok(Value::Array(records)) => records,
        // A new list must not take the place of one that only Python can read.
        Err(NoValue::OnlyPython) => {
            let why = "Rust cannot read the prompt records";
            return Err(HermesError::new("builtins:ValueError", why));
        }
        _ => return Ok(Vec::new()),
    };
    let known = |record| match record {
        Value::Object(record) if record.get("prompt_id").is_some_and(Value::is_string) => {
            Some(record)
        }
        _ => None,
    };
    Ok(records.into_iter().filter_map(known).collect())
}

/// All open questions, and the newest of the others.
fn newest(mut records: Vec<Record>) -> Vec<Record> {
    let is_old = |record: &Record| record.get("state").is_none_or(|state| state != OPEN);
    let mut extra = records.iter().filter(|record| is_old(record)).count();
    extra = extra.saturating_sub(KEPT);
    records.retain(|record| {
        let goes = extra > 0 && is_old(record);
        extra -= usize::from(goes);
        !goes
    });
    records
}

fn set<const N: usize>(record: &mut Record, fields: [(&str, Value); N]) {
    for (name, value) in fields {
        record.insert(name.to_owned(), value);
    }
}

/// Whether the question has no time any more.
fn is_late(record: &Record, now: &Value) -> bool {
    match record.get("deadline_at") {
        None | Some(Value::Null) => false,
        Some(end) => now.as_f64() >= end.as_f64(),
    }
}

/// Which question somebody answers, and when.
pub(super) struct Asked {
    pub(super) kind: Value,
    pub(super) turn: Value,
    pub(super) epoch: Value,
    pub(super) now: Value,
}

impl Asked {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            kind: call.get("kind")?,
            turn: call.get("generation")?,
            epoch: call.get("epoch")?,
            now: call.get("now")?,
        })
    }

    /// The state that an answer gives the question. `None` means that it had its answer before.
    fn verdict(&self, record: &Record) -> Step<Option<&'static str>> {
        let is_other = |name: &str, value: &Value| {
            let known = record.get(name).filter(|known| !known.is_null());
            known.is_some_and(|known| known != value)
        };
        let of = |name: &str| record.get(name).unwrap_or(&Value::Null);
        if is_other("kind", &self.kind) {
            return Err(refusal("invalid_params").with("field", "kind"));
        }
        if is_other("execution_generation", &self.turn) {
            return Err(stale("execution_generation"));
        }
        let state = &record["state"];
        let is_open = state == OPEN;
        let is_of_ended = is_open && self.kind == "approval" && *of("owner_epoch") != self.epoch;
        Ok(if state == INVALID || is_of_ended {
            Some(INVALID)
        } else if state == EXPIRED || (is_open && is_late(record, &self.now)) {
            Some(EXPIRED)
        } else if is_open {
            Some(ANSWERED)
        } else if state == SETTLED && is_other("owner_epoch", &self.epoch) {
            return Err(stale("prompt_id"));
        } else {
            None
        })
    }
}

fn stale(field: &str) -> HermesError {
    refusal("stale_generation").with("field", field)
}

/// The refusal for a question that does not take answers any more.
fn check_verdict(verdict: &str, id: &Value) -> Step<()> {
    match verdict {
        INVALID => Err(refused_by_restart(id)),
        EXPIRED => {
            let why = "the prompt expired before this answer";
            Err(stale("deadline_at").with("detail", why))
        }
        _ => Ok(()),
    }
}

fn refused_by_restart(id: &Value) -> HermesError {
    let class = "persistence.core.errors:StaleFenceKind".to_owned();
    let value = "stale_epoch";
    let error = HermesError::new("persistence.core.errors:FenceStale", value);
    let error = error
        .with("reason", value)
        .with("kind", json!(Member { class, value }));
    let error = error.with("entity", "prompt").with("entity_id", id.clone());
    error.with("field", Value::Null).with("detail", Value::Null)
}

pub(super) struct Given {
    pub(super) asked: Asked,
    pub(super) person: Value,
    /// The turns whose end nobody knows.
    pub(super) lost: Vec<Value>,
    pub(super) is_skipped: bool,
}

/// The questions of one chat.
pub(super) struct List<'a> {
    store: Live<'a>,
    chat: Value,
}

impl<'a> List<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        Some(Self {
            store: Live::argument(call, "state_meta"),
            chat: call.get("session_id")?,
        })
    }

    pub(super) fn new(store: Live<'a>, chat: Value) -> Self {
        Self { store, chat }
    }

    fn key(&self) -> Step<String> {
        let id = self.chat.as_str().filter(|id| !id.is_empty());
        let id = id.ok_or_else(|| HermesError::new("builtins:ValueError", "session_id"))?;
        Ok(format!("{PREFIX}{id}"))
    }

    async fn records(&self) -> Step<Vec<Record>> {
        decode(&self.store.call("get", [self.key()?]).await?)
    }

    /// Changes the list in one step. When another program wrote first, it starts again. `None` as the new list writes
    /// nothing.
    async fn change<T>(
        &self,
        mut change: impl FnMut(Vec<Record>) -> Step<(Option<Vec<Record>>, T)> + Send,
    ) -> Step<T> {
        let key = self.key()?;
        let _one = WRITER.lock().await;
        for _ in 0..TRIES {
            let raw: Value = self.store.call("get", [&key]).await?;
            let (records, result) = change(decode(&raw)?)?;
            let Some(records) = records else {
                return Ok(result);
            };
            let text = json_dumps_compact(&sorted(json!(newest(records))));
            let text =
                text.map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
            if raw.is_null() {
                self.store.call::<Value>("set", (&key, text)).await?;
                return Ok(result);
            }
            if is_true(&self.store.call("replace", (&key, raw, text)).await?) {
                return Ok(result);
            }
        }
        let error = refusal("storage_unavailable").with("field", "prompt_ledger");
        Err(error.with("detail", "the prompt record kept changing"))
    }

    /// Changes one question. `None` as the state of the question means that it is not in the list.
    async fn change_one<T: Send>(
        &self,
        id: &Value,
        mut change: impl FnMut(Option<&mut Record>) -> Step<(Next, T)> + Send,
    ) -> Step<T> {
        self.change(|mut records| {
            let found = records.iter_mut().find(|record| record["prompt_id"] == *id);
            let (next, result) = change(found)?;
            let records = match next {
                Next::Same => None,
                Next::Write => Some(records),
                Next::Add(record) => {
                    records.push(record);
                    Some(records)
                }
            };
            Ok((records, result))
        })
        .await
    }

    /// Adds a question. One with an answer stays as it is: the answer can come before this.
    pub(super) async fn open(&self, record: Record) -> Step<bool> {
        let id = record["prompt_id"].clone();
        let add = |found: Option<&mut Record>| {
            Ok(match found {
                Some(_) => (Next::Same, false),
                None => (Next::Add(record.clone()), true),
            })
        };
        self.change_one(&id, add).await
    }

    /// A question that nobody can open any more.
    fn ended(&self, id: &Value, state: &str) -> Next {
        let mut record = Record::new();
        let chat = self.chat.clone();
        let fields = [
            ("prompt_id", id.clone()),
            ("session_id", chat),
            ("state", state.into()),
        ];
        set(&mut record, fields);
        Next::Add(record)
    }

    /// The turn does not wait for the question any more.
    pub(super) async fn end(&self, id: &Value) -> Step<bool> {
        self.settle(id, SETTLED).await
    }

    async fn settle(&self, id: &Value, state: &str) -> Step<bool> {
        let end = |found: Option<&mut Record>| {
            Ok(match found {
                None => (self.ended(id, state), false),
                Some(record) if record["state"] == OPEN => {
                    set(record, [("state", state.into())]);
                    (Next::Write, true)
                }
                Some(_) => (Next::Same, false),
            })
        };
        self.change_one(id, end).await
    }

    /// Whether the turn that waits can take an answer.
    async fn check(&self, id: &Value, asked: &Asked) -> Step<()> {
        let records = self.records().await?;
        let found = records.iter().find(|record| record["prompt_id"] == *id);
        let verdict = found.map(|record| asked.verdict(record)).transpose()?;
        check_verdict(verdict.flatten().unwrap_or(ANSWERED), id)
    }

    /// The turn took an answer.
    async fn take(&self, id: &Value, now: &Value) -> Step<()> {
        let end = |found: Option<&mut Record>| {
            let next = match found {
                None => self.ended(id, SETTLED),
                Some(record) if record["state"] == OPEN => {
                    let how = [
                        ("state", ANSWERED.into()),
                        ("settled_at", now.clone()),
                        ("delivery", LIVE.into()),
                    ];
                    set(record, how);
                    Next::Write
                }
                Some(_) => Next::Same,
            };
            Ok((next, ()))
        };
        self.change_one(id, end).await
    }

    /// Takes an answer for a question that no turn waits for: what became of it, and the question.
    pub(super) async fn answer(
        &self,
        id: &Value,
        given: &Given,
    ) -> Step<(&'static str, Option<Record>)> {
        let asked = &given.asked;
        let answer = |found: Option<&mut Record>| {
            let Some(record) = found else {
                return Ok((Next::Same, ("untracked", None)));
            };
            let Some(verdict) = asked.verdict(record)? else {
                return Ok((Next::Same, ("already_resolved", Some(record.clone()))));
            };
            if verdict != ANSWERED {
                if record["state"] == verdict {
                    return Ok((Next::Same, (verdict, Some(record.clone()))));
                }
                let ends = [("state", verdict.into()), ("settled_at", asked.now.clone())];
                set(record, ends);
                return Ok((Next::Write, (verdict, Some(record.clone()))));
            }
            if record.get("owner_epoch") == Some(&asked.epoch) {
                // A turn of this gateway waits for it, so the answer goes there.
                return Ok((Next::Same, ("untracked", Some(record.clone()))));
            }
            if !given.lost.contains(&record["execution_generation"]) {
                let error = stale("execution_generation");
                return Err(error.with("detail", "the turn that asked was resolved"));
            }
            let taken = [
                ("state", ANSWERED.into()),
                ("settled_at", asked.now.clone()),
                ("delivery", RESTORED.into()),
                ("principal_id", given.person.clone()),
            ];
            set(record, taken);
            if given.is_skipped {
                set(record, [("skipped", true.into())]);
            }
            Ok((Next::Write, ("accepted", Some(record.clone()))))
        };
        let (verdict, record) = self.change_one(id, answer).await?;
        check_verdict(verdict, id)?;
        Ok((verdict, record))
    }

    /// The answer of this person did not become a message, so the question is open again.
    async fn open_again(&self, id: &Value, person: &Value) -> Step<()> {
        let open = |found: Option<&mut Record>| {
            let is = |record: &Record, name: &str, value: &Value| record.get(name) == Some(value);
            let found = found.filter(|record| {
                record["state"] == ANSWERED
                    && is(record, "delivery", &RESTORED.into())
                    && is(record, "principal_id", person)
            });
            let Some(record) = found else {
                return Ok((Next::Same, ()));
            };
            for name in ["settled_at", "delivery", "principal_id", "skipped"] {
                record.shift_remove(name);
            }
            set(record, [("state", OPEN.into())]);
            Ok((Next::Write, ()))
        };
        self.change_one(id, open).await
    }

    /// The open questions of an earlier gateway, with the time that they still have.
    pub(super) async fn of_earlier(
        &self,
        epoch: &Value,
        now: Value,
        lost: &[Value],
    ) -> Step<Vec<Value>> {
        let of = |record: &Record, name: &str| record.get(name).cloned().unwrap_or_default();
        let records = self.records().await?;
        let open = records.iter().filter(|record| {
            record["state"] == OPEN
                && of(record, "kind") == "clarify"
                && of(record, "owner_epoch") != *epoch
                && lost.contains(&of(record, "execution_generation"))
                && !is_late(record, &now)
        });
        let view = |record| {
            let end = of(record, "deadline_at");
            let left = match (end.as_f64(), now.as_f64()) {
                (Some(end), Some(now)) => json!((end - now).max(0.0)),
                _ => Value::Null,
            };
            json!({
                "kind": "clarify", "prompt_id": of(record, "prompt_id"),
                "execution_generation": of(record, "execution_generation"),
                "question": record.get("question").cloned().unwrap_or_else(|| "".into()),
                "choices": record.get("choices").cloned().unwrap_or_else(|| json!([])),
                "multi_select": is_true(&of(record, "multi_select")),
                "created_at": of(record, "created_at"), "deadline_at": end, "remaining_s": left,
                "restored": true,
            })
        };
        Ok(open.map(view).collect())
    }
}

/// What becomes of the list.
enum Next {
    Same,
    Write,
    Add(Record),
}

/// The start of the gateway: nobody can allow a command of the earlier one any more, and a question without time ends.
/// It gives the number of the changed lists.
pub(super) async fn end_old(store: &Live<'_>, epoch: &Value, now: &Value) -> Step<usize> {
    let entries = store.part_of("list_prefix", [PREFIX]).await?;
    let get = new("operator:attrgetter", ["key"], json!({}));
    let keys = new("builtins:map", (get, entries), json!({}));
    let keys: Vec<String> = store.function("builtins:list", [keys]).await?;
    let mut count = 0;
    // The store also finds a key with other large and small letters.
    for chat in keys.iter().filter_map(|key| key.strip_prefix(PREFIX)) {
        if chat.is_empty() {
            continue;
        }
        let list = List {
            store: store.clone(),
            chat: chat.into(),
        };
        let end = |mut records: Vec<Record>| {
            let mut is_new = false;
            for record in records.iter_mut().filter(|record| record["state"] == OPEN) {
                let of = |name: &str| record.get(name).unwrap_or(&Value::Null);
                let state = if of("kind") == "approval" && of("owner_epoch") != epoch {
                    INVALID
                } else if is_late(record, now) {
                    EXPIRED
                } else {
                    continue;
                };
                set(
                    record,
                    [("state", state.into()), ("settled_at", now.clone())],
                );
                is_new = true;
            }
            Ok((is_new.then_some(records), is_new))
        };
        count += usize::from(list.change(end).await?);
    }
    Ok(count)
}
