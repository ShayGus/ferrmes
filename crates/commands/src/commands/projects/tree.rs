//! The tree of projects: each project has its repositories, a repository has a lane for each branch or folder, and a
//! lane has the chats. A chat belongs to the project that owns its folder. A repository that no project owns becomes a
//! project of its own, and all other chats are in the project "Home".
//!
//! The app keeps the names of the projects and of the lanes, so they must not change.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use regex::Regex;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{
    super::{loose::text, step::Step},
    paths::{self, last_name, names, title, with_name, without_end},
};
use crate::{
    python::{self, is_true, pattern, strip},
    rules::{Answer, HermesError, Rule, live::Live, values::Plain},
};

pub(super) const RULES: &[Rule] =
    &[
        Rule::flow("tui_gateway.project_tree:build_tree", &[], |call| {
            Box::pin(async move {
                let rows = |name| -> Option<Vec<Plain>> { call.get(name) };
                let world = World::of(&call);
                let wishes = Wishes {
                    previews: call.get("preview_limit")?,
                    has_rows: call.get("hydrate")?,
                    only: call.get("only_project_id")?,
                    counts_lanes: call.get("include_lane_counts")?,
                };
                let input = Input {
                    projects: maps(rows("projects")?)?,
                    chats: maps(rows("sessions")?)?.into_iter().map(Arc::new).collect(),
                    found: maps(
                        call.get::<Option<Vec<Plain>>>("discovered_repos")?
                            .unwrap_or_default(),
                    )?,
                };
                let tree = match build(&world, &input, &wishes).await {
                    Ok(tree) => tree,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let answer = Answer::from(Value::from(Plain(json!(tree))));
                let wants_order = !call.get::<Value>("collect_sessions")?.is_null();
                Some(if wants_order {
                    let ordered: Map<_, _> = tree
                        .ordered
                        .into_iter()
                        .map(|(id, rows)| (id, json!(rows)))
                        .collect();
                    answer.changes("collect_sessions", Value::from(Plain(ordered.into())))
                } else {
                    answer
                })
            })
        })
        .alone(),
    ];

/// A chat in the list, as the app reads it.
pub(super) type Row = Map<String, Value>;

const HOME: &str = "__no_project__";
const HOME_LABEL: &str = "Home";
const FIRST_BRANCH: &str = "main";
const TRUNKS: [&str; 4] = ["main", "master", "trunk", "develop"];

fn maps(values: Vec<Plain>) -> Option<Vec<Row>> {
    let maps = values.into_iter().map(|value| match value.0 {
        Value::Object(map) => Some(map),
        _ => None,
    });
    maps.collect()
}

/// What Git says about a folder: the main checkout, and the checkout of this folder.
#[derive(Clone, Deserialize)]
struct Checkout {
    repo_root: Option<String>,
    #[serde(default)]
    worktree_root: Option<String>,
    #[serde(default)]
    is_main: Value,
}

/// A question about a folder. Python gives the answer, and it holds for one tree.
struct Ask<'a, T> {
    ask: Live<'a>,
    known: Mutex<HashMap<String, T>>,
}

impl<'a, T: Clone + DeserializeOwned> Ask<'a, T> {
    fn new(ask: Live<'a>) -> Self {
        Self {
            ask,
            known: Mutex::default(),
        }
    }

    async fn of(&self, path: &str) -> Step<T> {
        let known = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = known().get(path) {
            return Ok(answer.clone());
        }
        let answer: T = self.ask.call("", [path]).await?;
        known().insert(path.to_owned(), answer.clone());
        Ok(answer)
    }
}

/// What the tree must know about the folders. Without a question, each folder exists and is good for a project.
pub(super) struct World<'a> {
    checkout: Option<Ask<'a, Option<Checkout>>>,
    is_bad_root: Option<Ask<'a, Value>>,
    is_bad_folder: Option<Ask<'a, Value>>,
    exists: Option<Ask<'a, Value>>,
}

impl<'a> World<'a> {
    fn of(call: &'a crate::rules::Call) -> Self {
        let given = |name| Live::optional(call, name);
        Self {
            checkout: given("resolve").map(Ask::new),
            is_bad_root: given("is_junk_root").map(Ask::new),
            is_bad_folder: given("is_junk_cwd").map(Ask::new),
            exists: given("exists").map(Ask::new),
        }
    }

