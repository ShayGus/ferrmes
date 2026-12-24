//! Reads the chats, the projects and the repositories, and makes the tree of them.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{Semaphore, watch};

use super::{
    super::{
        loose::plain,
        step::{Step, except, new, read_each},
    },
    paths::title,
    policy::{self, Policy},
    tree::{self, Input, Row, Tree, Wishes, World},
};
use crate::{
    python::is_true,
    rules::{
        HermesError,
        live::Live,
        values::{Dict, Tuple},
    },
};

/// Which tree a client wants.
#[derive(Clone)]
pub(super) struct Wanted {
    pub(super) previews: i64,
    pub(super) has_rows: bool,
    /// How many chats it reads at most.
    pub(super) limit: Option<i64>,
    /// Whether repositories without a chat are in it.
    pub(super) has_found: bool,
    pub(super) only: Option<String>,
    /// The pages read the beginnings of their chats later.
    pub(super) is_paged: bool,
}

pub(super) struct Built {
    pub(super) tree: Tree,
    /// The project that is open.
    pub(super) active: Value,
    /// How many chats the store gave.
    pub(super) count: usize,
}

/// Chats that are no talk of a person, and those of the chat apps, which have a list of their own.
const NO_CHATS: [&str; 33] = [
    "cron",
    "kanban",
    "oneshot",
    "telegram",
    "discord",
    "slack",
    "teams",
    "mattermost",
    "matrix",
    "signal",
    "whatsapp",
    "whatsapp_cloud",
    "bluebubbles",
    "photon",
    "homeassistant",
    "email",
    "sms",
    "irc",
    "line",
    "simplex",
    "buzz",
    "ntfy",
    "raft",
    "webhook",
    "api_server",
    "googlechat",
    "google_chat",
    "weixin",
    "wecom",
    "qqbot",
    "yuanbao",
    "dingtalk",
    "feishu",
];

/// It is `tui_gateway.methods_projects:_build_project_tree` of Hermes and
/// `tui_gateway.methods_projects:_per_build_memo` of Hermes.
pub(super) async fn tree(any: &Live<'_>, db: &Live<'_>, wanted: Wanted) -> Step<Built> {
    let place = any.other("tui_gateway.server:_persistence_for");
    let place = place.open("", [db], json!({})).await?;
    let read = async { input(any, &place.object()?, &wanted).await };
    let read = read.await;
    let (input, active) = place.leave(read).await?;
    let folders = input
        .projects
        .iter()
        .filter_map(|project| project.get("folders")?.as_array());
    let folders = folders
        .flatten()
        .filter_map(|folder| folder.get("path")?.as_str());
    let found = input
        .found
        .iter()
        .filter_map(|one| one.get("root")?.as_str());
    let near: Vec<_> = folders.chain(found).collect();
    warm(any, &near).await?;
    let wishes = Wishes {
        previews: wanted.previews,
        has_rows: wanted.has_rows,
        only: wanted.only,
        counts_lanes: wanted.is_paged,
    };
    let tree = tree::build(&World::here(any), &input, &wishes).await?;
    let count = input.chats.len();
    Ok(Built {
        tree,
        active,
        count,
    })
}

/// Asks Git for many folders at the same time. The answers stay for the tree.
async fn warm(any: &Live<'_>, folders: &[&str]) -> Step<()> {
    if folders.is_empty() {
        return Ok(());
    }
    any.function("tui_gateway.git_probe:warm_roots", [folders])
        .await
}

/// It is `tui_gateway.methods_projects:_project_tree_inputs` of Hermes.
async fn input(any: &Live<'_>, store: &Live<'_>, wanted: &Wanted) -> Step<(Input, Value)> {
    let chats = chats(any, store, wanted).await?;
    let folders: Vec<_> = chats
        .iter()
        .filter_map(|row| row.get("cwd")?.as_str())
        .collect();
    let folders: Vec<_> = folders
        .into_iter()
        .filter(|folder| !folder.is_empty())
        .collect();
    warm(any, &folders).await?;
    let policy = Policy::now(any).await?;
    let database = any.other("hermes_cli.projects_db:connect_closing");
    let database = database.open("", (), json!({})).await?;
    let read = async {
        let connection = database.object()?;
        if wanted.has_found {
            policy::keep(any, &connection, &policy).await?;
        }
        let projects = projects(any, &connection, json!({})).await?;
        let active: Value = any
            .function("hermes_cli.projects_db:get_active_id", [&connection])
            .await?;
        let found = if wanted.has_found {
            let cache = policy.enabled.then_some(&connection);
            repositories(any, Some(store), cache, false).await?
        } else {
            Vec::new()
        };
        let input = Input {
            projects,
            chats,
            found,
        };
        Ok((input, active))
    };
    let read = read.await;
    database.leave(read).await
}

