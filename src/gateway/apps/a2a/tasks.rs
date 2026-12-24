//! The tasks of other agents. The bot keeps them after their end, so that the other agent can ask for them.
//!
//! Each task has an owner. Another agent never learns that it is there.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::messages::{FAILED, SUBMITTED, is_terminal, new_config, now};
use crate::gateway::{
    commands::step::{Step, new},
    python::whole_number,
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Set, Tuple, is_true},
    },
};

/// This many tasks that ended stay.
const MOST_ENDED: usize = 500;

/// A method of the store.
macro_rules! store {
    ($name:literal, |$store:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.a2a.protocol:TaskStore.", $name),
            |call $(, $param: $type)*| async move {
                let $store = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.a2a.protocol:TaskStore.__init__",
        &[],
        |_| {
            let none = json!({});
            let answer = Answer::from(Value::Null)
                .changes("self._tasks", new("collections:OrderedDict", (), &none))
                .changes("self._watchers", none.clone());
            Some(answer.changes("self._lock", new("threading:Lock", (), none)))
        },
    ),
    plain!(
        "plugins.platforms.a2a.protocol:TaskStore._in_scope",
        &[],
        |call, rec: Map<String, Value>, agent_slug: Value, tenant: Value, owner: Value| {
            Scope {
                agent_slug,
                tenant,
                owner,
            }
            .has(&rec)
        }
    ),
    store!("_scoped", |store,
                       task_id: String,
                       agent_slug: Value,
                       tenant: Value,
                       owner: Value| async {
        let scope = Scope {
            agent_slug,
            tenant,
            owner,
        };
        Ok(scope.find(store, &task_id).await?.map(|(live, _)| live))
    }),
    store!("_push_rec", |store,
                         task_id: String,
                         config_id: String,
                         agent_slug: Value,
                         tenant: Value,
                         owner: Value| async {
        let scope = Scope {
            agent_slug,
            tenant,
            owner,
        };
        let found = scope.find_with_push(store, &task_id, &config_id).await?;
        Ok(found.map(|(live, _)| live))
    }),
    plain!(
        "plugins.platforms.a2a.protocol:TaskStore._push_config_view",
        &[],
        |call, rec: Map<String, Value>| config(&rec)
    ),
    store!("create", |store,
                      task_id: Value,
                      context_id: Value,
                      peer: Value,
                      agent_slug: Value,
                      tenant: Value,
                      input_id: Value,
                      owner: Value| async {
        let or_empty = |value: Value| if is_true(&value) { value } else { "".into() };
        let start: f64 = store.function("time:time", ()).await?;
        let task = json!({
            "task_id": task_id,
            "context_id": context_id,
            "peer": peer,
            "agent_slug": or_empty(agent_slug),
            "tenant": or_empty(tenant),
            "owner": or_empty(owner),
            "input_id": input_id,
            "state": SUBMITTED,
            "reply": "",
            "created_at": start,
            "created_iso": now(),
            "push_url": "",
            "push_config_id": "",
        });
        store
            .hold("_lock", store.put("_tasks", &task_id, &task))
            .await?;
        Ok(task)
    }),
    store!("set_state", |store, task_id: String, state: String| async {
        let work = async {
            let Some(task) = store.make("_tasks.get", [&task_id]).await? else {
                return Ok(());
            };
            if is_terminal(&task.call::<String>("__getitem__", ["state"]).await?) {
                return Ok(());
            }
            task.put("", "state", &state).await
        };
        store.hold("_lock", work).await
    }),
    store!(
        "set_push_config",
        |store, task_id: String, url: String, agent_slug: Value, tenant: Value, owner: Value| async {
            let scope = Scope {
                agent_slug,
                tenant,
                owner,
            };
            let work = async {
                let Some((task, mut fields)) = scope.find(store, &task_id).await? else {
                    return Ok(None);
                };
                let new = json!({"push_url": url, "push_config_id": new_config()});
                task.call::<()>("update", [&new]).await?;
                fields.extend(new.as_object().cloned().unwrap_or_default());
                Ok(config(&fields))
            };
            store.hold("_lock", work).await
        }
    ),
    store!(
        "get_push_config",
        |store,
         task_id: String,
         config_id: String,
         agent_slug: Value,
         tenant: Value,
         owner: Value| async {
            let scope = Scope {
                agent_slug,
                tenant,
                owner,
            };
            push_config(store, &scope, &task_id, &config_id).await
        }
    ),
    store!(
        "list_push_configs",
        |store, task_id: String, agent_slug: Value, tenant: Value, owner: Value| async {
            let scope = Scope {
                agent_slug,
                tenant,
                owner,
            };
            let config = push_config(store, &scope, &task_id, "").await?;
            Ok(Vec::from_iter(config))
        }
    ),
    store!(
        "delete_push_config",
        |store,
         task_id: String,
         config_id: String,
         agent_slug: Value,
         tenant: Value,
         owner: Value| async {
            let scope = Scope {
                agent_slug,
                tenant,
                owner,
            };
            let work = async {
                let found = scope.find_with_push(store, &task_id, &config_id).await?;
                let Some((task, _)) = found else {
                    return Ok(false);
                };
                let none = json!({"push_url": "", "push_config_id": ""});
                task.call::<()>("update", [none]).await?;
                Ok(true)
            };
            store.hold("_lock", work).await
        }
    ),
    store!("pop_push_url", |store, task_id: String| async {
        let work = async {
            let Some(task) = store.make("_tasks.get", [&task_id]).await? else {
                return Ok("".into());
            };
            let url: Value = task.call("__getitem__", ["push_url"]).await?;
            task.put("", "push_url", "").await?;
            Ok(url)
        };
        store.hold("_lock", work).await
    }),
    store!("get", |store,
                   task_id: String,
                   agent_slug: Value,
                   tenant: Value,
                   owner: Value| async {
        let scope = Scope {
            agent_slug,
            tenant,
            owner,
        };
        let found = store.hold("_lock", scope.find(store, &task_id)).await?;
        Ok(found.map(|(_, fields)| fields))
    }),
    store!("complete", |store,
                        task_id: String,
                        state: String,
                        reply: String| async {
        complete(store, &task_id, &state, &reply).await
    }),
    store!("watch", |store,
                     task_id: String,
                     agent_slug: Value,
                     tenant: Value,
                     owner: Value| async {
        watch(
            store,
            &task_id,
            &Scope {
                agent_slug,
                tenant,
                owner,
            },
        )
        .await
    }),
    store!("list", |store,
                    context_id: String,
                    state: String,
                    page_size: Value,
                    offset: usize,
                    agent_slug: Value,
                    tenant: Value,
                    with_total: Value,
                    owner: Value| async {
        let size = Some(page_size)
            .filter(is_true)
            .as_ref()
            .map_or(Some(50), whole_number);
        let size = size.ok_or_else(crate::gateway::rules::macros::for_python)?;
        let size = usize::try_from(size.clamp(1, 100)).unwrap_or(1);
        let scope = Scope {
            agent_slug,
            tenant,
            owner,
        };
        let mut tasks = store.hold("_lock", all(store)).await?;
        tasks.retain(|task| {
            let is = |name: &str, value: &str| value.is_empty() || task[name] == value;
            scope.has(task) && is("context_id", &context_id) && is("state", &state)
        });
        let total = tasks.len();
        let next = Some(offset + size)
            .filter(|next| *next < total)
            .unwrap_or(0);
        let page: Vec<_> = tasks.into_iter().rev().skip(offset).take(size).collect();
        Ok(if is_true(&with_total) {
            json!(Tuple {
                items: (page, next, total)
            })
        } else {
            json!(Tuple {
                items: (page, next)
            })
        })
    }),
    store!(
        "fail_orphans",
        |store, timeout_seconds: f64, exclude: Option<Set<String>>| async {
            let excluded = exclude.map_or_else(Vec::new, |exclude| exclude.items);
            fail_old(store, timeout_seconds, &excluded).await
        }
    ),
    store!("_trim_locked", |store| trim(store)),
];

/// What another agent may see: the tasks of one agent that this program serves, and only its own ones.
struct Scope {
    agent_slug: Value,
    tenant: Value,
    owner: Value,
}

/// A task in Python with a copy of its fields.
type Found<'a> = Option<(Live<'a>, Map<String, Value>)>;