    /// The folders of the computer that this gateway runs on.
    pub(super) fn here(any: &Live<'a>) -> Self {
        let ask = |name| Some(Ask::new(any.other(name)));
        Self {
            checkout: Some(Ask::new(any.other("tui_gateway.git_probe:resolve"))),
            is_bad_root: ask("tui_gateway.server:_is_repo_junk"),
            is_bad_folder: ask("tui_gateway.server:_is_session_cwd_junk"),
            exists: ask("os.path:isdir"),
        }
    }

    async fn checkout(&self, path: &str) -> Step<Option<Checkout>> {
        match &self.checkout {
            Some(ask) => ask.of(path).await,
            None => Ok(None),
        }
    }

    /// The main checkout of a folder. It is empty without one.
    async fn main(&self, path: &str) -> Step<Option<String>> {
        let main = self.checkout(path).await?;
        Ok(main
            .and_then(|main| main.repo_root)
            .filter(|root| !root.is_empty()))
    }

    async fn is_bad_root(&self, path: &str) -> Step<bool> {
        says(self.is_bad_root.as_ref(), path, false).await
    }

    async fn is_bad_folder(&self, path: &str) -> Step<bool> {
        says(self.is_bad_folder.as_ref(), path, false).await
    }

    async fn exists(&self, path: &str) -> Step<bool> {
        says(self.exists.as_ref(), path, true).await
    }
}

async fn says(ask: Option<&Ask<'_, Value>>, path: &str, without: bool) -> Step<bool> {
    match ask {
        Some(ask) => Ok(is_true(&ask.of(path).await?)),
        None => Ok(without),
    }
}

/// A text of a row without the space around it. It is `tui_gateway.project_tree:_field` of Hermes.
fn field<'r>(row: &'r Row, name: &str) -> &'r str {
    strip(row.get(name).and_then(Value::as_str).unwrap_or_default())
}

fn number(row: &Row, name: &str) -> Option<f64> {
    let value = row.get(name).filter(|value| is_true(value))?;
    python::number(value)
}

/// It is `tui_gateway.project_tree:_session_time` of Hermes.
fn time(row: &Row) -> f64 {
    let times = ["last_active", "started_at"].into_iter();
    times
        .filter_map(|name| number(row, name))
        .next()
        .unwrap_or_default()
}

/// Two chats with the same time have an order too, so that no page shows a chat twice.
/// It is `tui_gateway.project_tree:session_order_key` of Hermes.
pub(super) fn order(row: &Row) -> (f64, String) {
    (time(row), text(row.get("id").unwrap_or(&Value::Null)))
}

pub(super) fn compare(a: &(f64, String), b: &(f64, String)) -> Ordering {
    let time = a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal);
    time.then_with(|| a.1.cmp(&b.1))
}

/// The newest chat first.
fn newest_first(rows: &[Arc<Row>]) -> Vec<Arc<Row>> {
    let mut keyed: Vec<_> = rows.iter().map(|row| (order(row), row)).collect();
    keyed.sort_by(|(a, _), (b, _)| compare(b, a));
    keyed.into_iter().map(|(_, row)| Arc::clone(row)).collect()
}

/// It is `tui_gateway.project_tree:_last_active` of Hermes.
fn last_time(rows: &[Arc<Row>]) -> f64 {
    let times = rows.iter().map(|row| time(row));
    times.reduce(f64::max).unwrap_or_default()
}

fn ids(rows: &[Arc<Row>]) -> impl Iterator<Item = Value> {
    let ids = rows.iter().filter_map(|row| row.get("id"));
    ids.filter(|id| is_true(id)).cloned()
}

/// The repository and the lane of a chat. It is `tui_gateway.project_tree:_placement` of Hermes.
#[derive(Clone)]
struct Place {
    root: String,
    lane: String,
    label: String,
    path: String,
    is_main: bool,
    is_kanban: bool,
    is_git: bool,
}

impl Place {
    /// A lane of the main checkout. A chat without a branch counts for the first one.
    /// It is `tui_gateway.project_tree:_trunk_placement` of Hermes.
    fn of_branch(root: &str, branch: &str) -> Self {
        let branch = Some(strip(branch)).filter(|branch| !branch.is_empty());
        let branch = branch.unwrap_or(FIRST_BRANCH);
        Self {
            root: root.to_owned(),
            lane: paths::lane_of_branch(root, branch),
            label: branch.to_owned(),
            path: root.to_owned(),
            is_main: true,
            is_kanban: false,
            is_git: true,
        }
    }