/// All projects of the database as dictionaries.
pub(super) async fn projects(
    any: &Live<'_>,
    connection: &Live<'_>,
    named: Value,
) -> Step<Vec<Row>> {
    let list = any.other("hermes_cli.projects_db:list_projects");
    let list = list.part_of_named("", [connection], named).await?;
    let part = new("operator:methodcaller", ["to_dict"], json!({}));
    let all = new("builtins:map", (part, list), json!({}));
    let all: Vec<Dict> = any.function("builtins:list", [all]).await?;
    Ok(all.into_iter().map(|project| project.0).collect())
}

/// It is `tui_gateway.methods_projects:_project_tree_row` of Hermes.
async fn chats(any: &Live<'_>, store: &Live<'_>, wanted: &Wanted) -> Step<Vec<Arc<Row>>> {
    /// The fields of a chat, and how each one goes to the app.
    const FIELDS: [(&str, &str, Form); 28] = [
        ("id", "session.session_id", Form::Own),
        ("_lineage_root_id", "lineage_root_id", Form::Own),
        ("_lineage_ids", "lineage_ids", Form::List),
        ("parent_session_id", "session.parent_session_id", Form::Own),
        ("_reset_from", "session.reset_from", Form::Own),
        ("_branched_from", "session.branched_from", Form::Own),
        (
            "fork_after_row_id",
            "session.fork_after_row_id",
            Form::IfThere,
        ),
        ("first_branch_message", "first_branch_message", Form::IfTrue),
        ("title", "session.title", Form::Own),
        ("title_source", "session.title_source", Form::Own),
        ("preview", "preview", Form::Own),
        ("started_at", "session.started_at", Form::Number),
        ("ended_at", "session.ended_at", Form::Own),
        ("last_active", "last_active", Form::Number),
        ("source", "session.source", Form::Own),
        ("archived", "session.archived", Form::Truth),
        ("pinned", "session.pinned", Form::Truth),
        ("message_count", "session.message_count", Form::Number),
        ("tool_call_count", "session.tool_call_count", Form::Number),
        ("input_tokens", "session.input_tokens", Form::Number),
        ("output_tokens", "session.output_tokens", Form::Number),
        ("actual_cost_usd", "session.actual_cost_usd", Form::Own),
        (
            "estimated_cost_usd",
            "session.estimated_cost_usd",
            Form::Own,
        ),
        ("model", "session.model", Form::Own),
        ("cwd", "session.cwd", Form::Own),
        ("git_branch", "session.git_branch", Form::Own),
        ("git_repo_root", "session.git_repo_root", Form::Own),
        ("project_id", "session.project_id", Form::Own),
    ];
    let sessions = |name: &str| format!("persistence.conversation.sessions:{name}");
    let order = any
        .other(&sessions("SessionOrder"))
        .part("LAST_ACTIVE")
        .await?;
    let query = json!({
        "order": order, "min_message_count": 1, "include_children": false,
        "exclude_sources": Tuple { items: NO_CHATS.to_vec() }, "include_archived": false,
        "include_pinned": wanted.is_paged,
    });
    let query = new(&sessions("SessionQuery"), (), query);
    let window = json!({"limit": wanted.limit, "offset": 0});
    let window = new(&sessions("SessionWindow"), (), window);
    let named = json!({"compact_rows": true, "include_preview": !wanted.is_paged});
    let rows = store.part_of_named("sessions.list_sessions", (query, window), named);
    let fields = FIELDS.map(|(_, name, _)| name);
    let rows: Vec<Tuple<Vec<Value>>> = read_each(&rows.await?, &fields).await?;
    let rows = rows.into_iter().map(|values| {
        let mut row = Map::new();
        for ((name, _, form), value) in FIELDS.iter().zip(values.items) {
            if let Some(value) = form.of(value) {
                row.insert((*name).to_owned(), value);
            }
            if *name == "model" {
                row.insert("is_active".to_owned(), false.into());
            }
        }
        if !row.get("last_active").is_some_and(is_true) {
            let start = row.get("started_at").cloned();
            row.insert("last_active".to_owned(), start.unwrap_or_default());
        }
        Arc::new(row)
    });
    Ok(rows.collect())
}

