//! `subagent.roster`: which chats still have a helper agent or a program that works. A client shows it in the list of
//! the chats, also for a chat that is not open.

use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    super::{
        loose::{Items, to_text},
        step::{Step, each, new},
    },
    Request,
};
use crate::rules::{
    Rule,
    live::Live,
    values::{Plain, Set, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_subagents:_live_work_snapshot",
        |call| {
            let helpers = "agent.subagents.registry:_active_subagents_lock";
            working(&Live::name(&call, helpers))
                .await
                .map(|items| json!(Tuple { items }))
        }
    ),
    function!("tui_gateway.methods_subagents:_route_namespaces", |call| {
        let near = Live::name(&call, KEY_PART);
        let names = namespaces(&near, Live::optional(&call, "profile_home"));
        names.await.map(|items| {
            json!(Set {
                items,
                is_frozen: false
            })
        })
    }),
    function!("tui_gateway.methods_subagents:_stored_owner", |call| {
        let Tuple { items: (id, route) } = call.get("owner_ids")?;
        let owner = Owner { id, route };
        let known: Items<String> = call.get("namespaces")?;
        owner
            .find(&Live::argument(&call, "db"), &known.into_vec())
            .await
    }),
    function!("tui_gateway.methods_subagents:_.subagent.roster", |call| {
        roster(&Request::of(&call)?).await
    }),
];

const KEY_PART: &str = "gateway.session:_session_key_namespace";

/// A helper agent that a chat started: the chat, the home of its profile, its number, its task, its state and its
/// start.
type Helper = Tuple<(String, Option<String>, String, String, Value, f64)>;

/// What says which chat a piece of work belongs to.
#[derive(Serialize)]
struct Owner {
    /// The number of the chat. It is empty for a program of a chat that was not saved then.
    id: String,
    /// The key of the chat, such as `agent:main:telegram:5`.
    route: String,
}

/// The helper agents and the programs that work now. Another thread can start or end one at any time.
async fn working(helpers: &Live<'_>) -> Step<(Vec<Helper>, Vec<Tuple<(String, String)>>)> {
    let found = helpers.hold("", working_helpers(helpers)).await?;
    let registry = helpers.other("terminal_backends.process_registry:process_registry");
    let mut programs = Vec::new();
    for entry in registry.call::<Vec<Value>>("list_sessions", ()).await? {
        let Some(program) = registry.make("get", [&entry["session_id"]]).await? else {
            continue;
        };
        let has_ended: Option<Value> = program.known_field("exited").await?;
        if has_ended.as_ref().is_none_or(is_true) {
            continue;
        }
        let text = async |name: &str| {
            let value: Option<Value> = program.known_field(name).await?;
            Step::Ok(value.filter(is_true).as_ref().map_or_default(to_text))
        };
        programs.push(Tuple {
            items: (text("parent_session_id").await?, text("session_key").await?),
        });
    }
    Ok((found, programs))
}

/// Only the helpers that a chat itself started, not the helpers of a helper.
async fn working_helpers(near: &Live<'_>) -> Step<Vec<Helper>> {
    let all = near.other("agent.subagents.registry:_active_subagents");
    let numbers: Vec<Value> = near.function("builtins:list", [&all]).await?;
    let rows = all.part_of("values", ()).await?;
    let rows = near.other("builtins:list").part_of("", [rows]).await?;
    let get = async |rows: &Live<'_>, name: &str| {
        let get = near.other("operator:methodcaller");
        let get = get.part_of("", ("get", name)).await?;
        each(&get, rows).await?.field::<Vec<Value>>("").await
    };
    let is_direct: Vec<_> = get(&rows, "depth")
        .await?
        .iter()
        .map(|depth| !is_true(depth))
        .collect();
    if !is_direct.contains(&true) {
        return Ok(Vec::new());
    }
    let direct = new("itertools:compress", (&rows, &is_direct), json!({}));
    let rows = near.other("builtins:list").part_of("", [direct]).await?;
    let numbers = numbers.into_iter().zip(is_direct);
    let numbers = numbers.filter_map(|(number, is_direct)| is_direct.then_some(number));
    let chats = get(&rows, "owner_agent_session_id").await?;
    let homes = get(&rows, "owner_profile_home").await?;
    let own_numbers = get(&rows, "subagent_id").await?;
    let tasks = get(&rows, "goal_preview").await?;
    let states = get(&rows, "status").await?;
    let start = near.other("operator:itemgetter");
    let start = start.part_of("", ["started_at"]).await?;
    let starts: Vec<f64> = each(&start, &rows).await?.field("").await?;
    let text = |value: &Value| {
        if is_true(value) {
            to_text(value)
        } else {
            String::new()
        }
    };
    let own = |(row, number): (usize, Value)| {
        let number = Some(&own_numbers[row])
            .filter(|own| is_true(own))
            .unwrap_or(&number);
        let task = tasks[row].as_str().unwrap_or_default();
        Tuple {
            items: (
                text(&chats[row]),
                homes[row].as_str().map(str::to_owned),
                to_text(number),
                task.to_owned(),
                states[row].clone(),
                starts[row],
            ),
        }
    };
    Ok(numbers.enumerate().map(own).collect())
}

