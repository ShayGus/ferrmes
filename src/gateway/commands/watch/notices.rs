//! Which chats of a profile changed since the last message, with a number for each message of a profile.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::step::{Step, is_a},
    rules::{Rule, live::Live, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.change_notice_log:diff_profile_sessions",
        |call| {
            let [before, after] = ["before", "after"].map(|name| Live::optional(&call, name));
            let log = Live::argument(&call, "log");
            compare(&log, &call.get::<String>("profile")?, before, after).await
        }
    ),
    function!(
        "tui_gateway.change_notice_log:seed_session_baseline",
        |call| { seed(&Live::argument(&call, "sig")).await }
    ),
    function!(
        "tui_gateway.change_notice_log:_read_session_window",
        |call| {
            let any = Live::name(&call, "persistence_assembly:open_persistence_reader");
            let ids = Live::argument(&call, "tracked_ids");
            let since: Option<i64> = call.get("since_revision")?;
            let most = (call.get("busy_timeout_s")?, call.get("max_rows")?);
            read_window(&any, call.get("db_path")?, &json!(ids), since, most)
                .await
                .map(|window| json!(window))
        }
    ),
    function!(
        "tui_gateway.change_notice_log:ProfileSessionSig.inherit_baseline",
        |call| {
            let (state, old) = (Live::argument(&call, "self"), Live::argument(&call, "prev"));
            inherit(&state, &old).await
        }
    ),
    Rule::plain(
        "tui_gateway.change_notice_log:_is_mtime_fallback",
        &[],
        |call| Some(is_of_time(&call.get("sig")?).into()),
    ),
    Rule::plain(
        "tui_gateway.change_notice_log:_revision_cookie",
        &[],
        |call| Some(cookie(&call.get("sig")?).into()),
    ),
    function!(
        "tui_gateway.change_notice_log:_requires_full_refresh",
        |call| {
            let any = Live::name(&call, "builtins:dict");
            let mut states = [None, None];
            for (state, name) in states.iter_mut().zip(["before", "after"]) {
                *state = match Live::optional(&call, name) {
                    Some(live) => Some(State::of(&live).await.ok()?),
                    None => None,
                };
            }
            let [before, after] = &states;
            let has_rows = match any.given_or_none("before") {
                Some(before) => before.child("fingerprints").await,
                None => Ok(None),
            };
            has_rows.map(|rows| rows.is_none() || needs_all(before.as_ref(), after.as_ref()))
        }
    ),
    Rule::plain(
        "tui_gateway.change_notice_log:_has_lineage_transition",
        &[],
        |call| {
            let changed: Vec<String> = call.get("changed_ids")?;
            let changed: Vec<_> = changed.iter().collect();
            let (before, after) = (call.get("before_fps")?, call.get("after_fps")?);
            Some(moves_on(&changed, &before, &after).into())
        },
    ),
    function!(
        "tui_gateway.change_notice_log:ChangeNoticeLog._bump_counter",
        |call| {
            let numbers = Live::argument(&call, "table");
            next(&numbers, &call.get::<Value>("key")?).await
        }
    ),
    function!(
        "tui_gateway.change_notice_log:ChangeNoticeLog.next_sessions_seq",
        |call| {
            number(
                &Live::argument(&call, "self"),
                "_sessions_seq",
                &call.get("profile")?,
            )
            .await
        }
    ),
    function!(
        "tui_gateway.change_notice_log:ChangeNoticeLog.next_projects_seq",
        |call| {
            number(
                &Live::argument(&call, "self"),
                "_projects_seq",
                &call.get("profile")?,
            )
            .await
        }
    ),
];

/// More rows than this are too many to compare. The newest ones count.
const MOST_ROWS: u32 = 10_000;
/// More changed chats than this give one message to read the whole list again.
const MOST_CHANGES: usize = 64;

async fn next(numbers: &Live<'_>, profile: &Value) -> Step<i64> {
    let last: i64 = numbers.call("get", (profile, 0)).await?;
    let next = last.saturating_add(1);
    numbers.put("", profile, next).await?;
    Ok(next)
}

/// The number of the next message about this profile. It never starts again while the program runs.
async fn number(log: &Live<'_>, numbers: &'static str, profile: &Value) -> Step<i64> {
    log.hold("_lock", async {
        next(&log.part(numbers).await?, profile).await
    })
    .await
}

/// What a state of the list looks like, without its rows.
struct State {
    file: Value,
    sign: Value,
}

impl State {
    async fn of(state: &Live<'_>) -> Step<Self> {
        let (file, sign) = (state.field("db_identity").await?, state.field("sig").await?);
        Ok(Self { file, sign })
    }
}

