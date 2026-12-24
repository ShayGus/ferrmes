//! The pages of the tree of projects. A client asks for the older chats of a project with a cursor, which has the time
//! and the name of the last chat that it saw. So no chat is there two times and none is missing, also when a new chat
//! came between two pages or when the gateway started again.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use base64::Engine;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    super::{
        loose::text,
        picker::BASE64,
        step::{Step, except, new},
    },
    build::{self, Wanted},
    paths::real,
    tree::{Project, Row, compare, order},
};
use crate::{
    python::{float_text, is_true, json_dumps_compact, parse, strip, whole_number},
    rules::{Rule, live::Live, macros::plain, values::Dict},
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.project_tree_paging:encode_cursor",
        &[],
        |call, project_id: String, session: Dict, snapshot_id: String| {
            Cursor::after(&session.0, project_id, &snapshot_id).text()
        }
    ),
    plain!(
        "tui_gateway.project_tree_paging:clear_snapshots",
        &[],
        || {
            kept().clear();
        }
    ),
    function!(TEXTS, |call| {
        let any = Live::name(&call, "tui_gateway.project_tree_paging:SessionId");
        texts(&any, &call.get::<Vec<String>>("session_ids")?).await
    }),
];

const TEXTS: &str = "tui_gateway.project_tree_paging:_fetch_previews_for_db";
const USUAL: i64 = 25;
const MOST: i64 = 200;

/// It is `tui_gateway.project_tree_paging:clamp_page_size` of Hermes.
fn size(wanted: &Value) -> usize {
    let wanted = whole_number(wanted).unwrap_or(USUAL);
    usize::try_from(wanted.clamp(1, MOST)).unwrap_or_default()
}

/// Where the next page begins.
#[derive(Clone, Debug, PartialEq)]
struct Cursor {
    project: String,
    /// The time and the name of the last chat that the client has.
    last: (f64, String),
    state: String,
}

impl Cursor {
    const VERSION: i64 = 1;

    fn after(row: &Row, project: String, state: &str) -> Self {
        let state = state.to_owned();
        Self {
            project,
            last: order(row),
            state,
        }
    }

    fn text(&self) -> String {
        let (time, id) = &self.last;
        let parts = json!({
            "id": id, "p": self.project, "s": self.state, "t": time, "v": Self::VERSION,
        });
        BASE64.encode(json_dumps_compact(&parts).unwrap_or_default())
    }

    /// It is `tui_gateway.project_tree_paging:decode_cursor` of Hermes.
    fn read(cursor: &Value, project: &str) -> Result<Self, &'static str> {
        let cursor = cursor
            .as_str()
            .map(strip)
            .filter(|cursor| !cursor.is_empty());
        let cursor = cursor.ok_or("cursor must be a non-empty string")?;
        let bytes = BASE64.decode(cursor).ok();
        let read = bytes.and_then(|bytes| parse(&String::from_utf8(bytes).ok()?).ok());
        let read = read.ok_or("invalid cursor encoding")?;
        if read.get("v").and_then(Value::as_f64) != Some(1.0) {
            return Err("unsupported cursor version");
        }
        if read["p"] != project {
            return Err("cursor does not belong to this project");
        }
        let text = |name: &str| read[name].as_str().map(str::to_owned);
        let id = text("id").filter(|id| !id.is_empty());
        let id = id.ok_or("cursor missing session id")?;
        let state = text("s").ok_or("cursor missing snapshot id")?;
        let time = read["t"].as_f64().ok_or("cursor has invalid timestamp")?;
        Ok(Self {
            project: project.to_owned(),
            last: (time, id),
            state,
        })
    }
}

/// A project with all of its chats, as one look at the store showed it.
/// It is `tui_gateway.project_tree_paging:_ProjectEntry` of Hermes.
#[derive(Clone)]
struct Seen {
    project: Arc<Project>,
    chats: Arc<Vec<Arc<Row>>>,
    state: String,
}

impl Seen {
    /// The state has the same name as long as no chat of the project changes. So the cursors stay the same too.
    /// It is `tui_gateway.project_tree_paging:_project_snapshot_id` of Hermes.
    fn new(project: Project, chats: Vec<Arc<Row>>) -> Self {
        let mut sum = Sha256::new();
        sum.update(&project.id);
        sum.update(format!("\0{}", project.count));
        for row in &chats {
            let (time, id) = order(row);
            sum.update(format!("\0{id}:{}", float_text(time)));
        }
        let mut state = base16ct::lower::encode_string(&sum.finalize());
        state.truncate(12);
        Self {
            project: Arc::new(project),
            chats: Arc::new(chats),
            state,
        }
    }
}

