//! What the apps show about the rooms: who works now, which questions wait for a person, and what can be tried again.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    CAN_RETRY, LISTS, LIVE, Service, activity, attempt_of, member_of, name_of,
    routes::owner_of,
    stall, status_of,
    stops::{asked_by, askers},
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::rooms::plan::{round_of, router::MOST_CONTINUES},
    python::{repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Items, Object, Tuple, is_true, members},
    },
};

const BINDING: &str = "tui_gateway.hosted_room_driver:HostedRoomBinding";
/// The profile that is always there. Its home is the folder of all profiles.
const DEFAULT: &str = "default";
/// The one member of the sign that is not about a room: whether the program runs.
const ALL: &str = "";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "tui_gateway.hosted_room_service:task_member_id",
        &[],
        |_call, task: Dictionary| Some(member_of(&task)).filter(|member| !member.is_empty())
    ),
    plain!(
        "tui_gateway.hosted_room_service:attempt_action",
        &[],
        |_call, kind: String, task: Dictionary| action(&kind, &task)
    ),
    flow!(
        "tui_gateway.hosted_room_service:live_room_services",
        |call| async {
            let lock = Live::name(call, "tui_gateway.hosted_room_service:_live_services_lock");
            let all = Object::name("tui_gateway.hosted_room_service:_live_services");
            lock.hold("", lock.made_by("builtins:list", [all])).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.local_profiles",
        |call| async {
            let items = Service::of(call).profiles().await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.room_profiles",
        |call| async { Service::of(call).0.make("local_profiles", ()).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.profile_homes",
        |call| async {
            let service = Service::of(call);
            let root: HermesPath = service.0.field("root").await?;
            let names: Items<String> = service.0.call("local_profiles", ()).await?;
            let mut homes = Dictionary::default();
            for name in names.0 {
                let home = match name.as_str() {
                    DEFAULT => root.path.clone(),
                    name => root.path.join("profiles").join(name),
                };
                homes.put(&name, json!(HermesPath { path: home }));
            }
            Ok(homes)
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.bindings",
        |call| async {
            let items = Service::of(call).own_rooms().await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._room",
        |call, room_id: Value| async {
            Service::of(call)
                .log::<Value>("room_state", json!({"room_id": room_id}))
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._attempt_actions",
        |_call, tasks_shown: Vec<Dictionary>| async {
            let tasks = tasks_shown
                .iter()
                .filter(|task| CAN_RETRY.contains(&status_of(task)));
            Done::Ok(tasks.map(|task| action("retry", task)).collect::<Vec<_>>())
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.live_status_sig",
        |call| async { Service::of(call).sign().await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.status",
        |call, room_id: Option<Value>| async {
            let service = Service::of(call);
            let routes = service.states(room_id.as_ref()).await?;
            let mut runtime: Dictionary = service.0.call("runtime.status", ()).await?;
            runtime.put("peer_routes", routes.clone());
            let Some(room) = room_id else {
                let error: Value = service.0.field("_link_load_error").await?;
                if is_true(&error) {
                    runtime.put("link_load_error", error);
                }
                return Ok(runtime);
            };
            let mut state = service.state_of(&room, &runtime).await?;
            state.put("peer_routes", routes);
            Ok(state)
        }
    ),
];

/// What a person can do about one attempt of a turn.
pub(in crate::gateway::automation::rooms) fn action(kind: &str, task: &Dictionary) -> Value {
    json!({
        "kind": kind, "member_id": member_of(task), "task_id": name_of(task, "task_id"),
        "execution_generation": task.value("execution_generation"),
    })
}

/// Whether a list or a set of Python has this room.
fn has(list: &Value, room: &Value) -> bool {
    let list = members(list);
    list.is_some_and(|list| list.contains(room))
}

/// The sign of a room: rows of different kinds, in the order of Python.
type Sign = Vec<(String, BTreeSet<Vec<Part>>)>;

/// One value of a row of the sign.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(untagged)]
enum Part {
    Flag(bool),
    Text(String),
}

fn text(value: impl Into<String>) -> Part {
    Part::Text(value.into())
}

fn add(sign: &mut Sign, room: &str, row: Vec<Part>) {
    match sign.iter_mut().find(|(known, _)| known == room) {
        Some((_, rows)) => {
            rows.insert(row);
        }
        None => sign.push((room.to_owned(), BTreeSet::from([row]))),
    }
}

impl Service<'_> {
    /// The profiles that a new room can have. A folder without a sign of a profile is none, and a deleted one also not.
    /// The rooms that belong to this gateway, for the program that runs their turns.
    pub(in crate::gateway::automation::rooms) async fn own_rooms(&self) -> Done<Vec<Value>> {
        let own = self.own_id().await?;
        let rooms: Items<Dictionary> = self.log("list_rooms", json!({})).await?;
        let binding = |room: &Dictionary| {
            let (gateway, epoch) = owner_of(room);
            (gateway == own).then(|| {
                json!({
                    "$": BINDING,
                    "f": {
                        "room_id": str_of(&room.value("room_id")), "gateway_id": gateway,
                        "authority_epoch": epoch,
                    },
                })
            })
        };
        Ok(rooms.0.iter().filter_map(binding).collect())
    }

    async fn profiles(&self) -> Done<Vec<String>> {
        let root: HermesPath = self.0.field("root").await?;
        let mut names = BTreeSet::from([DEFAULT.to_owned()]);
        let folder = root.path.join("profiles");
        if folder.is_dir() {
            let entries = std::fs::read_dir(&folder).map_err(|error| HermesError::os(&error))?;
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if name.starts_with('.') || names.contains(&name) || !path.is_dir() {
                    continue;
                }
                let path = HermesPath { path };
                let is = |what: &str| self.0.other(&format!("hermes_constants:{what}"));
                if is("named_profile_has_identity").call("", [&path]).await?
                    && !is("named_profile_is_deleted")
                        .call::<bool>("", [&path])
                        .await?
                {
                    names.insert(name);
                }
            }
        }
        Ok(names.into_iter().collect())
    }

    /// What changes in the look of a room without a write into the storage. The program that watches the rooms compares
    /// it with the one before.
    async fn sign(&self) -> Done<Dictionary> {
        let runtime: Dictionary = self.0.call("runtime.status", ()).await?;
        let mut sign = Sign::new();
        for (seat, action) in self.locked(LISTS, self.questions()).await? {
            let (room, member) = seat.items;
            let mut rows = action.0;
            rows.sort_by_key(|(key, _)| str_of(key));
            let rows = rows.into_iter().map(|(key, value)| Tuple {
                items: (key, value),
            });
            let action = json!(rows.collect::<Vec<_>>());
            add(
                &mut sign,
                &room,
                vec![text("action"), text(member), text(repr(&action))],
            );
        }
        for route in self.states(None).await? {
            let part = |name: &str| str_of(&route[name]);
            let row = vec![text("route"), text(part("member_id")), text(part("status"))];
            add(&mut sign, &part("room_id"), row);
        }
        let blocked = runtime.value("blocked_rooms");
        for room in members(&blocked).into_iter().flatten() {
            add(&mut sign, &str_of(room), vec![text("blocked")]);
        }
        let stalls: Dictionary = self.0.call("_prepare_stalls.states", ()).await?;
        for (room, state) in stalls.0 {
            let state: Tuple<(bool, Option<String>)> =
                serde_json::from_value(state).unwrap_or(Tuple {
                    items: (false, None),
                });
            let (is_stalled, error) = state.items;
            let row = vec![
                text("prepare"),
                Part::Flag(is_stalled),
                text(error.unwrap_or_default()),
            ];
            add(&mut sign, &str_of(&room), row);
        }
        let runs = runtime.some("running").is_some() && runtime.some("stopping").is_none();
        let mut all = Dictionary::default();
        for (room, rows) in sign {
            let items: Vec<_> = rows.into_iter().map(|items| Tuple { items }).collect();
            all.put(&room, json!(Tuple { items }));
        }
        all.put(ALL, json!(Tuple { items: [runs] }));
        Ok(all)
    }

    /// What the apps show about one room.
    async fn state_of(&self, room: &Value, runtime: &Dictionary) -> Done<Dictionary> {
        // The room can have thousands of old turns. The storage only counts them, and gives the ones that count.
        let shown = json!({
            "room_id": room, "statuses": Object::name("gateway.hosted_room_driver:SHOWN_TASK_STATUSES"),
        });
        let read = "gateway.hosted_room_driver:room_task_summary";
        let summary: Tuple<(Dictionary, Items<Dictionary>)> =
            self.in_store(read, Vec::new(), shown).await?;
        let (counts, Items(tasks)) = summary.items;
        let mut actions = Vec::new();
        if self.is_stalled(room).await? {
            actions.push(stall::retry_action(&str_of(room), &self.room(room).await?));
        }
        // A stop can end a turn while its question is still in the list. A late answer of an older attempt must not
        // show its question at the next one.
        let live = askers(&tasks);
        for (seat, action) in self.locked(LISTS, self.questions()).await? {
            let (of, member) = seat.items;
            if *room == of && live.contains(&asked_by(member, &action)) {
                actions.push(action.into());
            }
        }
        let more: Vec<Value> = self.0.call("_attempt_actions", (room, &tasks)).await?;
        actions.extend(more);
        let owner: Value = self.0.field("progress_owner").await?;
        let mut work = Vec::new();
        for task in &tasks {
            work.extend(self.work(room, task, &owner).await?);
        }
        let modes: Value = self
            .0
            .other("gateway.hosted_room_context:ROUTING_MODES")
            .field("")
            .await?;
        let modes = members(&modes).cloned();
        let is_blocked = has(&runtime.value("blocked_rooms"), room)
            || ["indeterminate", "stopping"]
                .iter()
                .any(|state| counts.some(state).is_some());
        let mut state = Dictionary::default();
        state.put("running", runtime.value("running"));
        state.put("working", !work.is_empty());
        state.put("blocked", is_blocked);
        state.put("counts", counts);
        state.put("pending_actions", actions);
        state.put("member_activity", work);
        state.put(
            "last_error",
            self.0
                .call::<Value>("_prepare_stalls.last_error", [room])
                .await?,
        );
        state.put(
            "max_rounds",
            self.0
                .field::<Value>("discussion_limits.max_rounds")
                .await?,
        );
        state.put("max_continues", MOST_CONTINUES);
        state.put("routing_modes", modes);
        Ok(state)
    }

    /// What a member does now. `tui_gateway.hosted_room_service:_member_activity` of Hermes.
    async fn work(
        &self,
        room: &Value,
        task: &Dictionary,
        owner: &Value,
    ) -> Done<Option<Dictionary>> {
        let (member, id) = (member_of(task), str_of(&name_of(task, "task_id")));
        let mut status = status_of(task);
        let is_live = LIVE.contains(&status);
        // After a restart nobody knows about a turn on another gateway until its receipt comes. When the other gateway
        // says that it works on it, the room shows this.
        let is_away =
            status == "indeterminate" && self.0.call("_member_is_peer", (room, &member)).await?;
        if !is_live && !is_away {
            return Ok(None);
        }
        let place = (name_of(task, "room_id"), id);
        let entry = activity::of_attempt(&self.0, owner, place, attempt_of(task)).await?;
        if is_away {
            if entry.some("active").is_none() {
                return Ok(None);
            }
            status = "running";
        }
        let mut row = Dictionary::default();
        row.put("member_id", member);
        row.put("status", status);
        row.put("thread_id", name_of(task, "thread_id"));
        if let Some(round) = round_of(&str_of(&name_of(task, "turn_id"))) {
            row.put("round_index", round);
        }
        if !task.value("started_at").is_null() {
            row.put("started_at", task.value("started_at"));
        }
        row.update(activity::work_of(entry));
        Ok(Some(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_have_the_order_of_python() {
        let mut sign = Sign::new();
        add(
            &mut sign,
            "r",
            vec![text("route"), text("b"), text("ready")],
        );
        add(&mut sign, "r", vec![text("blocked")]);
        add(&mut sign, "r", vec![text("action"), text("a"), text("[]")]);
        let rows = json!(sign[0].1);
        assert_eq!(
            rows,
            json!([["action", "a", "[]"], ["blocked"], ["route", "b", "ready"]])
        );
    }
}