impl Scope {
    fn has(&self, task: &Map<String, Value>) -> bool {
        let is = |name: &str, value: &Value| match task.get(name) {
            Some(field) => field == value,
            None => value == "",
        };
        let may_be = |name: &str, value: &Value| !is_true(value) || is(name, value);
        may_be("agent_slug", &self.agent_slug)
            && may_be("tenant", &self.tenant)
            && is("owner", &self.owner)
    }

    /// The caller has the lock.
    async fn find<'a>(&self, store: &Live<'a>, id: &str) -> Step<Found<'a>> {
        let Some(task) = store.make("_tasks.get", [id]).await? else {
            return Ok(None);
        };
        let fields: Map<String, Value> = task.field("").await?;
        Ok(self.has(&fields).then_some((task, fields)))
    }

    /// The task if it has a callback address, and if that has this number. The caller has the lock.
    async fn find_with_push<'a>(
        &self,
        store: &Live<'a>,
        id: &str,
        config: &str,
    ) -> Step<Found<'a>> {
        let found = self.find(store, id).await?;
        Ok(found.filter(|(_, fields)| {
            let is_same = || fields.get("push_config_id").is_some_and(|id| id == config);
            fields.get("push_url").is_some_and(is_true) && (config.is_empty() || is_same())
        }))
    }
}

