//! In-memory A2A jobs, pending gateway replies, subscriptions and peer limits.
//! The store is locked only for synchronous state changes.
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use tokio::sync::{oneshot, watch};

use super::{
    protocol::{self, Identity, Outcome, State, Wire, either, text},
    settings::Agent,
};
use crate::python::{as_integer, truth};

#[derive(Clone)]
pub(super) struct Scope {
    slug: String,
    tenant: String,
    pub owner: String,
}
impl Scope {
    pub(super) fn new(agent: &Agent, owner: &str) -> Self {
        Self {
            slug: agent.slug.clone(),
            tenant: agent.tenant.clone(),
            owner: owner.to_owned(),
        }
    }
    fn visible(&self, other: &Self) -> bool {
        self.owner == other.owner
            && (self.slug.is_empty() || self.slug == other.slug)
            && (self.tenant.is_empty() || self.tenant == other.tenant)
    }
}

struct Push {
    url: String,
    id: String,
}

struct Task {
    id: Identity,
    created: f64,
    stamp: String,
    scope: Scope,
    outcome: Outcome,
    push: Option<Push>,
    active: bool,
    reply: Option<oneshot::Sender<Outcome>>,
    subscribers: Option<watch::Sender<Outcome>>,
}
impl Task {
    fn config(&self, required: &str) -> Option<Value> {
        let push = self.push.as_ref()?;
        if !required.is_empty() && required != push.id {
            return None;
        }
        Some(
            json!({"configId":push.id,"taskId":self.id.task,"createdAt":self.stamp,"pushNotificationConfig":{"url":push.url}}),
        )
    }
    fn respond(&mut self, outcome: Outcome) -> bool {
        self.reply.take().is_some_and(|tx| tx.send(outcome).is_ok())
    }
}

pub(super) struct Subscription {
    pub id: Identity,
    pub current: Outcome,
    pub receiver: Option<watch::Receiver<Outcome>>,
}

#[derive(Default)]
pub(super) struct Store {
    pending: indexmap::IndexSet<String>,
    tasks: IndexMap<String, Task>,
    buckets: HashMap<String, VecDeque<f64>>,
    turns: HashMap<String, (i64, f64)>,
    inputs: IndexMap<String, ()>,
}

#[derive(Clone, Copy)]
pub(super) enum Query {
    Get,
    List,
    Cancel,
    CreatePush,
    GetPush,
    ListPush,
    DeletePush,
}

impl Store {
    pub(super) fn allowed(&mut self, identity: &str, now: f64, limit: usize) -> bool {
        let hits = self.buckets.entry(identity.to_owned()).or_default();
        while hits.front().is_some_and(|stamp| now - stamp > 60.0) {
            hits.pop_front();
        }
        if hits.len() >= limit {
            return false;
        }
        hits.push_back(now);
        true
    }
    pub(super) fn turn(&mut self, context: &str, now: f64) -> i64 {
        self.turns
            .retain(|_, (_, previous)| now - *previous <= 3600.0);
        let entry = self.turns.entry(context.to_owned()).or_insert((0, now));
        entry.0 += 1;
        entry.1 = now;
        entry.0
    }

    pub(super) fn remember(&mut self, input: &str) -> bool {
        let known = self.inputs.shift_remove(input).is_some();
        self.inputs.insert(input.to_owned(), ());
        if self.inputs.len() > 1000 {
            self.inputs.shift_remove_index(0);
        }
        known
    }
    pub(super) fn forget(&mut self, input: &str) {
        self.inputs.shift_remove(input);
    }