struct Look {
    time: Instant,
    /// The most chats that the look could read, and whether there were more.
    limit: Option<i64>,
    is_cut: bool,
    projects: HashMap<String, Seen>,
}

impl Look {
    /// A look at more chats than this one could see needs a new one.
    fn holds(&self, limit: Option<i64>) -> bool {
        const LONGEST: Duration = Duration::from_secs(120);
        let sees_enough = || match (limit, self.limit) {
            (None, _) => false,
            (Some(wanted), Some(own)) => wanted <= own,
            (Some(_), None) => true,
        };
        self.time.elapsed() <= LONGEST && (!self.is_cut || sees_enough())
    }
}

/// The last look at all projects of a profile, and the last one at a single project.
#[derive(Default)]
struct Slot {
    all: Option<Look>,
    one: Option<Look>,
}

/// The folder of the profile, and its name. It is `tui_gateway.project_tree_paging:_profile_key` of Hermes.
type Profile = (String, String);

/// The profile that was used last is at the end.
static KEPT: LazyLock<Mutex<Vec<(Profile, Slot)>>> = LazyLock::new(Mutex::default);

fn kept() -> MutexGuard<'static, Vec<(Profile, Slot)>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// It is `tui_gateway.project_tree_paging:_store_snapshot` of Hermes.
fn keep(profile: &Profile, look: Look, is_all: bool) {
    const MOST_PROFILES: usize = 32;
    let mut kept = kept();
    let old = kept.iter().position(|(key, _)| key == profile);
    let mut slot = old.map_or_else(Slot::default, |at| kept.remove(at).1);
    *(if is_all { &mut slot.all } else { &mut slot.one }) = Some(look);
    kept.push((profile.clone(), slot));
    if kept.len() > MOST_PROFILES {
        kept.remove(0);
    }
}

/// It is `tui_gateway.project_tree_paging:_lookup_snapshot` of Hermes.
fn find(profile: &Profile, cursor: &Cursor, limit: Option<i64>) -> Option<Seen> {
    let mut kept = kept();
    let at = kept.iter().position(|(key, _)| key == profile)?;
    let used = kept.remove(at);
    kept.push(used);
    let (_, slot) = kept.last()?;
    let looks = [&slot.one, &slot.all].into_iter().flatten();
    let mut seen = looks
        .filter(|look| look.holds(limit))
        .filter_map(|look| look.projects.get(&cursor.project));
    seen.find(|seen| seen.state == cursor.state).cloned()
}

/// The chats that show also when they are too old for the page: a person holds them there, or they work now.
struct Marks {
    pinned: HashSet<String>,
    running: HashSet<String>,
}

/// Whether one of the names of a chat is in the list. A chat that was made shorter keeps its old names.
/// It is `tui_gateway.project_tree_paging:_session_matches_ids` of Hermes.
fn is_one_of(row: &Row, ids: &HashSet<String>) -> bool {
    let is_known = |value: &Value| value.as_str().is_some_and(|id| ids.contains(id));
    let own = ["id", "_lineage_root_id"]
        .into_iter()
        .filter_map(|name| row.get(name));
    let older = row.get("_lineage_ids").and_then(Value::as_array);
    !ids.is_empty() && own.chain(older.into_iter().flatten()).any(is_known)
}

impl Marks {
    /// It is `tui_gateway.project_tree_paging:_copy_session_row` of Hermes.
    fn shown(&self, row: &Arc<Row>) -> Arc<Row> {
        let mut row = Arc::clone(row);
        if is_one_of(&row, &self.running) {
            Arc::make_mut(&mut row).insert("is_active".to_owned(), true.into());
        }
        row
    }

    /// It is `tui_gateway.project_tree_paging:_collect_shelf_sessions` of Hermes.
    fn shelf(&self, rows: &[Arc<Row>], page: &HashSet<&Value>) -> Vec<Arc<Row>> {
        let is_set = |row: &Row, name: &str| row.get(name).is_some_and(is_true);
        let others = rows
            .iter()
            .filter(|row| !row.get("id").is_some_and(|id| page.contains(id)));
        let marked = others.filter(|row| {
            let is_pinned = is_set(row, "pinned") || is_one_of(row, &self.pinned);
            is_pinned || is_set(row, "is_active") || is_one_of(row, &self.running)
        });
        marked.map(|row| self.shown(row)).collect()
    }
}