/// The second parts of a key that a chat of this profile can have. The keys of old chats begin with `agent:main` too,
/// so only the one profile of a program that has no others can take them.
async fn namespaces(near: &Live<'_>, home: Option<Live<'_>>) -> Step<Vec<String>> {
    let is_first = home.is_none();
    let home = match home {
        Some(home) if home.is_true().await? => home,
        _ => near.other("tui_gateway.server:_hermes_home"),
    };
    let name = "gateway.session_authorities:served_profile_name";
    let name: Value = near.function(name, [home]).await?;
    let own: String = near.call("", [name]).await?;
    let own = own.split_once(':').map_or("", |(_, own)| own);
    let mut names = vec![own.to_owned()];
    let others = near.other("tui_gateway.server:_served_profile_homes");
    if own != "main" && is_first && !others.is_true().await? {
        names.push("main".to_owned());
    }
    Ok(names)
}

impl Owner {
    /// The chat in this database that the work belongs to, or an empty text for a chat of another profile.
    ///
    /// A key can be the same in two profiles. So it counts only for work without a number, and only with a name of
    /// this profile.
    async fn find(&self, store: &Live<'_>, names: &[String]) -> Step<String> {
        if !self.id.is_empty() {
            let found = store.make("sessions.get", [&self.id]).await?;
            return Ok(found.map(|_| self.id.clone()).unwrap_or_default());
        }
        let parts: Vec<_> = self.route.split(':').collect();
        let ["agent", name, app, ..] = parts[..] else {
            return Ok(String::new());
        };
        if !names.iter().any(|known| known == name) {
            return Ok(String::new());
        }
        let named = json!({"source": app, "session_key": self.route});
        let find = "routing.latest_session_for_peer";
        let Some(found) = store.make_named(find, (), named).await? else {
            return Ok(String::new());
        };
        let id: Value = found.field("session.session_id").await?;
        Ok(if is_true(&id) {
            to_text(&id)
        } else {
            String::new()
        })
    }
}

/// The work of one chat.
#[derive(Serialize)]
struct Row {
    session_id: String,
    subagents: usize,
    background: usize,
    tasks: Vec<Task>,
}

#[derive(Serialize)]
struct Task {
    subagent_id: String,
    goal: String,
    status: Value,
    started_at: f64,
}

/// The row of a chat. A new one goes to the end.
fn row(rows: &mut Vec<Row>, id: String) -> &mut Row {
    let place = rows.iter().position(|row| row.session_id == id);
    let place = place.unwrap_or_else(|| {
        rows.push(Row {
            session_id: id,
            subagents: 0,
            background: 0,
            tasks: Vec::new(),
        });
        rows.len() - 1
    });
    &mut rows[place]
}

/// One program has the chats of all profiles. A client gets only those of the profile that it asks for.
async fn roster(request: &Request<'_>) -> Step<Value> {
    let near = &request.any;
    let locks = near.other("agent.subagents.registry:_active_subagents_lock");
    let (helpers, programs) = working(&locks).await?;
    let answer = |rows: Vec<Row>| request.ok(json!({"sessions": rows}));
    if helpers.is_empty() && programs.is_empty() {
        return Ok(answer(Vec::new()));
    }
    let mut scope = Value::Object(request.params.clone());
    if request.text("profile").is_empty() {
        // A client of the older kind can belong to another profile than the one of the program.
        let home = "tui_gateway.ws_legacy_fallback:connection_profile_home";
        let home: Option<String> = near.function(home, ()).await?;
        if let Some(home) = home.filter(|home| !home.is_empty()) {
            let name = Path::new(&home).file_name().unwrap_or_default();
            scope = json!({"profile": name.to_string_lossy()});
        }
    }
    let home = request.server("_profile_home");
    let home = home.make("", [Plain(scope["profile"].clone())]).await?;
    let names = namespaces(&near.other(KEY_PART), home).await?;
    let place = request.server("_profile_db");
    let place = place.open("", [Plain(scope)], json!({})).await?;
    let work = async {
        let mut rows = Vec::new();
        let Ok(store) = place.object() else {
            return Ok(rows);
        };
        let key = near.other("persistence_assembly:store_home_key");
        let key: Option<String> = key.call("", [&store]).await?;
        if let Some(key) = key {
            for helper in helpers {
                let (id, home, number, goal, status, started_at) = helper.items;
                if home.is_none_or(|home| home.is_empty() || home != key) {
                    continue;
                }
                let route = String::new();
                let owner = Owner { id, route }.find(&store, &names).await?;
                if !owner.is_empty() {
                    let row = row(&mut rows, owner);
                    row.subagents += 1;
                    row.tasks.push(Task {
                        subagent_id: number,
                        goal,
                        status,
                        started_at,
                    });
                }
            }
        }
        for Tuple { items: (id, route) } in programs {
            let owner = Owner { id, route }.find(&store, &names).await?;
            if !owner.is_empty() {
                row(&mut rows, owner).background += 1;
            }
        }
        Ok(rows)
    };
    let work = work.await;
    let mut rows = place.leave(work).await?;
    for row in &mut rows {
        row.tasks.sort_by(|one, other| {
            let starts = one.started_at.total_cmp(&other.started_at);
            starts.then_with(|| one.subagent_id.cmp(&other.subagent_id))
        });
    }
    Ok(answer(rows))
}
