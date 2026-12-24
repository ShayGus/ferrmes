//! The homes of the members that another program on this computer serves. A stop of a turn goes to the home that took
//! the turn, also when the profile has another home now. When that program does not answer, the turn stays. It ends
//! only when no program has any of the homes that the profile ever had.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::super::service::{Service, attempt_of, member_of, name_of, status_of};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    automation::tools::{storage, with_all},
    busy::made,
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Items, Set, is_true, is_word, members},
    },
};

const FIND: &str = "hermes_cli.gateway_runtime:discover_gateway_endpoint";
const UNKNOWN: &str = "gateway.session_hosted_member_homes:MemberHomeUnknownError";
/// These arguments stay in Python.
const KEPT: &[&str] = &["service", "store"];
/// The states of a turn whose stop has begun.
const STOPPING: [&str; 2] = ["stopping", "deferred"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_member_homes:record_member_home",
        |call, home: Value| async { Seated::of(call).remember(&path_of(&home)).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:record_attempt_home",
        |call, task_id: Value, generation: i64, home: Value| async {
            let seated = Seated::of(call);
            seated
                .keep_attempt(&task_id, generation, &path_of(&home))
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:stopping_attempt_home",
        |call, task: Dictionary| async {
            let home = Seated::of(call).of_stop(&task).await?;
            Ok(home.map(|path| HermesPath { path }))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:stopping_attempt_homes",
        |call| async {
            let items = Seated::of(call).of_stops().await?;
            Ok(set(items))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:_recorded_homes",
        |call| async {
            let homes = Seated::of(call).known().await?.into_iter();
            Ok(homes.map(|path| HermesPath { path }).collect::<Vec<_>>())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:_served_here",
        |call, home: HermesPath| async { is_here(&Live::argument(call, "home"), &home.path).await }
    ),
    flow!(
        "gateway.session_hosted_member_homes:_home_unknown",
        |call, room_id: Value, task: Dictionary, served: Value| async {
            let service = service(call);
            let seated = Seated::of_task(&service, &room_id, &task).await?;
            seated.is_unknown(&task, !served.is_null()).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:unknown_home_refusal",
        |call, room_id: Value, deferred: Vec<Dictionary>| async {
            unknown(&service(call), &room_id, &deferred).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:moved_attempt_gone",
        |call, room_id: Value, task: Dictionary| async {
            has_moved(&service(call), &room_id, &task).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:legacy_stop_homes",
        |call, room_id: Value, member_id: String, task_id: Value| async {
            let homes = older_homes(&service(call), &room_id, &member_id, &task_id).await?;
            Ok(set(homes))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:_legacy_home_released",
        |call, room_id: Value, member: Value, home: HermesPath, task: Dictionary| async {
            is_free(&service(call), &room_id, &member, &home.path, &task).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:unsettled_legacy_homes",
        |call, room_id: Value, task: Dictionary| async {
            let homes = still_held(&service(call), &room_id, &task).await?;
            let homes = homes.into_iter().map(|path| HermesPath { path });
            Ok(homes.collect::<Vec<_>>())
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_member_homes:unserved_member_stopped",
        |call, room_id: Value, task: Dictionary| async {
            has_stopped(&service(call), &room_id, &task).await
        }
    )
    .keeps(KEPT),
];

fn service(call: &Call) -> Service<'_> {
    Service(Live::argument(call, "service"))
}

fn set(items: Vec<String>) -> Set<String> {
    Set {
        items,
        is_frozen: false,
    }
}

/// `Path(value)`.
pub(super) fn path_of(value: &Value) -> PathBuf {
    let path = value["$path"].as_str().map(PathBuf::from);
    path.unwrap_or_else(|| str_of(value).into())
}

pub(super) fn text(home: &Path) -> String {
    home.to_string_lossy().into_owned()
}

/// What the storage knows about one member of one room.
pub(super) struct Seated<'a> {
    store: Live<'a>,
    room: Value,
    member: Value,
}

impl<'a> Seated<'a> {
    fn of(call: &'a Call) -> Self {
        let [room, member] = ["room_id", "member_id"].map(|name| call.get(name));
        let store = Live::argument(call, "store");
        Self {
            store,
            room: room.unwrap_or_default(),
            member: member.unwrap_or_default(),
        }
    }

    /// The member of a turn.
    pub(super) async fn of_task(
        service: &Service<'a>,
        room: &Value,
        task: &Dictionary,
    ) -> Done<Self> {
        Self::named(service, room, member_of(task)).await
    }

    pub(super) async fn named(
        service: &Service<'a>,
        room: &Value,
        member: impl Into<Value>,
    ) -> Done<Self> {
        let authority = service.0.part("authority").await?;
        Ok(Self {
            store: storage(&authority).await?,
            room: room.clone(),
            member: member.into(),
        })
    }

    async fn ask<T: DeserializeOwned>(&self, verb: &str, more: Value) -> Done<T> {
        let named = json!({"room_id": self.room, "member_id": self.member});
        self.store
            .call_named(&format!("hosted_rooms.{verb}"), (), with_all(named, more))
            .await
    }

    /// All homes at which a program answered for the member.
    async fn known(&self) -> Done<Vec<PathBuf>> {
        let homes: Items<Value> = self.ask("member_homes", json!({})).await?;
        Ok(homes.0.iter().map(path_of).collect())
    }

    /// Keeps a home. The settings can lose it, and then nothing else knows where the member was.
    pub(super) async fn remember(&self, home: &Path) -> Done<()> {
        // Each look for the way to the member comes here, so the usual case only reads.
        if self.known().await?.iter().any(|known| known == home) {
            return Ok(());
        }
        self.ask("record_member_home", json!({"home": text(home)}))
            .await
    }

    /// Keeps the home that took this attempt of a turn. The first home counts.
    pub(super) async fn keep_attempt(&self, task: &Value, attempt: i64, home: &Path) -> Done<()> {
        let more = json!({"task_id": task, "generation": attempt, "home": text(home)});
        self.ask("record_attempt_home", more).await
    }

    /// The home that took the attempt, once its stop has begun.
    pub(super) async fn of_stop(&self, task: &Dictionary) -> Done<Option<PathBuf>> {
        if !STOPPING.contains(&status_of(task)) {
            return Ok(None);
        }
        let more = json!({"task_id": name_of(task, "task_id"), "generation": attempt_of(task)});
        let home: Option<Value> = self.ask("attempt_home", more).await?;
        Ok(home.as_ref().map(path_of))
    }

    /// The homes with an attempt whose stop nobody confirmed yet.
    pub(super) async fn of_stops(&self) -> Done<Vec<String>> {
        let homes: Value = self.ask("stopping_attempt_homes", json!({})).await?;
        let homes = members(&homes).map_or_default(Vec::as_slice);
        Ok(homes.iter().map(str_of).collect())
    }

    /// Whether nothing says where the member is or was.
    async fn is_unknown(&self, task: &Dictionary, is_served: bool) -> Done<bool> {
        Ok(!is_served && self.known().await?.is_empty() && self.of_stop(task).await?.is_none())
    }
}

/// The home that the profile of a turn has now.
async fn served(service: &Service<'_>, task: &Dictionary) -> Done<Option<PathBuf>> {
    let homes: Dictionary = service.0.call("profile_homes", ()).await?;
    let profile = task.part("payload").value("target_profile");
    let home = homes.get(&profile).filter(|home| !home.is_null());
    Ok(home.map(path_of))
}

/// Whether no program has this home.
async fn is_absent(near: &Live<'_>, home: &Path) -> Done<bool> {
    let home = HermesPath { path: home.into() };
    let found = near.other(FIND).part_of("", [home]).await?;
    let state: Value = found.field("state").await?;
    Ok(is_word(&state, "absent"))
}

/// Whether this computer still has the home, and the profile is not deleted.
async fn is_here(near: &Live<'_>, home: &Path) -> Done<bool> {
    if !home.is_dir() {
        return Ok(false);
    }
    let home = [HermesPath { path: home.into() }];
    let named: Value = near
        .function("hermes_constants:named_profile_home", &home)
        .await?;
    if named.is_null() {
        return Ok(true);
    }
    let is_deleted = "hermes_constants:named_profile_is_deleted";
    let is_deleted: Value = near.function(is_deleted, &home).await?;
    Ok(!is_true(&is_deleted))
}

/// The error for the first turn whose member could be anywhere, or nothing.
pub(super) async fn unknown(
    service: &Service<'_>,
    room: &Value,
    deferred: &[Dictionary],
) -> Done<Option<Value>> {
    for task in deferred {
        let is_served = served(service, task).await?.is_some();
        let seated = Seated::of_task(service, room, task).await?;
        if seated.is_unknown(task, is_served).await? {
            let profile = task.part("payload").value("target_profile");
            return Ok(Some(made(UNKNOWN, &[profile])));
        }
    }
    Ok(None)
}

/// Whether the profile has another home now and no program has the old one. Nothing can run the turn then, and a new
/// attempt can start.
pub(super) async fn has_moved(
    service: &Service<'_>,
    room: &Value,
    task: &Dictionary,
) -> Done<bool> {
    let served = served(service, task).await?;
    let taken = Seated::of_task(service, room, task).await?;
    let taken = taken.of_stop(task).await?;
    match (served, taken) {
        (Some(served), Some(taken)) if served != taken => is_absent(&service.0, &taken).await,
        _ => Ok(false),
    }
}

/// The homes that can answer for a turn that stops and that is older than the notes about the homes of a turn.
pub(super) async fn older_homes(
    service: &Service<'_>,
    room: &Value,
    member: &str,
    id: &Value,
) -> Done<Vec<String>> {
    let seated = Seated::named(service, room, member).await?;
    for task in service.all_tasks(room).await? {
        let is_it = STOPPING.contains(&status_of(&task))
            && member_of(&task) == member
            && (id.is_null() || name_of(&task, "task_id") == *id);
        if is_it && seated.of_stop(&task).await?.is_none() {
            let homes = seated.known().await?;
            let homes: HashSet<_> = homes.iter().map(|home| text(home)).collect();
            return Ok(homes.into_iter().collect());
        }
    }
    Ok(Vec::new())
}

/// Asks an older home if it has nothing for the room. A home with this turn gets the stop, and the turn stays until a
/// later look finds nothing. A home that does not answer keeps the turn.
async fn is_free(
    service: &Service<'_>,
    room: &Value,
    member: &Value,
    home: &Path,
    task: &Dictionary,
) -> Done<bool> {
    let profile = task.part("payload").value("target_profile");
    let source: Value = service.0.field("authority.profile_id").await?;
    let rpc = service
        .0
        .other("gateway.session_hosted_transport:HostedRoomOwnerRPC");
    let place = json!({
        "home": HermesPath { path: home.into() }, "source_home": source, "room_id": room,
        "member_id": member, "profile": profile,
    });
    let rpc = rpc.part_of_named("", (), place).await?;
    let ask = async {
        let title = "tui_gateway.hosted_room_driver:room_session_title";
        let title: Value = service.0.function(title, [room]).await?;
        let known = json!({"profile": profile, "source": "bot_room"});
        let named = with_all(known.clone(), json!({"title": title}));
        let chat = rpc.make_named("resolve_exact", (), named).await?;
        if chat.is_none() {
            return Ok(true);
        }
        let id: Value = rpc.field("ref.session_id").await?;
        let known = with_all(known, json!({"session_id": id}));
        let info: Dictionary = rpc.call_named("info", (), known.clone()).await?;
        if info.some("active").is_none() {
            // Nothing waits or runs there. The agent of a turn that a restart lost is gone too.
            return Ok(true);
        }
        let id = name_of(task, "task_id");
        if info.value("task_id") != id {
            return Ok(false);
        }
        let named = with_all(known.clone(), json!({"expected_task_id": id}));
        rpc.make_named("interrupt", (), named).await?;
        // A turn that waits ends at once. One that runs stays until its end.
        let info: Dictionary = rpc.call_named("info", (), known).await?;
        Ok(info.some("active").is_none())
    };
    Ok(except(ask.await)?.unwrap_or(false))
}

/// The older homes that did not say that they have nothing for the room.
pub(super) async fn still_held(
    service: &Service<'_>,
    room: &Value,
    task: &Dictionary,
) -> Done<Vec<PathBuf>> {
    let seated = Seated::of_task(service, room, task).await?;
    let mut held = Vec::new();
    if seated.of_stop(task).await?.is_some() {
        return Ok(held);
    }
    let served = served(service, task).await?;
    for home in seated.known().await? {
        if served.as_ref() != Some(&home)
            && !is_absent(&service.0, &home).await?
            && !is_free(service, room, &seated.member, &home, task).await?
        {
            held.push(home);
        }
    }
    Ok(held)
}

/// Whether nothing on this computer can still run the turn of a profile that no program serves here.
pub(super) async fn has_stopped(
    service: &Service<'_>,
    room: &Value,
    task: &Dictionary,
) -> Done<bool> {
    let near = &service.0;
    let served = served(service, task).await?;
    let seated = Seated::of_task(service, room, task).await?;
    if let Some(taken) = seated.of_stop(task).await?
        && served.as_ref() != Some(&taken)
    {
        // Only the home that took the attempt can have it. Another home of the member does not count.
        return is_absent(near, &taken).await;
    }
    if let Some(home) = &served
        && is_here(near, home).await?
    {
        return Ok(false);
    }
    if seated.is_unknown(task, served.is_some()).await? {
        // Nobody knows the home, so an empty usual home says nothing.
        return Ok(false);
    }
    let own: Value = near.field("authority.profile_id").await?;
    let own = path_of(&own);
    let find = "hermes_cli.gateway_runtime_multiplex:multiplexer_root_for";
    let args = [HermesPath { path: own.clone() }];
    let first: Option<HermesPath> = near.function(find, args).await?;
    let first = first.map_or(own, |home| home.path);
    let profile = str_of(&task.part("payload").value("target_profile"));
    let usual = if profile == "default" {
        first
    } else {
        first.join("profiles").join(profile)
    };
    let homes: HashSet<_> = [usual]
        .into_iter()
        .chain(seated.known().await?)
        .chain(served)
        .collect();
    for home in homes {
        if !is_absent(near, &home).await? {
            return Ok(false);
        }
    }
    Ok(true)
}