/// A project with one page of its chats. The order of the fields is the one of the answer to the app.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(flatten)]
    project: Project,
    /// `None` when nobody knows it.
    has_more: Option<bool>,
    next_cursor: Option<String>,
    #[serde(rename = "shelfSessions")]
    shelf: Vec<Arc<Row>>,
}

impl Page {
    /// It is `tui_gateway.project_tree_paging:slice_project_page` of Hermes.
    fn new(
        seen: &Seen,
        size: usize,
        cursor: Option<&Cursor>,
        marks: &Marks,
        has_lanes: bool,
    ) -> Self {
        let is_older = |row: &&Arc<Row>| {
            cursor.is_none_or(|cursor| compare(&order(row), &cursor.last).is_lt())
        };
        let older: Vec<_> = seen.chats.iter().filter(is_older).collect();
        let has_more = older.len() > size;
        let rows: Vec<_> = older
            .iter()
            .take(size)
            .map(|row| marks.shown(row))
            .collect();
        let last = rows.last().filter(|_| has_more);
        let next = last.map(|row| Cursor::after(row, seen.project.id.clone(), &seen.state).text());
        let ids: HashSet<_> = rows
            .iter()
            .filter_map(|row| row.get("id"))
            .filter(|id| is_true(id))
            .collect();
        let shelf = if cursor.is_none() {
            marks.shelf(&seen.chats, &ids)
        } else {
            Vec::new()
        };
        let mut project = (*seen.project).clone();
        for lane in project.repos.iter_mut().flat_map(|one| &mut one.lanes) {
            let mut chats = std::mem::take(&mut lane.chats);
            if has_lanes {
                chats.retain(|row| row.get("id").is_some_and(|id| ids.contains(id)));
                lane.chats = chats.iter().map(|row| marks.shown(row)).collect();
            }
            lane.is_git.get_or_insert(true);
        }
        // It is `tui_gateway.project_tree_paging:_collect_returned_session_ids` of Hermes.
        let mut known = HashSet::new();
        let shown = rows
            .iter()
            .chain(&shelf)
            .filter_map(|row| row.get("id")?.as_str());
        let shown = shown.filter(|id| !id.is_empty() && known.insert(*id));
        project.session_ids = shown.map(Into::into).collect();
        project.previews = if has_lanes { Vec::new() } else { rows };
        if let Some(cost) = project.total_cost_usd.as_f64() {
            project.total_cost_usd = cost.into();
        }
        Self {
            project,
            has_more: Some(has_more),
            next_cursor: next,
            shelf,
        }
    }

    fn rows(&mut self) -> impl Iterator<Item = &mut Arc<Row>> {
        let lanes = self.project.repos.iter_mut().flat_map(|one| &mut one.lanes);
        let own = self.project.previews.iter_mut().chain(&mut self.shelf);
        own.chain(lanes.flat_map(|lane| &mut lane.chats))
    }
}

/// Puts the beginning of each chat into its row, and the name of the profile. Only the chats of the page need it.
/// It is `tui_gateway.project_tree_paging:_hydrate_node_previews` of Hermes.
async fn complete(any: &Live<'_>, db: &Live<'_>, pages: &mut [Page], profile: &str) -> Step<()> {
    let mut known = HashSet::new();
    let ids = pages.iter_mut().flat_map(Page::rows);
    let ids = ids.filter_map(|row| Some(row.get("id")?.as_str()?.to_owned()));
    let ids: Vec<_> = ids
        .filter(|id| !id.is_empty() && known.insert(id.clone()))
        .collect();
    let texts: Map<String, Value> = if ids.is_empty() {
        Map::new()
    } else {
        let load = any.other("importlib:import_module");
        let server = load.part_of("", ["tui_gateway.server"]).await?;
        any.function::<Dict>(TEXTS, (server, db, ids)).await?.0
    };
    for row in pages.iter_mut().flat_map(Page::rows) {
        let row = Arc::make_mut(row);
        if !texts.is_empty() {
            let text = row
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| texts.get(id));
            let text = text.or_else(|| row.get("preview")).cloned();
            row.insert("preview".to_owned(), text.unwrap_or_else(|| "".into()));
        }
        row.insert("profile".to_owned(), profile.into());
    }
    Ok(())
}