fn items(value: &Value) -> Option<&Vec<Value>> {
    value.get("$tuple")?.as_array()
}

fn is_of_time(sign: &Value) -> bool {
    items(sign).is_some_and(|items| items.first().is_some_and(|tag| tag == "mtime-fallback"))
}

/// The mark of the database in a state that counts its changes.
fn cookie(sign: &Value) -> Option<i64> {
    match items(sign)?.as_slice() {
        [tag, _, count] if tag == "revision" => match items(count)?.as_slice() {
            [_, cookie] => cookie.as_i64(),
            _ => None,
        },
        _ => None,
    }
}

/// Whether only a look at the whole list helps: there is no comparison, or it is another database.
fn needs_all(before: Option<&State>, after: Option<&State>) -> bool {
    let (Some(before), Some(after)) = (before, after) else {
        return true;
    };
    let is_other_file = !before.file.is_null() && after.file != before.file;
    let cookies = (cookie(&before.sign), cookie(&after.sign));
    let is_other_copy = matches!(cookies, (Some(old), Some(new)) if old != new);
    is_of_time(&after.sign) || after.sign.is_null() || is_other_file || is_other_copy
}

type Rows = Map<String, Value>;

fn field<'a>(row: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    row?.get("f")?.get(name)
}

/// Whether a chat went on in a new one, or a new chat has a parent.
fn moves_on(changed: &[&String], before: &Rows, after: &Rows) -> bool {
    changed.iter().any(|id| {
        let (old, new) = (before.get(*id), after.get(*id));
        let is_packed = |row| field(row, "end_reason").is_some_and(|end| end == "compression");
        let has_parent = field(new, "parent_session_id").is_some_and(|parent| parent != "");
        (is_packed(new) && !is_packed(old)) || (old.is_none() && has_parent)
    })
}

async fn inherit(state: &Live<'_>, old: &Live<'_>) -> Step<Value> {
    for name in ["fingerprints", "revision", "truncated"] {
        state.set(name, old.child(name).await?).await?;
    }
    Ok(Value::Null)
}

/// The rows of a list that nobody can read are `None`.
async fn read_window<'a>(
    open: &Live<'a>,
    path: Option<HermesPath>,
    ids: &Value,
    since: Option<i64>,
    (patience, most): (f64, u32),
) -> Step<Option<Live<'a>>> {
    let Some(path) = path.filter(|path| path.path.is_file()) else {
        let class = "persistence.housekeeping.maintenance:SessionChangeWindow";
        let none = json!({});
        return Ok(Some(
            open.other(class).part_of("", (&none, &none, false)).await?,
        ));
    };
    let read = async {
        let named = json!({"patience_s": patience, "record_init_error": false});
        let store = open.open("", [path], named).await?;
        let named = json!({
            "max_rows": most, "named_ids": ids, "since_revision": since, "max_outside": MOST_CHANGES,
            "busy_timeout_s": patience,
        });
        let window = match store.object() {
            Ok(store) => {
                let read = "maintenance.session_change_window";
                store.make_named(read, (), named).await
            }
            Err(error) => Err(error),
        };
        store.leave(window).await
    };
    let known = [
        "persistence.core.errors:PersistenceError",
        "hermes_cli.sqlite_safe_read:UntrackableConnectionError",
        "builtins:OSError",
        "builtins:ValueError",
        "hermes_cli.config_backend:ConfigBackendUnavailable",
    ];
    match read.await {
        Err(error) if is_a(open, &error, &known).await? => Ok(None),
        window => window,
    }
}

const QUICK: (f64, u32) = (0.05, MOST_ROWS);

/// Takes the rows of a window as the new comparison.
async fn keep(state: &Live<'_>, window: Option<&Live<'_>>) -> Step<Option<Window>> {
    let Some(live) = window else {
        for (name, value) in [("fingerprints", Value::Null), ("revision", Value::Null)] {
            state.set(name, value).await?;
        }
        state.set("truncated", false).await?;
        return Ok(None);
    };
    let window = Window::of(live).await?;
    state.set("fingerprints", live.part("rows").await?).await?;
    state.set("revision", &window.count).await?;
    state.set("truncated", window.has_more).await?;
    Ok(Some(window))
}

async fn seed(state: &Live<'_>) -> Step<Value> {
    if state.child("sig").await?.is_none() {
        keep(state, None).await?;
        state.set("fingerprints", json!({})).await?;
        return Ok(Value::Null);
    }
    let open = state.other("persistence_assembly:open_persistence_reader");
    let none = json!({"$tuple": []});
    let window = read_window(&open, state.field("db_path").await?, &none, None, QUICK).await?;
    keep(state, window.as_ref()).await?;
    Ok(Value::Null)
}