    /// It is `tui_gateway.project_tree:_kanban_placement` of Hermes.
    fn of_kanban(root: &str, folder: &str) -> Self {
        Self {
            root: root.to_owned(),
            lane: paths::lane_of_kanban(root),
            label: "kanban".to_owned(),
            path: folder.to_owned(),
            is_main: false,
            is_kanban: true,
            is_git: true,
        }
    }

    /// Another checkout of the same repository. Its folder is the lane.
    fn of_checkout(root: String, folder: &str, label: &str) -> Self {
        Self {
            root,
            lane: folder.to_owned(),
            label: label.to_owned(),
            path: folder.to_owned(),
            is_main: false,
            is_kanban: false,
            is_git: true,
        }
    }

    /// What the path says when nobody knows a repository.
    /// It is `tui_gateway.project_tree:_place_by_heuristic` of Hermes.
    fn by_name(path: &str) -> Option<Self> {
        static OF_CHECKOUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(.+)-wt-(.+)$"));
        let last = last_name(path);
        if last.is_empty() {
            return None;
        }
        if let Some(folder) = paths::folder_of_kanban(path) {
            return Some(Self::of_kanban(&with_name(folder, ""), folder));
        }
        if let Some(parts) = OF_CHECKOUT.captures(last) {
            return Some(Self::of_checkout(
                with_name(path, &parts[1]),
                path,
                &parts[2],
            ));
        }
        // The lane is a folder and no branch, and the app must not change its branch.
        Some(Self {
            root: path.to_owned(),
            lane: paths::lane_of_branch(path, FIRST_BRANCH),
            label: last.to_owned(),
            path: path.to_owned(),
            is_main: true,
            is_kanban: false,
            is_git: false,
        })
    }

    /// It is `tui_gateway.project_tree:_place` of Hermes.
    async fn find(world: &World<'_>, folder: &str, branch: &str, kept: &str) -> Step<Option<Self>> {
        if let Some(checkout) = world.checkout(folder).await? {
            let root = checkout.repo_root.filter(|root| !root.is_empty());
            let here = checkout.worktree_root.filter(|here| !here.is_empty());
            if let (Some(root), Some(here)) = (root, here) {
                if paths::key(&here) == paths::key(&root) || is_true(&checkout.is_main) {
                    return Ok(Some(Self::of_branch(&root, branch)));
                }
                return Ok(Some(match paths::folder_of_kanban(&here) {
                    Some(tasks) => Self::of_kanban(&root, tasks),
                    None => Self::of_checkout(root, &here, title(&here)),
                }));
            }
        }
        // Git knows nothing now, but it knew the repository when the chat was written.
        if !kept.is_empty() {
            return Ok(Some(match paths::folder_of_kanban(folder) {
                Some(tasks) => Self::of_kanban(kept, tasks),
                None => Self::of_branch(kept, branch),
            }));
        }
        let near = near_repository(world, folder).await?;
        Ok(if near.is_empty() {
            Self::by_name(folder)
        } else {
            Some(Self::of_branch(&near, branch))
        })
    }
}

/// A checkout that is gone, such as `app-fix`, was next to its repository `app`. Each question starts Git, so there are
/// only a few. It is `tui_gateway.project_tree:_probe_sibling_worktree` of Hermes.
async fn near_repository(world: &World<'_>, folder: &str) -> Step<String> {
    const MOST: usize = 4;
    let mut questions = 0;
    let mut path = without_end(folder).to_owned();
    if world.checkout.is_none() {
        return Ok(String::new());
    }
    while !path.is_empty() && questions < MOST {
        let mut name = last_name(&path);
        while let Some((shorter, _)) = name.rsplit_once('-').filter(|_| questions < MOST) {
            name = shorter;
            questions += 1;
            if let Some(root) = world.main(&with_name(&path, name)).await? {
                return Ok(strip(&root).to_owned());
            }
        }
        path = with_name(&path, "");
    }
    Ok(String::new())
}

/// The places of the chats. Chats with the same folder, branch and repository have the same one.
/// It is `tui_gateway.project_tree:_placement_memo` of Hermes.
struct Places<'w, 'a> {
    world: &'w World<'a>,
    known: HashMap<[String; 3], Option<Place>>,
}