#[derive(Clone, Copy)]
enum Form {
    Own,
    /// 0 in place of nothing.
    Number,
    Truth,
    /// `None` in place of an empty list.
    List,
    IfThere,
    IfTrue,
}

impl Form {
    fn of(self, value: Value) -> Option<Value> {
        match self {
            Self::Own => Some(plain(&value).clone()),
            Self::Number if !is_true(&value) => Some(0.into()),
            Self::Number => Some(value),
            Self::Truth => Some(is_true(&value).into()),
            Self::List => {
                let list = crate::rules::values::members(&value);
                Some(list.filter(|list| !list.is_empty()).cloned().into())
            }
            Self::IfThere => Some(value).filter(|value| !value.is_null()),
            Self::IfTrue => Some(value).filter(is_true),
        }
    }
}

/// A folder, the number of its chats, and the time of the last one.
type Used = (Option<String>, Option<i64>, Option<f64>);

/// The repositories of the chats, and those that a search found (with `cache`). The one that was used last is first.
/// `writes` puts the repository of each chat into the store. It is
/// `tui_gateway.methods_projects:_discover_repos_payload` of Hermes.
pub(super) async fn repositories(
    any: &Live<'_>,
    store: Option<&Live<'_>>,
    cache: Option<&Live<'_>>,
    writes: bool,
) -> Step<Vec<Row>> {
    let mut all = Repositories::default();
    if let Some(store) = store {
        let mut roots = Map::new();
        let rows = store.part_of("sessions.distinct_session_cwds", ()).await?;
        let rows: Vec<Tuple<Used>> = read_each(&rows, &["cwd", "sessions", "last_active"]).await?;
        let folders: Vec<_> = rows
            .iter()
            .filter_map(|row| row.items.0.as_deref())
            .collect();
        warm(any, &folders).await?;
        for Tuple { items } in &rows {
            let (Some(folder), count, time) = items else {
                continue;
            };
            let root: String = any
                .function("tui_gateway.git_probe:common_repo_root", [folder])
                .await?;
            if root.is_empty() {
                continue;
            }
            roots.insert(folder.clone(), root.clone().into());
            if !policy::is_bad_root(any, &root).await? {
                let one = all.of(root);
                one.sessions += count.unwrap_or_default();
                one.last_active = one.last_active.max(time.unwrap_or_default());
            }
        }
        // Another gateway writes into the store of its own profile.
        if writes && !store.field::<bool>("read_only").await? {
            let roots = Value::from(crate::rules::values::Plain(roots.into()));
            let done = store
                .call::<()>("sessions.backfill_repo_roots", [roots])
                .await;
            if let Err(error) = except(done)? {
                tracing::debug!("failed to backfill repo roots: {error}");
            }
        }
    }
    if let Some(cache) = cache
        && let Err(error) = except(all.add_found(any, cache).await)?
    {
        tracing::debug!("failed to read discovered repo cache: {error}");
    }
    Ok(all.into_rows())
}

#[derive(Default)]
struct Repositories {
    all: Vec<One>,
    known: HashMap<String, usize>,
}

struct One {
    root: String,
    label: String,
    sessions: i64,
    last_active: f64,
}

impl Repositories {
    fn of(&mut self, root: String) -> &mut One {
        let at = *self.known.entry(root).or_insert_with_key(|root| {
            self.all.push(One {
                root: root.clone(),
                label: String::new(),
                sessions: 0,
                last_active: 0.0,
            });
            self.all.len() - 1
        });
        &mut self.all[at]
    }

    /// The time of the search is no time of a chat, so it does not count.
    async fn add_found(&mut self, any: &Live<'_>, cache: &Live<'_>) -> Step<()> {
        #[derive(Deserialize)]
        struct Found {
            root: Option<String>,
            label: Option<String>,
        }
        let found = "hermes_cli.projects_db:list_discovered_repos";
        let found: Vec<Found> = any.function(found, [cache]).await?;
        for Found { root, label } in found {
            let root = root.unwrap_or_default();
            if root.is_empty() || policy::is_bad_root(any, &root).await? {
                continue;
            }
            let one = self.of(root);
            if let Some(label) = label.filter(|label| !label.is_empty()) {
                one.label = label;
            }
        }
        Ok(())
    }