    pub(super) fn create(&mut self, id: &Identity, scope: Scope, wire: &Wire) {
        self.tasks.insert(
            id.task.clone(),
            Task {
                id: id.clone(),
                scope,
                created: wire.time(),
                stamp: wire.iso(),
                outcome: Outcome::new(State::Submitted, ""),
                active: false,
                reply: None,
                subscribers: None,
                push: None,
            },
        );
    }
    pub(super) fn activate(&mut self, id: &str, local: bool) -> Option<oneshot::Receiver<Outcome>> {
        let task = self.tasks.get_mut(id)?;
        task.active = true;
        if !local {
            return None;
        }
        let (sender, receiver) = oneshot::channel();
        self.pending.insert(id.to_owned());
        task.reply = Some(sender);
        if !task.outcome.state.terminal() {
            task.outcome.state = State::Working;
        }
        Some(receiver)
    }
    pub(super) fn release(&mut self, id: &str) {
        self.pending.shift_remove(id);
        if let Some(task) = self.tasks.get_mut(id) {
            task.reply = None;
            task.active = false;
        }
    }
    pub(super) fn reply(&mut self, id: &str, outcome: Outcome) {
        self.pending.shift_remove(id);
        if let Some(task) = self.tasks.get_mut(id) {
            task.respond(outcome);
        }
    }
    pub(super) fn oldest(&mut self, context: &str, reply: &str) -> bool {
        while let Some(index) = self.pending.iter().position(|id| {
            self.tasks
                .get(id)
                .is_some_and(|task| task.id.context == context)
        }) {
            if let Some(id) = self.pending.shift_remove_index(index)
                && let Some(task) = self.tasks.get_mut(&id)
                && task.respond(Outcome::new(State::Completed, reply))
            {
                return true;
            }
        }
        false
    }
    pub(super) fn shutdown(&mut self) {
        self.pending.clear();
        for task in self.tasks.values_mut() {
            if task.reply.is_some() {
                task.respond(Outcome::failed("[agent shutting down]"));
            }
            task.active = false;
        }
    }

    pub(super) fn expire(&mut self, now: f64, timeout: f64) -> Vec<String> {
        let stale = self
            .tasks
            .iter()
            .filter(|(_, t)| !t.active && !t.outcome.state.terminal() && now - t.created > timeout)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        stale
            .into_iter()
            .filter(|id| self.complete(id, Outcome::failed("[task orphaned — no reply produced]")))
            .collect()
    }

    pub(super) fn complete(&mut self, id: &str, outcome: Outcome) -> bool {
        let Some(task) = self.tasks.get_mut(id) else {
            return false;
        };
        if task.outcome.state.terminal() {
            return false;
        }
        if let Some(subscribers) = task.subscribers.take() {
            subscribers.send_replace(outcome.clone());
        }
        task.outcome = outcome;
        // The oldest 500 limit applies only to terminal tasks. A clarification
        // stays open to cancellation or an orphan sweep.
        if self.tasks.len() > 500 {
            let mut excess = self
                .tasks
                .values()
                .filter(|t| t.outcome.state.terminal())
                .count()
                .saturating_sub(500);
            if excess > 0 {
                self.tasks.retain(|_, t| {
                    if excess > 0 && t.outcome.state.terminal() {
                        excess -= 1;
                        false
                    } else {
                        true
                    }
                });
            }
        }
        true
    }

    pub(super) fn subscribe(&mut self, id: &str, scope: &Scope) -> Option<Subscription> {
        let task = self.tasks.get_mut(id).filter(|t| scope.visible(&t.scope))?;
        let receiver = (!task.outcome.state.terminal()).then(|| {
            task.subscribers
                .get_or_insert_with(|| watch::channel(task.outcome.clone()).0)
                .subscribe()
        });
        Some(Subscription {
            id: task.id.clone(),
            current: task.outcome.clone(),
            receiver,
        })
    }
    pub(super) fn inline(&mut self, id: &str, params: &Value, wire: &Wire) {
        let cfg = &params["configuration"]["taskPushNotificationConfig"];
        let url = either(&cfg["url"], &cfg["pushNotificationConfig"]["url"]);
        if !url.is_empty()
            && let Some(task) = self.tasks.get_mut(id)
        {
            task.push = Some(Push {
                url,
                id: wire.config_id(),
            });
        }
    }
    pub(super) fn take_url(&mut self, id: &str) -> Option<String> {
        self.tasks.get_mut(id)?.push.take().map(|push| push.url)
    }

    fn list(&self, params: &Value, scope: &Scope, wire: &Wire) -> Value {
        let offset = usize::try_from(as_integer(&params["pageToken"]).unwrap_or(0)).unwrap_or(0);
        let raw = if truth(&params["pageSize"]) {
            as_integer(&params["pageSize"]).unwrap_or(50)
        } else {
            50
        };
        let size = usize::try_from(if raw == 0 { 50 } else { raw.clamp(1, 100) }).unwrap_or(1);
        let context = text(&params["contextId"]);
        let state = either(&params["status"], &params["state"]);
        let include = truth(&params["includeArtifacts"]);
        let mut page = Vec::new();
        let mut total = 0usize;
        for task in self.tasks.values().rev() {
            if !scope.visible(&task.scope)
                || (!context.is_empty() && task.id.context != context)
                || (!state.is_empty() && task.outcome.state.name() != state)
            {
                continue;
            }
            if total >= offset && page.len() < size {
                let mut value = wire.task(&task.id, &task.outcome);
                if !include && let Some(fields) = value.as_object_mut() {
                    fields.shift_remove("artifacts");
                }
                page.push(value);
            }
            total += 1;
        }
        let next = offset.saturating_add(size);
        let token = if next < total {
            next.to_string()
        } else {
            String::new()
        };
        json!({"tasks":page,"nextPageToken":token,"pageSize":raw.clamp(1,100),"totalSize":total})
    }