impl<'w, 'a> Places<'w, 'a> {
    fn new(world: &'w World<'a>) -> Self {
        Self {
            world,
            known: HashMap::new(),
        }
    }

    /// A chat without a folder and without a repository has none.
    /// It is `tui_gateway.project_tree:_place_session` of Hermes.
    async fn of(&mut self, row: &Row) -> Step<Option<Place>> {
        let key = ["cwd", "git_branch", "git_repo_root"].map(|name| field(row, name).to_owned());
        if let Some(place) = self.known.get(&key) {
            return Ok(place.clone());
        }
        let [folder, branch, root] = &key;
        let anchor = if folder.is_empty() { root } else { folder };
        let place = if anchor.is_empty() {
            None
        } else {
            Place::find(self.world, anchor, branch, root).await?
        };
        self.known.insert(key, place.clone());
        Ok(place)
    }
}

/// The main checkout of a chat. It is `tui_gateway.project_tree:_session_repo_root` of Hermes.
async fn repository(world: &World<'_>, row: &Row) -> Step<String> {
    let folder = field(row, "cwd");
    if !folder.is_empty()
        && let Some(root) = world.main(folder).await?
    {
        return Ok(root);
    }
    Ok(field(row, "git_repo_root").to_owned())
}

/// A branch or a folder of a repository, with its chats.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Lane {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: Option<String>,
    pub(super) is_main: bool,
    pub(super) is_kanban: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) is_git: Option<bool>,
    #[serde(rename = "sessions")]
    pub(super) chats: Vec<Arc<Row>>,
    #[serde(rename = "sessionCount", skip_serializing_if = "Option::is_none")]
    pub(super) count: Option<usize>,
}

impl Lane {
    fn home(chats: Vec<Arc<Row>>, is_git: Option<bool>, wishes: &Wishes) -> Self {
        let count = wishes.counts_lanes.then_some(chats.len());
        Self {
            id: HOME.to_owned(),
            label: HOME_LABEL.to_owned(),
            path: None,
            is_main: false,
            is_kanban: false,
            is_git,
            chats: if wishes.has_rows { chats } else { Vec::new() },
            count,
        }
    }

    /// The first branch is at the top and the kanban lane at the end. Between them, the newest lane is first.
    /// It is `tui_gateway.project_tree:_lane_sort_key` of Hermes.
    fn order(&self) -> (bool, bool, f64, String) {
        let label = self.label.to_lowercase();
        let is_trunk = self.is_main && TRUNKS.contains(&label.as_str());
        (!is_trunk, self.is_kanban, -last_time(&self.chats), label)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Repository {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: Option<String>,
    #[serde(rename = "groups")]
    pub(super) lanes: Vec<Lane>,
    #[serde(rename = "sessionCount")]
    pub(super) count: usize,
}

impl Repository {
    /// It is `tui_gateway.project_tree:_repo_node` of Hermes.
    fn new(root: String, label: String) -> Self {
        Self {
            id: root.clone(),
            label,
            path: Some(root),
            lanes: Vec::new(),
            count: 0,
        }
    }

    fn home(lane: Lane, count: usize) -> Self {
        Self {
            id: HOME.to_owned(),
            label: HOME_LABEL.to_owned(),
            path: None,
            lanes: vec![lane],
            count,
        }
    }
}

/// The order of the fields is the one of the answer to the app.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Project {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: Value,
    pub(super) color: Value,
    pub(super) icon: Value,
    pub(super) is_auto: bool,
    pub(super) is_no_project: bool,
    #[serde(rename = "sessionCount")]
    pub(super) count: usize,
    pub(super) last_active: f64,
    pub(super) total_tokens: Value,
    pub(super) total_cost_usd: Value,
    pub(super) repos: Vec<Repository>,
    #[serde(rename = "previewSessions")]
    pub(super) previews: Vec<Arc<Row>>,
    pub(super) session_ids: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) folders: Option<Vec<String>>,
}

impl Project {
    /// It is `tui_gateway.project_tree:_project_node` of Hermes.
    fn new(id: String, label: String, path: Value, chats: &[Arc<Row>], wishes: &Wishes) -> Self {
        let mut previews = newest_first(chats);
        previews.truncate(usize::try_from(wishes.previews).unwrap_or_default());
        Self {
            id,
            label,
            path,
            color: Value::Null,
            icon: Value::Null,
            is_auto: false,
            is_no_project: false,
            count: chats.len(),
            last_active: last_time(chats),
            total_tokens: tokens(chats),
            total_cost_usd: cost(chats),
            repos: Vec::new(),
            previews,
            session_ids: ids(chats).collect(),
            folders: None,
        }
    }