/// The callback address of a task as the other agent sees it.
fn config(task: &Map<String, Value>) -> Option<Value> {
    let text = |name: &str| {
        task.get(name)
            .cloned()
            .filter(is_true)
            .unwrap_or_else(|| "".into())
    };
    Some(json!({
        "configId": text("push_config_id"),
        "taskId": task.get("task_id")?,
        "createdAt": task.get("created_iso").cloned().unwrap_or_else(|| "".into()),
        "pushNotificationConfig": {"url": text("push_url")},
    }))
}

async fn push_config(
    store: &Live<'_>,
    scope: &Scope,
    id: &str,
    config_id: &str,
) -> Step<Option<Value>> {
    let work = scope.find_with_push(store, id, config_id);
    let found = store.hold("_lock", work).await?;
    Ok(found.and_then(|(_, fields)| config(&fields)))
}

/// All tasks, the oldest first. The caller has the lock.
async fn all(store: &Live<'_>) -> Step<Vec<Map<String, Value>>> {
    let tasks = store.part_of("_tasks.values", ()).await?;
    store.function("builtins:list", [tasks]).await
}

/// Ends a task. A second end changes nothing. It gives the fields of the task.
pub(super) async fn complete(
    store: &Live<'_>,
    id: &str,
    state: &str,
    reply: &str,
) -> Step<Option<Map<String, Value>>> {
    let work = async {
        let Some(task) = store.make("_tasks.get", [id]).await? else {
            return Ok(None);
        };
        if is_terminal(&task.call::<String>("__getitem__", ["state"]).await?) {
            return Ok(None);
        }
        let end: f64 = store.function("time:time", ()).await?;
        let new = json!({"state": state, "reply": reply, "completed_at": end});
        task.call::<()>("update", [new]).await?;
        let watchers = store.part_of("_watchers.pop", (id, json!([]))).await?;
        trim(store).await?;
        Ok(Some((watchers, task.field("").await?)))
    };
    let Some((watchers, fields)) = store.hold("_lock", work).await? else {
        return Ok(None);
    };
    for index in 0..watchers.length().await? {
        if let Some(watcher) = watchers.item(index).await?
            && !watcher.call::<bool>("done", ()).await?
        {
            set_result(&watcher, state, reply).await?;
        }
    }
    Ok(Some(fields))
}

/// Gives the end of a task to the one who waits for it.
pub(super) async fn set_result(
    future: &Live<'_>,
    state: impl Serialize,
    reply: impl Serialize,
) -> Step<()> {
    let items = (state, reply);
    future.call("set_result", [Tuple { items }]).await
}

/// A `Future` with the end of the task.
async fn watch<'a>(store: &Live<'a>, id: &str, scope: &Scope) -> Step<Option<Live<'a>>> {
    let work = async {
        let Some((_, fields)) = scope.find(store, id).await? else {
            return Ok(None);
        };
        let future = store
            .other("concurrent.futures:Future")
            .part_of("", ())
            .await?;
        let state = fields
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if is_terminal(state) {
            let reply = fields.get("reply").cloned().unwrap_or_else(|| "".into());
            set_result(&future, state, reply).await?;
        } else {
            let watchers = store
                .part_of("_watchers.setdefault", (id, json!([])))
                .await?;
            watchers.call::<()>("append", [&future]).await?;
        }
        Ok(Some(future))
    };
    store.hold("_lock", work).await
}

/// Ends the tasks that began long ago and that nobody works on.
async fn fail_old(store: &Live<'_>, longest: f64, excluded: &[String]) -> Step<Vec<String>> {
    let tasks = store.hold("_lock", all(store)).await?;
    let now: f64 = store.function("time:time", ()).await?;
    let mut failed = Vec::new();
    for task in tasks {
        let text = |name: &str| task.get(name).and_then(Value::as_str).unwrap_or_default();
        let start = task
            .get("created_at")
            .and_then(Value::as_f64)
            .unwrap_or(now);
        let (id, is_old) = (text("task_id"), now - start > longest);
        if is_old && !is_terminal(text("state")) && !excluded.iter().any(|other| other == id) {
            let reply = "[task orphaned — no reply produced]";
            if complete(store, id, FAILED, reply).await?.is_some() {
                failed.push(id.to_owned());
            }
        }
    }
    Ok(failed)
}

/// Forgets the oldest tasks that ended. The caller has the lock.
async fn trim(store: &Live<'_>) -> Step<()> {
    if store.part("_tasks").await?.length().await? <= MOST_ENDED {
        return Ok(());
    }
    let mut ended = all(store).await?;
    ended.retain(|task| {
        task.get("state")
            .and_then(Value::as_str)
            .is_some_and(is_terminal)
    });
    let old = ended.len().saturating_sub(MOST_ENDED);
    for task in &ended[..old] {
        store
            .call::<Value>("_tasks.pop", (task.get("task_id"), Value::Null))
            .await?;
    }
    Ok(())
}