/// The beginning of each of these chats, from the store.
async fn texts(any: &Live<'_>, ids: &[String]) -> Step<Value> {
    if ids.is_empty() {
        return Ok(json!({}));
    }
    let ids: Vec<_> = ids
        .iter()
        .map(|id| new("persistence.core.identity:SessionId", [id], json!({})))
        .collect();
    let place = any.other("tui_gateway.server:_persistence_for");
    let place = place.open("", [any.given("db")], json!({})).await?;
    let found = async {
        let store = place.object()?;
        store.call::<Dict>("sessions.previews_for", [ids]).await
    };
    let found = found.await;
    Ok(super::plain(place.leave(found).await?.0))
}

/// Whom the pages are for: the store, the profile, and the chats that show in any case.
struct Reader<'a> {
    any: Live<'a>,
    db: Live<'a>,
    name: String,
    profile: Profile,
    marks: Marks,
    limit: Option<i64>,
}

impl<'a> Reader<'a> {
    async fn new(request: &super::Request<'a>, db: Live<'a>) -> Step<Self> {
        let any = request.any.other("hermes_constants:get_hermes_home");
        let name: String = request
            .server("_response_profile_name")
            .call("", [request.given("profile")])
            .await?;
        let home: String = any
            .function(
                "builtins:str",
                [new("hermes_constants:get_hermes_home", (), json!({}))],
            )
            .await?;
        let limit = match request.get("session_limit") {
            Value::Null => None,
            limit => Some(super::super::server::whole(limit)?),
        };
        // It is `tui_gateway.project_tree_paging:_normalize_id_set` of Hermes.
        let pinned = request.get("pinned_ids").as_array();
        let pinned = pinned
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(strip);
        let marks = Marks {
            pinned: pinned
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect(),
            running: running(&any, &home, &db).await?,
        };
        let home = if home.is_empty() {
            home
        } else {
            real(&any, &home).await?
        };
        let profile = (
            home,
            if name.is_empty() {
                "default".to_owned()
            } else {
                name.clone()
            },
        );
        Ok(Self {
            any,
            db,
            name,
            profile,
            marks,
            limit,
        })
    }

    /// Reads all chats of all projects, or of one project.
    async fn look(&self, only: Option<String>) -> Step<(Vec<Seen>, build::Built)> {
        let is_all = only.is_none();
        let wanted = Wanted {
            previews: 0,
            has_rows: true,
            limit: self.limit,
            has_found: is_all,
            only,
            is_paged: true,
        };
        // It is `tui_gateway.project_tree_paging:_server_build_project_tree` of Hermes.
        let mut built = build::tree(&self.any, &self.db, wanted).await?;
        let time = Instant::now();
        let mut ordered: HashMap<_, _> = built.tree.ordered.drain(..).collect();
        let seen = built.tree.projects.drain(..).map(|project| {
            let chats = ordered.remove(&project.id).unwrap_or_default();
            Seen::new(project, chats)
        });
        let seen: Vec<_> = seen.collect();
        let look = Look {
            time,
            limit: self.limit,
            is_cut: self.is_cut(&built),
            projects: seen
                .iter()
                .map(|seen| (seen.project.id.clone(), seen.clone()))
                .collect(),
        };
        if !look.projects.is_empty() || is_all {
            keep(&self.profile, look, is_all);
        }
        Ok((seen, built))
    }

    fn is_cut(&self, built: &build::Built) -> bool {
        let limit = self
            .limit
            .map(|limit| usize::try_from(limit).unwrap_or_default());
        limit.is_some_and(|limit| built.count >= limit)
    }
}

/// `projects.tree` with pages. It is `tui_gateway.project_tree_paging:handle_projects_tree_paged` of Hermes and
/// `tui_gateway.project_tree_paging:build_paged_tree` of Hermes.
pub(super) async fn all(request: &super::Request<'_>, db: Live<'_>) -> Step<Value> {
    let size = size(&super::super::server::whole(request.get("per_project_limit"))?.into());
    let reader = Reader::new(request, db).await?;
    let (seen, built) = reader.look(None).await?;
    let is_cut = reader.is_cut(&built);
    let pages = seen.iter().map(|seen| {
        let mut page = Page::new(seen, size, None, &reader.marks, false);
        if is_cut && page.has_more == Some(false) {
            // The project can have older chats that this look did not read. The app asks for them.
            page.has_more = None;
        }
        page
    });
    let mut pages: Vec<_> = pages.collect();
    let mut known = HashSet::new();
    let ids = pages.iter().flat_map(|page| &page.project.session_ids);
    let ids: Vec<_> = ids.filter(|id| known.insert(*id)).cloned().collect();
    complete(&reader.any, &reader.db, &mut pages, &reader.name).await?;
    Ok(request.ok(super::plain(json!({
        "projects": pages, "active_id": built.active, "scoped_session_ids": ids,
    }))))
}