    /// Chats without a folder have no repository and one lane.
    /// It is `tui_gateway.project_tree:_home_project` of Hermes.
    fn home(chats: Vec<Arc<Row>>, wishes: &Wishes) -> Self {
        let id = HOME.to_owned();
        let mut home = Self::new(id, HOME_LABEL.to_owned(), Value::Null, &chats, wishes);
        home.is_no_project = true;
        home.repos = vec![Repository::home(
            Lane::home(chats, None, wishes),
            home.count,
        )];
        home
    }
}

fn tokens(chats: &[Arc<Row>]) -> Value {
    let names = ["input_tokens", "output_tokens"];
    let all = chats
        .iter()
        .flat_map(|row| names.iter().filter_map(|name| row.get(*name)));
    let (mut whole, mut part) = (0_i64, None);
    for value in all.filter(|value| is_true(value)) {
        match value.as_i64() {
            Some(value) => whole = whole.saturating_add(value),
            None => *part.get_or_insert(0.0) += python::number(value).unwrap_or_default(),
        }
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "Python adds a float in the same way"
    )]
    part.map_or_else(|| whole.into(), |part| (whole as f64 + part).into())
}

/// The sum of the prices, as `sum` of Python makes it: it keeps the part that each step loses.
fn cost(chats: &[Arc<Row>]) -> Value {
    if chats.is_empty() {
        return 0.into();
    }
    let (mut sum, mut lost) = (0.0_f64, 0.0_f64);
    for row in chats {
        let names = ["actual_cost_usd", "estimated_cost_usd"].into_iter();
        let price = names
            .filter_map(|name| number(row, name))
            .next()
            .unwrap_or_default();
        let next = sum + price;
        lost += if sum.abs() >= price.abs() {
            (sum - next) + price
        } else {
            (price - next) + sum
        };
        sum = next;
    }
    if lost.is_finite() { sum + lost } else { sum }.into()
}

/// Something with a label that a person must be able to tell from the others.
trait Labeled {
    fn label(&mut self) -> &mut String;
    fn path(&self) -> Option<&str>;
}

impl Labeled for Lane {
    fn label(&mut self) -> &mut String {
        &mut self.label
    }
    fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }
}

impl Labeled for Repository {
    fn label(&mut self) -> &mut String {
        &mut self.label
    }
    fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }
}

impl Labeled for Project {
    fn label(&mut self) -> &mut String {
        &mut self.label
    }
    fn path(&self) -> Option<&str> {
        self.path.as_str()
    }
}

/// Things with the same label get so many folders before it that each label is another one.
/// It is `tui_gateway.project_tree:_disambiguate_labels` of Hermes.
fn tell_apart<'t, T: Labeled + 't>(things: impl Iterator<Item = &'t mut T>) {
    let mut same: HashMap<String, Vec<(&mut T, String)>> = HashMap::new();
    for thing in things {
        let path = thing.path().unwrap_or_default().to_owned();
        if !path.is_empty() {
            same.entry(thing.label().clone())
                .or_default()
                .push((thing, path));
        }
    }
    for mut group in same.into_values().filter(|group| group.len() > 1) {
        let folders = |path: &str| -> Vec<String> {
            let mut names: Vec<_> = names(path).map(str::to_owned).collect();
            names.pop();
            names
        };
        let folders: Vec<_> = group.iter().map(|(_, path)| folders(path)).collect();
        let deepest = folders.iter().map(Vec::len).max().unwrap_or_default();
        for depth in 1..=deepest {
            let mut labels = HashSet::new();
            for ((thing, path), folders) in group.iter_mut().zip(&folders) {
                let near = folders[folders.len().saturating_sub(depth)..].join("/");
                let last = title(path);
                let label = if near.is_empty() {
                    last.to_owned()
                } else {
                    format!("{near}/{last}")
                };
                labels.insert(label.clone());
                *thing.label() = label;
            }
            if labels.len() == group.len() {
                break;
            }
        }
    }
}