    pub(super) fn query(
        &mut self,
        op: Query,
        rpc: &Value,
        params: &Value,
        scope: &Scope,
        wire: &Wire,
    ) -> Value {
        let ok = |body| protocol::result(rpc, body);
        let missing =
            |id: &str| protocol::error(rpc, protocol::NOT_FOUND, &format!("task not found: {id}"));
        let mut id = text(&params["taskId"]);
        if id.is_empty() && matches!(op, Query::Get | Query::Cancel) {
            id = text(&params["id"]);
        }
        let mut target = self.tasks.get_mut(&id).filter(|t| scope.visible(&t.scope));
        match op {
            Query::List => ok(self.list(params, scope, wire)),
            Query::Get => target.map_or_else(|| missing(&id), |t| ok(wire.task(&t.id, &t.outcome))),
            Query::Cancel => {
                let Some(task) = target else {
                    return missing(&id);
                };
                let state = task.outcome.state;
                if state.terminal() {
                    return protocol::error(
                        rpc,
                        -32002,
                        &format!("task {id} already {}", state.name()),
                    );
                }
                let key = task.id.clone();
                self.complete(&id, Outcome::new(State::Canceled, ""));
                self.turns.remove(&key.context);
                self.reply(&id, Outcome::new(State::Canceled, ""));
                ok(wire.task(&key, &Outcome::new(State::Canceled, "")))
            }
            Query::CreatePush => {
                let config = if truth(&params["pushNotificationConfig"]) {
                    &params["pushNotificationConfig"]
                } else {
                    &params["config"]
                };
                let url = text(&config["url"]);
                if id.is_empty() || url.is_empty() {
                    return protocol::error(
                        rpc,
                        protocol::INVALID,
                        "taskId and pushNotificationConfig.url required",
                    );
                }
                let Some(task) = target else {
                    return missing(&id);
                };
                task.push = Some(Push {
                    id: wire.config_id(),
                    url,
                });
                task.config("").map_or_else(|| missing(&id), ok)
            }
            Query::GetPush | Query::ListPush | Query::DeletePush => {
                if id.is_empty() {
                    return protocol::error(rpc, protocol::INVALID, "taskId required");
                }
                if matches!(op, Query::ListPush) {
                    let configs = target
                        .and_then(|t| t.config(""))
                        .into_iter()
                        .collect::<Vec<_>>();
                    return ok(json!({"configs":configs,"nextPageToken":""}));
                }
                let required = either(&params["id"], &params["configId"]);
                let Some(cfg) = target.as_ref().and_then(|t| t.config(&required)) else {
                    return protocol::error(
                        rpc,
                        protocol::NOT_FOUND,
                        &format!("push config not found for task: {id}"),
                    );
                };
                if matches!(op, Query::DeletePush) {
                    if let Some(task) = target.take() {
                        task.push = None;
                    }
                    return ok(json!({"deleted":true}));
                }
                ok(cfg)
            }
        }
    }
}

#[cfg(test)]
#[test]
fn hermes_waiters_follow_activation_order() {
    let mut store = Store::default();
    for name in ["A", "B", "C"] {
        store.create(
            &Identity {
                task: name.into(),
                context: "shared".into(),
            },
            Scope {
                owner: String::new(),
                slug: String::new(),
                tenant: String::new(),
            },
            &Wire::default(),
        );
    }
    let _released = store.activate("C", true).unwrap();
    let mut b = store.activate("B", true).unwrap();
    let mut a = store.activate("A", true).unwrap();
    store.release("C");
    assert!(store.oldest("shared", "first"));
    assert_eq!(b.try_recv().unwrap().reply, "first");
    assert!(store.oldest("shared", "second"));
    assert_eq!(a.try_recv().unwrap().reply, "second");
    assert!(!store.oldest("shared", "late"));
}