    fn into_rows(mut self) -> Vec<Row> {
        self.all
            .sort_by(|a, b| b.last_active.total_cmp(&a.last_active));
        let rows = self.all.into_iter().map(|one| {
            let label = if one.label.is_empty() {
                last_of(&one.root)
            } else {
                one.label
            };
            let parts = [
                ("root", one.root.into()),
                ("label", label.into()),
                ("sessions", one.sessions.into()),
                ("last_active", one.last_active.into()),
            ];
            parts
                .map(|(name, value): (&str, Value)| (name.to_owned(), value))
                .into_iter()
                .collect()
        });
        rows.collect()
    }
}

/// The last name of a path of this computer.
fn last_of(root: &str) -> String {
    let path = super::paths::without_end(root);
    let name = path.rsplit('/').next().filter(|name| !name.is_empty());
    name.unwrap_or_else(|| title(root)).to_owned()
}

/// A tree that many clients can share, or the text of the error.
type Shared = Arc<Result<(Value, Value), String>>;

/// The builds for one question: the one that works now, and the one that waits for it.
#[derive(Default)]
struct Builds {
    waiting: Option<watch::Receiver<Option<Shared>>>,
    working: Option<watch::Receiver<Option<Shared>>>,
}

static BUILDS: LazyLock<Mutex<HashMap<String, Builds>>> = LazyLock::new(Mutex::default);

fn builds() -> MutexGuard<'static, HashMap<String, Builds>> {
    BUILDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Builds the tree once for all clients that ask the same question before the build reads the store. A client that asks
/// later gets the next build, because the store can have changed. Only two builds work at the same time.
///
/// It is `tui_gateway.methods_projects:_coalesced_tree_build` of Hermes and
/// `tui_gateway.methods_projects:_finish_tree_build` of Hermes.
pub(super) async fn shared(
    key: String,
    build: impl Future<Output = Step<(Value, Value)>>,
) -> Step<(Value, Value)> {
    static PLACES: Semaphore = Semaphore::const_new(2);
    let (sender, own) = watch::channel(None::<Shared>);
    let (other, ahead) = {
        let mut all = builds();
        let slot = all.entry(key.clone()).or_default();
        // A build that ended without an answer was cancelled, and nobody waits for it any more.
        let waiting = slot.waiting.clone().filter(|one| one.has_changed().is_ok());
        if waiting.is_none() {
            slot.waiting = Some(own.clone());
        }
        (waiting, slot.working.clone())
    };
    if let Some(mut other) = other {
        let answer = other.wait_for(Option::is_some).await;
        let answer = answer.ok().and_then(|answer| answer.clone());
        let answer = answer.ok_or_else(|| failed("the build of the tree was cancelled"))?;
        return (*answer).clone().map_err(|why| failed(&why));
    }
    if let Some(mut ahead) = ahead {
        // An error means that it was cancelled, so it is over too.
        ahead.wait_for(Option::is_some).await.ok();
    }
    let place = PLACES
        .acquire()
        .await
        .map_err(|error| failed(&error.to_string()))?;
    if let Some(slot) = builds().get_mut(&key) {
        (slot.waiting, slot.working) = (None, Some(own.clone()));
    }
    let answer = build.await;
    drop(place);
    let shown = answer.as_ref().cloned().map_err(HermesError::text);
    sender.send_replace(Some(Arc::new(shown)));
    let mut all = builds();
    if let Some(slot) = all.get_mut(&key) {
        slot.working.take_if(|one| one.same_channel(&own));
        if slot.waiting.is_none() && slot.working.is_none() {
            all.remove(&key);
        }
    }
    answer
}

fn failed(why: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", why)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::Notify;

    use super::*;

    /// A client that asks during a build must not get it, because it can have written something after the build began.
    #[tokio::test]
    async fn clients_that_ask_during_a_build_share_the_next_one() {
        let (count, gate) = (AtomicUsize::new(0), Notify::new());
        let ask = async || {
            let build = async {
                let number = count.fetch_add(1, Ordering::SeqCst) + 1;
                gate.notified().await;
                Ok((json!(number), Value::Null))
            };
            shared("one".to_owned(), build).await.unwrap().0
        };
        let open = async {
            for _ in 0..2 {
                tokio::task::yield_now().await;
                gate.notify_one();
                tokio::task::yield_now().await;
            }
        };
        let (first, second, third, ()) = tokio::join!(ask(), ask(), ask(), open);
        assert_eq!([first, second, third], [json!(1), json!(2), json!(2)]);
        assert!(!builds().contains_key("one"));
    }
}