/// The repositories of these chats. With `keeps_all`, chats without a folder get a lane of their own.
/// It is `tui_gateway.project_tree:_build_repos` of Hermes.
async fn repositories(
    world: &World<'_>,
    chats: &[Arc<Row>],
    keeps_all: bool,
    wishes: &Wishes,
) -> Step<Vec<Repository>> {
    let mut places = Places::new(world);
    let mut lanes: Vec<(Lane, Place)> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut others = Vec::new();
    for row in chats {
        let Some(place) = places.of(row).await? else {
            others.push(Arc::clone(row));
            continue;
        };
        let at = *known
            .entry(paths::lane_key(&place.lane))
            .or_insert_with(|| {
                let lane = Lane {
                    id: place.lane.clone(),
                    label: place.label.clone(),
                    path: Some(place.path.clone()),
                    is_main: place.is_main,
                    is_kanban: place.is_kanban,
                    is_git: Some(place.is_git),
                    chats: Vec::new(),
                    count: None,
                };
                lanes.push((lane, place));
                lanes.len() - 1
            });
        lanes[at].0.chats.push(Arc::clone(row));
    }
    let mut all: Vec<Repository> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for (mut lane, place) in lanes {
        lane.chats = newest_first(&lane.chats);
        lane.count = wishes.counts_lanes.then_some(lane.chats.len());
        let at = *known.entry(paths::key(&place.root)).or_insert_with(|| {
            let label = title(&place.root).to_owned();
            all.push(Repository::new(place.root, label));
            all.len() - 1
        });
        all[at].count += lane.chats.len();
        all[at].lanes.push(lane);
    }
    for repository in &mut all {
        let mut keyed: Vec<_> = repository
            .lanes
            .drain(..)
            .map(|lane| (lane.order(), lane))
            .collect();
        keyed.sort_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(Ordering::Equal));
        repository.lanes = keyed.into_iter().map(|(_, lane)| lane).collect();
        tell_apart(repository.lanes.iter_mut());
        if !wishes.has_rows {
            repository
                .lanes
                .iter_mut()
                .for_each(|lane| lane.chats.clear());
        }
    }
    tell_apart(all.iter_mut());
    if keeps_all && !others.is_empty() {
        let count = others.len();
        let lane = Lane::home(newest_first(&others), Some(false), wishes);
        all.push(Repository::home(lane, count));
    }
    Ok(all)
}

fn folders(project: &Row) -> impl Iterator<Item = &Row> {
    let folders = project.get("folders").and_then(Value::as_array);
    folders.into_iter().flatten().filter_map(Value::as_object)
}

/// Each folder of a project shows as a repository, also without a chat.
/// It is `tui_gateway.project_tree:_seed_folder_repos` of Hermes.
async fn add_folders(world: &World<'_>, all: &mut Vec<Repository>, project: &Row) -> Step<()> {
    let known = all
        .iter()
        .flat_map(|one| [Some(&one.id), one.path.as_ref()]);
    let known = known.flatten().filter(|path| !path.is_empty());
    let mut known: HashSet<_> = known.map(|path| paths::key(path)).collect();
    let before = all.len();
    for folder in folders(project) {
        let path = field(folder, "path");
        if path.is_empty() {
            continue;
        }
        let root = world.main(path).await?;
        let root = root.unwrap_or_else(|| without_end(path).to_owned());
        let key = paths::key(&root);
        if key.is_empty() || !known.insert(key) {
            continue;
        }
        let label = title(&root).to_owned();
        all.push(Repository::new(root, label));
    }
    if all.len() != before {
        tell_apart(all.iter_mut());
    }
    Ok(())
}

/// Which project owns a folder. It is `tui_gateway.project_tree:_FolderIndex.__init__` of Hermes.
struct Owners<'p> {
    folders: HashMap<String, (&'p Row, usize)>,
}