/// `projects.project_sessions` with pages.
/// It is `tui_gateway.project_tree_paging:handle_project_sessions_paged` of Hermes and
/// `tui_gateway.project_tree_paging:build_paged_project_sessions` of Hermes.
pub(super) async fn one(request: &super::Request<'_>, db: Live<'_>, project: &str) -> Step<Value> {
    let reader = Reader::new(request, db).await?;
    let cursor = match request.get("cursor") {
        Value::Null => None,
        cursor => match Cursor::read(cursor, project) {
            Ok(cursor) => Some(cursor),
            Err(why) => return Ok(request.no(5063, why)),
        },
    };
    let old = cursor
        .as_ref()
        .and_then(|cursor| find(&reader.profile, cursor, reader.limit));
    let seen = match old {
        Some(seen) => Some(seen),
        None => reader
            .look(Some(project.to_owned()))
            .await?
            .0
            .into_iter()
            .next(),
    };
    let Some(seen) = seen else {
        return Ok(request.ok(json!({"project": null})));
    };
    let size = size(request.get("limit"));
    let mut page = [Page::new(&seen, size, cursor.as_ref(), &reader.marks, true)];
    complete(&reader.any, &reader.db, &mut page, &reader.name).await?;
    let [page] = page;
    Ok(request.ok(super::plain(json!({"project": page}))))
}

/// The chats of this profile that work now: those of the older server, and those with a lease in the store.
/// It is `tui_gateway.project_tree_paging:running_session_ids_for_home` of Hermes.
async fn running(any: &Live<'_>, home: &str, db: &Live<'_>) -> Step<HashSet<String>> {
    let here = any.other("tui_gateway.server:_hermes_home");
    let here = match here.child("").await? {
        Some(here) => real(any, &any.function::<String>("builtins:str", [here]).await?).await?,
        None => String::new(),
    };
    let home = if home.is_empty() {
        String::new()
    } else {
        real(any, home).await?
    };
    let chats = any.other("tui_gateway.server:_sessions");
    let list = async {
        let all = chats.part_of("values", ()).await?;
        any.other("builtins:list").part_of("", [all]).await
    };
    let chats = any
        .other("tui_gateway.server:_sessions_lock")
        .hold("", list)
        .await?;
    let mut ids = HashSet::new();
    for at in 0..chats.length().await? {
        let chat = chats.item(at).await?;
        let Some(chat) = chat else { continue };
        if !chat.is_one_of(&["builtins:dict"]).await? {
            continue;
        }
        let get = async |name: &str| chat.call::<Value>("get", [name]).await;
        if is_true(&get("_finalized").await?) || !is_true(&get("running").await?) {
            continue;
        }
        let own = get("profile_home").await?;
        let own = if is_true(&own) {
            real(any, &text(&own)).await?
        } else {
            here.clone()
        };
        if !home.is_empty() && !own.is_empty() && own != home {
            continue;
        }
        for name in ["session_key", "lineage_root_id"] {
            let id = get(name).await?;
            ids.extend(
                id.as_str()
                    .map(strip)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    let leases = async {
        let place = any.other("tui_gateway.server:_persistence_for");
        let place = place.open("", [db], json!({})).await?;
        let found = async {
            let list = place
                .object()?
                .part_of("coordination.list_active_turn_lease_ids", ())
                .await?;
            let names = new("builtins:map", (any.other("builtins:str"), list), json!({}));
            any.function::<Vec<String>>("builtins:list", [names]).await
        };
        let found = found.await;
        place.leave(found).await
    };
    let leases = except(leases.await)?.unwrap_or_default();
    ids.extend(leases.into_iter().filter(|id| !id.is_empty()));
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, time: f64) -> Arc<Row> {
        let Value::Object(row) = json!({"id": id, "last_active": time}) else {
            unreachable!()
        };
        Arc::new(row)
    }

    #[test]
    fn a_cursor_belongs_to_one_project() {
        let cursor = Cursor::after(&row("a", 2.0), "p".to_owned(), "s");
        let text = Value::from(cursor.text());
        assert_eq!(Cursor::read(&text, "p"), Ok(cursor));
        let other = Cursor::read(&text, "q");
        assert_eq!(other, Err("cursor does not belong to this project"));
        assert_eq!(
            Cursor::read(&"#".into(), "p"),
            Err("invalid cursor encoding")
        );
    }
}