/// What one look at a list found.
struct Window {
    rows: Rows,
    outside: Option<Rows>,
    has_more: bool,
    count: Value,
    touched: Option<Vec<String>>,
}

impl Window {
    async fn of(window: &Live<'_>) -> Step<Self> {
        let touched = match window.child("touched").await? {
            Some(touched) => Some(window.function("builtins:list", [touched]).await?),
            None => None,
        };
        Ok(Self {
            rows: dict(window.child("rows").await?).await?.unwrap_or_default(),
            outside: dict(window.child("outside").await?).await?,
            has_more: window.field("overflow").await?,
            count: window.field("revision").await?,
            touched,
        })
    }
}

/// A mapping of any class.
async fn dict(rows: Option<Live<'_>>) -> Step<Option<Rows>> {
    match rows {
        Some(rows) => rows.function("builtins:dict", [&rows]).await.map(Some),
        None => Ok(None),
    }
}

/// The message about this profile. `None` is no change that anybody can see.
async fn compare(
    log: &Live<'_>,
    profile: &str,
    before: Option<Live<'_>>,
    after: Option<Live<'_>>,
) -> Step<Option<Value>> {
    let mut old = None;
    if let Some(before) = &before {
        let rows = before.child("fingerprints").await?;
        let was_more: bool = before.field("truncated").await?;
        let since: Option<i64> = before.field("revision").await?;
        old = Some((State::of(before).await?, dict(rows).await?, was_more, since));
    }
    let (mut window, mut new_state) = (None, None);
    if let Some(after) = &after {
        let open = log.other("persistence_assembly:open_persistence_reader");
        let rows = match &before {
            Some(before) => before.child("fingerprints").await?,
            None => None,
        };
        let has_rows = matches!(&old, Some((_, Some(rows), ..)) if !rows.is_empty());
        let ids = rows.filter(|_| has_rows);
        let ids = ids.map_or_else(|| json!({"$tuple": []}), |rows| json!(rows));
        let since = old.as_ref().and_then(|(.., since)| *since);
        let found = read_window(&open, after.field("db_path").await?, &ids, since, QUICK).await?;
        window = keep(after, found.as_ref()).await?;
        new_state = Some(State::of(after).await?);
    }
    let change = match (&old, &window) {
        (Some((state, Some(rows), was_more, _)), Some(window))
            if !needs_all(Some(state), new_state.as_ref()) =>
        {
            let sees_all = window.touched.is_some()
                && cookie(&state.sign).is_some()
                && new_state
                    .as_ref()
                    .is_some_and(|new| cookie(&new.sign).is_some());
            let can_compare = window.has_more == *was_more && (!window.has_more || sees_all);
            if can_compare {
                changes(rows, window)
            } else {
                Change::All
            }
        }
        _ => Change::All,
    };
    let mut told = match change {
        Change::Nothing => return Ok(None),
        Change::All => json!({"profile": profile, "full_refresh": true, "tree_changed": true}),
        Change::Some(told) => told,
    };
    told["profile"] = profile.into();
    told["seq"] = log.call("next_sessions_seq", [profile]).await?;
    Ok(Some(told))
}

enum Change {
    Nothing,
    All,
    Some(Value),
}

fn changes(old: &Rows, window: &Window) -> Change {
    let Some(outside) = &window.outside else {
        return Change::All;
    };
    let mut now = outside.clone();
    now.extend(window.rows.clone());
    let changed: BTreeSet<_> = now
        .iter()
        .filter(|(id, row)| old.get(*id) != Some(row))
        .map(|(id, _)| id)
        .collect();
    let known = old.keys().chain(window.touched.iter().flatten());
    let deleted: BTreeSet<_> = known.filter(|id| !now.contains_key(*id)).collect();
    if changed.is_empty() && deleted.is_empty() {
        return Change::Nothing;
    }
    let changed: Vec<_> = changed.into_iter().collect();
    if changed.len() + deleted.len() > MOST_CHANGES || moves_on(&changed, old, &now) {
        return Change::All;
    }
    let has_moved = |id: &&&String| {
        let [old, new] = [old.get(**id), now.get(**id)].map(|row| field(row, "placement"));
        old != new
    };
    let mut told = json!({
        "profile": null, "seq": null, "full_refresh": false,
        "tree_changed": !deleted.is_empty() || changed.iter().any(|id| has_moved(&id)),
    });
    if !changed.is_empty() {
        told["session_ids"] = json!(changed);
    }
    if !deleted.is_empty() {
        told["deleted_ids"] = json!(deleted);
    }
    Change::Some(told)
}