impl<'p> Owners<'p> {
    fn new(projects: &[&'p Row]) -> Self {
        let mut all = HashMap::new();
        for project in projects {
            for folder in folders(project) {
                let path = folder
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let parts = paths::parts(path);
                if !parts.is_empty() {
                    let depth = parts.len();
                    all.entry(parts.join("/")).or_insert((*project, depth));
                }
            }
        }
        Self { folders: all }
    }

    /// The project with the nearest folder above this path, and how deep it is.
    /// It is `tui_gateway.project_tree:_FolderIndex.match` of Hermes.
    fn of(&self, path: &str) -> Option<(&'p Row, usize)> {
        let parts = paths::parts(path);
        let mut above = (1..=parts.len()).rev();
        above.find_map(|end| self.folders.get(&parts[..end].join("/")).copied())
    }

    /// It is `tui_gateway.project_tree:_project_for_session` of Hermes.
    async fn of_chat(&self, world: &World<'_>, row: &Row) -> Step<Option<&'p Row>> {
        let root = repository(world, row).await?;
        let here = self.of(field(row, "cwd"));
        let there = self.of(&root);
        Ok(match (here, there) {
            // The folder of the chat wins when both are as deep.
            (Some(here), Some(there)) if there.1 > here.1 => Some(there.0),
            (here, there) => here.or(there).map(|(project, _)| project),
        })
    }
}

/// What goes into a tree.
pub(super) struct Input {
    pub(super) projects: Vec<Row>,
    pub(super) chats: Vec<Arc<Row>>,
    /// The repositories that a search found.
    pub(super) found: Vec<Row>,
}

/// How the tree must look.
pub(super) struct Wishes {
    /// How many chats each project shows.
    pub(super) previews: i64,
    /// Whether each lane has its chats.
    pub(super) has_rows: bool,
    /// The only project that is wanted.
    pub(super) only: Option<String>,
    pub(super) counts_lanes: bool,
}

#[derive(Serialize)]
pub(super) struct Tree {
    pub(super) projects: Vec<Project>,
    #[serde(rename = "scoped_session_ids")]
    pub(super) claimed: Vec<Value>,
    /// All chats of each project, the newest first.
    #[serde(skip)]
    pub(super) ordered: Vec<(String, Vec<Arc<Row>>)>,
}

impl Tree {
    fn claim(&mut self, id: &str, chats: &[Arc<Row>]) {
        self.claimed.extend(ids(chats));
        self.order(id, chats);
    }

    fn order(&mut self, id: &str, chats: &[Arc<Row>]) {
        self.ordered.push((id.to_owned(), newest_first(chats)));
    }
}

fn id_of(project: &Row) -> Step<&str> {
    let id = project.get("id").and_then(Value::as_str);
    id.ok_or_else(|| HermesError::new("builtins:KeyError", "id"))
}

/// It is `tui_gateway.project_tree:build_tree` of Hermes.
pub(super) async fn build(world: &World<'_>, input: &Input, wishes: &Wishes) -> Step<Tree> {
    let projects = input.projects.iter();
    let is_open = |project: &&Row| !project.get("archived").is_some_and(is_true);
    let projects: Vec<&Row> = projects.filter(is_open).collect();
    let mut known = HashSet::new();
    for project in &projects {
        known.insert(id_of(project)?);
    }
    let owners = Owners::new(&projects);
    let mut owned: HashMap<&str, Vec<Arc<Row>>> = HashMap::new();
    let (mut free, mut loose) = (Vec::new(), Vec::new());
    for row in &input.chats {
        // A person put the chat into a project, or with an empty text into none.
        let chosen = row.get("project_id").and_then(Value::as_str);
        let owner = match chosen {
            Some("") => {
                loose.push(Arc::clone(row));
                continue;
            }
            Some(chosen) if known.contains(chosen) => Some(chosen),
            _ if projects.is_empty() => None,
            _ => owners.of_chat(world, row).await?.map(id_of).transpose()?,
        };
        let list = owner.map_or(&mut free, |owner| owned.entry(owner).or_default());
        list.push(Arc::clone(row));
    }
    let mut tree = Tree {
        projects: Vec::new(),
        claimed: Vec::new(),
        ordered: Vec::new(),
    };
    for project in &projects {
        let id = id_of(project)?;
        let chats = owned.remove(id).unwrap_or_default();
        if wishes.only.as_ref().is_some_and(|only| only != id) {
            tree.claimed.extend(ids(&chats));
            continue;
        }
        tree.claim(id, &chats);
        let known = |name| project.get(name).cloned().unwrap_or_default();
        let label = known("name")
            .as_str()
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned();
        let mut node = Project::new(id.to_owned(), label, known("primary_path"), &chats, wishes);
        node.repos = repositories(world, &chats, true, wishes).await?;
        add_folders(world, &mut node.repos, project).await?;
        (node.color, node.icon) = (known("color"), known("icon"));
        let folders = folders(project).map(|folder| field(folder, "path"));
        let folders = folders.filter(|path| !path.is_empty());
        node.folders = Some(folders.map(str::to_owned).collect());
        tree.projects.push(node);
    }
    let is_home = wishes.only.as_ref().is_none_or(|only| only == HOME);
    if !is_home && !tree.projects.is_empty() {
        return Ok(tree);
    }
    let (groups, mut home) = by_repository(world, &free).await?;
    home.append(&mut loose);
    let mut seen = HashSet::new();
    for (root, chats) in groups {
        let key = paths::key(&root);
        let repos = repositories(world, &chats, false, wishes).await?;
        let own = repos.iter().find(|one| {
            let path = if one.id.is_empty() {
                one.path.as_deref().unwrap_or_default()
            } else {
                &one.id
            };
            paths::key(path) == key
        });
        let Some(count) = own.map(|own| own.count) else {
            home.extend(chats);
            continue;
        };
        seen.insert(key);
        tree.claim(&root, &chats);
        let label = title(&root).to_owned();
        let mut node = Project::new(root.clone(), label, root.into(), &chats, wishes);
        (node.count, node.repos, node.is_auto) = (count, repos, true);
        tree.projects.push(node);
    }
    add_found(world, &mut tree, &input.found, &mut seen, &owners, wishes).await?;
    tell_apart(tree.projects.iter_mut().filter(|project| project.is_auto));
    if !home.is_empty() {
        let home = newest_first(&home);
        tree.claim(HOME, &home);
        tree.projects.insert(0, Project::home(home, wishes));
    }
    if let Some(only) = &wishes.only {
        tree.projects.retain(|project| project.id == *only);
        tree.projects.truncate(1);
    }
    Ok(tree)
}

type Groups = Vec<(String, Vec<Arc<Row>>)>;

/// The chats that no project owns, by their repository or folder, and those without one.
/// It is `tui_gateway.project_tree:_auto_buckets` of Hermes.
async fn by_repository(world: &World<'_>, chats: &[Arc<Row>]) -> Step<(Groups, Vec<Arc<Row>>)> {
    let mut places = Places::new(world);
    let mut groups: Groups = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut home = Vec::new();
    for row in chats {
        let mut root = repository(world, row).await?;
        let folder = field(row, "cwd");
        if !root.is_empty() {
            // A repository that is gone does not come back as a project.
            if world.is_bad_root(&root).await? || !world.exists(&root).await? {
                root.clear();
            }
        } else if !folder.is_empty()
            && !world.is_bad_folder(folder).await?
            && let Some(place) = places.of(row).await?
            && world.exists(&place.root).await?
        {
            root = place.root;
        }
        let key = paths::key(&root);
        if key.is_empty() {
            home.push(Arc::clone(row));
            continue;
        }
        let at = *known.entry(key).or_insert_with(|| {
            groups.push((root, Vec::new()));
            groups.len() - 1
        });
        groups[at].1.push(Arc::clone(row));
    }
    Ok((groups, home))
}

/// The repositories that a search found and that have no chat.
async fn add_found(
    world: &World<'_>,
    tree: &mut Tree,
    found: &[Row],
    seen: &mut HashSet<String>,
    owners: &Owners<'_>,
    wishes: &Wishes,
) -> Step<()> {
    for repository in found {
        let path = field(repository, "root");
        if path.is_empty() {
            continue;
        }
        let root = world.main(path).await?;
        let root = root.unwrap_or_else(|| path.to_owned());
        let key = paths::key(&root);
        if seen.contains(&key) || world.is_bad_root(&root).await? || owners.of(&root).is_some() {
            continue;
        }
        seen.insert(key);
        let label = repository.get("label").and_then(Value::as_str);
        let label = label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| title(&root));
        let label = label.to_owned();
        tree.order(&root, &[]);
        let own = Repository::new(root.clone(), label.clone());
        let mut node = Project::new(root.clone(), label, root.into(), &[], wishes);
        let count = repository.get("sessions").and_then(python::whole_number);
        node.count = usize::try_from(count.unwrap_or_default()).unwrap_or_default();
        node.last_active = number(repository, "last_active").unwrap_or_default();
        (node.repos, node.is_auto) = (vec![own], true);
        tree.projects.push(node);
    }
    Ok(())
}
