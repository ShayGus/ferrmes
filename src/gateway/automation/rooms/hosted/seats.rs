//! The service of the rooms of one profile, in a gateway that runs all its bots in one program. It gives each member
//! its way: a chat in this program, or the program of another profile. It also answers other programs if a step of a
//! room is right.

use std::{collections::BTreeSet, path::PathBuf};

use serde_json::{Value, json};

use super::{
    super::{
        checks::is_name,
        log::hash,
        plan,
        service::{Service, attempt_of, member_of, status_of},
    },
    IDENTITY,
    homes::{self, Seated, path_of},
    inputs, is_yes, loads, mismatch,
    rpc::identity,
    transport::{Files, as_denied},
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, has_only, refusal, refusal_with, storage},
    busy::{NONE, made},
    python::{equal, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, Object, Record, Set, Tuple, is_true, members},
    },
    turn::tools::inside,
};

const BINDING: &str = "tui_gateway.hosted_room_driver:HostedRoomBinding";
const NO_ROOM: &str = "persistence.gateway.hosted_rooms:RoomNotFoundError";
const GUARD: &str = "gateway.session_hosted_service:CanonicalHostedRoomService._resolve_member_transport.<locals>.guard";
const ALLOW: &str = "gateway.session_hosted_service:CanonicalHostedRoomService._resolve_member_transport.<locals>.authorize";
/// The steps of a stop. The old home of a profile can still answer them after the profile has another home.
const OF_STOP: [&str; 7] = [
    "resolve_exact",
    "resume",
    "info",
    "interrupt",
    "history",
    "results",
    "discard",
];
/// The states in which a turn does not run any more with the same number of its attempt.
const RETIRED: [&str; 6] = [
    "queued",
    "deferred",
    "settled",
    "failed",
    "cancelled",
    "indeterminate",
];
const DISBANDED: &str = "the room was disbanded";
const NOT_HELD: &str = "the room no longer holds this attempt";
/// These arguments stay in Python.
const KEPT: &[&str] = &["binding", "ref", "server", "service", "store"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_service:_check_claim",
        |_call, actor_subject: Value, room_id: Value| async {
            check_claim(&actor_subject, &room_id)
        }
    ),
    flow!(
        "gateway.session_hosted_service:attempt_retired",
        |_call, task: Dictionary, generation: Value| async {
            Done::Ok(is_retired(&task, &generation))
        }
    ),
    flow!(
        "gateway.session_hosted_service:retired_attempt_conflict",
        |_call| async { Done::Ok(retired()) }
    ),
    flow!(
        "gateway.session_hosted_service:stale_hosted_task",
        |_call, detail: String| async { Done::Ok(stale(&detail)) }
    ),
    flow!(
        "gateway.session_hosted_service:probe_native_room_owner",
        |call, room_id: Value| async {
            let store = Live::argument(call, "store");
            let probe = "hosted_rooms.probe_room_owner";
            store.call::<bool>(probe, [str_of(&room_id)]).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._make_rpc",
        // The chats of the members keep their whole history, so this service is its own way to them.
        |_call| async { Done::Ok(Object::argument("self")) }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.profile_homes",
        |call| async {
            let service = Service::of(call).0;
            let list = service.other("gateway.session_hosted_members:member_roster");
            let own = [inside(&service, "authority")];
            list.part_of("", own).await?.item(0).await
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.local_profiles",
        |call| async {
            let homes: Dictionary = Service::of(call).0.call("profile_homes", ()).await?;
            let items: Vec<_> = homes.0.into_iter().map(|(name, _)| name).collect();
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.room_profiles",
        |call, room: Dictionary| async {
            // A room keeps its members, also when this gateway does not serve one of them now.
            let own = Service::of(call).0;
            let Items(own): Items<String> = own.call("local_profiles", ()).await?;
            let names: BTreeSet<_> = own.into_iter().chain(local_names(&room)).collect();
            let items: Vec<_> = names.into_iter().collect();
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.attest",
        |call, selector: Dictionary, operation: String, params: Dictionary| async {
            Service::of(call)
                .attest(&selector, &operation, &params)
                .await
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.bindings",
        |call| async {
            let service = Service::of(call);
            let store = service.own_storage().await?;
            let owned: Value = store.call("hosted_rooms.owned_rooms", ()).await?;
            let owned = members(&owned).map_or_default(Vec::as_slice);
            let mut items = Vec::new();
            if !owned.is_empty() {
                items = service.own_rooms().await?;
                items.retain(|room| owned.contains(&room["f"]["room_id"]));
            }
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._turn_lock",
        |_call| async { Done::Ok(made("contextlib:nullcontext", &NONE)) }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.authorize_room",
        |call, actor_subject: Value, room_id: Value| async {
            check_claim(&actor_subject, &room_id)?;
            let service = Service::of(call);
            let named = json!({
                "epoch": inside(&service.0, "authority.epoch"), "room_id": room_id,
                "actor": actor_subject, "owner": owner_rule(),
            });
            let store = service.own_storage().await?;
            store
                .make_named("hosted_rooms.claim_owner", (), named)
                .await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.insert_room",
        |call, room_id: Value, name: Value, members: Value, owner: Value| async {
            let service = Service::of(call);
            let claim = if owner.is_null() {
                Value::Null
            } else {
                check_claim(&owner, &room_id)?;
                let epoch: Value = service.0.field("authority.epoch").await?;
                let class = "persistence.gateway.hosted_rooms:HostedOwnerClaim";
                made(class, &(epoch, owner, owner_rule()))
            };
            let own = made("gateway.hosted_rooms:local_authority_gateway_id", &NONE);
            let named = json!({
                "placement": "profile", "room_id": room_id, "name": name, "members": members,
                "authority_gateway_id": own, "owner": claim,
            });
            let store = service.own_storage().await?;
            store
                .make_named("hosted_rooms.create_room", (), named)
                .await
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.create_room",
        |call, room_id: Value, name: Value, members: Value, owner: Value| async {
            let service = Service::of(call);
            let Items(own): Items<String> = service.0.call("local_profiles", ()).await?;
            let named = json!({
                "room_id": room_id, "name": name, "owner": owner,
                "members": plan::seats(&members, &own)?,
            });
            let room = service.0.make_named("insert_room", (), named).await?;
            service.wake().await?;
            Ok(room)
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._owner",
        |call, room_id: Value| async {
            let store = Service::of(call).own_storage().await?;
            let owner: Value = store.call("hosted_rooms.owner", [room_id]).await?;
            if owner.is_null() {
                return Err(refusal("permission_denied"));
            }
            Ok(owner)
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._resolve_member_transport",
        |call, task: Dictionary| async {
            let binding = Live::argument(call, "binding");
            Service::of(call).way_to(&binding, &task).await
        }
    )
    .keeps(KEPT),
    inner!(GUARD, |call, identity: Value, generation: Value| async {
        Member::of(&Live::argument(call, "self"))
            .guard(&identity, &generation)
            .await
    }),
    inner!(ALLOW, |call,
                   operation: Value,
                   identity: Value,
                   generation: Value| async {
        let service = Service::of(call);
        let guard = Member::of(&service.0).guard(&identity, &generation).await?;
        let named = json!({
            "epoch": inside(&service.0, "authority.epoch"), "operation": operation,
        });
        let store = service.own_storage().await?;
        store
            .call_named::<Value>("hosted_rooms.member_authorized", [guard], named)
            .await
    }),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._stopping_attempt_homes",
        |call, room_id: Value, member: String, task_id: Value| async {
            let service = Service::of(call);
            let items = service.stopping_homes(&room_id, &member, &task_id).await?;
            Ok(Set {
                items: items.into_iter().collect(),
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._stop_pending_refusal",
        |call, room_id: Value, deferred: Items<Dictionary>| async {
            let service = Service::of(call);
            let mut here = Vec::new();
            for task in deferred.0 {
                if !service.is_remote(&room_id, &member_of(&task)).await? {
                    here.push(task);
                }
            }
            homes::unknown(&service, &room_id, &here).await
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService._stop_deferred_peer",
        |call, room_id: Value, task: Dictionary| async {
            let service = Service::of(call);
            if service.stop_away(&str_of(&room_id), &task).await? {
                let held = homes::still_held(&service, &room_id, &task).await?;
                return Ok(held.is_empty());
            }
            // The profile can be gone from this computer. Then nobody ever answers.
            Ok(!service.is_remote(&room_id, &member_of(&task)).await?
                && homes::has_stopped(&service, &room_id, &task).await?)
        }
    ),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.check_admission",
        |call, row: Dictionary| async { Service::of(call).check_admission(&row).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_service:CanonicalHostedRoomService.approve",
        |call, session_id: Value, request_id: Value, choice: Value| async {
            let service = Service::of(call).0;
            let ways = [inside(&service, "member_rpcs")];
            let values = made("builtins:dict.values", &ways);
            for rpc in crate::gateway::access::ask::things(&service, values).await? {
                // A way to another program does not know its chat at first.
                let Some(place) = rpc.child("ref").await? else {
                    continue;
                };
                if place.known_field::<Value>("session_id").await? == Some(session_id.clone()) {
                    let named = json!({
                        "session_id": session_id, "request_id": request_id, "choice": choice,
                    });
                    return rpc.make_named("approve", (), named).await;
                }
            }
            Err(refusal("permission_denied"))
        }
    ),
];

/// The rule that says whether two names are the same person.
fn owner_rule() -> Value {
    made("gateway.session_hosted_service:owner_rule", &NONE)
}

/// A room can get an owner only with a real name and a real room.
fn check_claim(actor: &Value, room: &Value) -> Done<()> {
    let has_text = |value: &Value| value.as_str().is_some_and(|text| !text.is_empty());
    let is_room = |room: &str| room.chars().count() <= 128 && is_name(room);
    if has_text(actor) && room.as_str().is_some_and(is_room) {
        Ok(())
    } else {
        Err(refusal("invalid_params"))
    }
}

/// Whether a turn in the queue of a member can never run any more. The room went on: the turn is over, or it has a
/// newer attempt. A turn that stops now is left to its stop.
fn is_retired(task: &Dictionary, attempt: &Value) -> bool {
    let Some(attempt) = attempt.as_i64() else {
        return false;
    };
    let now = attempt_of(task);
    now > attempt || (now == attempt && RETIRED.contains(&status_of(task)))
}

/// The refusal of a turn in the queue that can never run any more.
pub(super) fn retired() -> HermesError {
    let line = "the room task no longer runs this attempt";
    refusal_with("admission_conflict", Some("task"), line)
}

/// The refusal of a turn that its room does not have any more. Nothing can ever run it.
fn stale(detail: &str) -> HermesError {
    refusal_with("stale_hosted_task", Some("task"), detail)
}

/// The profiles of the members of a room that are on this computer.
fn local_names(room: &Dictionary) -> Vec<String> {
    let seats = room.value("members");
    let seats = members(&seats).map_or_default(Vec::as_slice);
    let seats = seats.iter().filter_map(Dictionary::of);
    seats
        .filter(is_local)
        .filter_map(|seat| seat.named("profile")?.as_str().map(str::to_owned))
        .collect()
}

fn is_local(seat: &Dictionary) -> bool {
    let kind = seat.part("target").named("kind").cloned();
    kind.is_none_or(|kind| kind == "local")
}

/// Whether the turn is for this member. Here an empty name of the member does not count as the profile.
fn is_for(task: &Dictionary, member: &Value, profile: &Value) -> bool {
    let payload = task.part("payload");
    let own = payload.value("target_profile");
    payload.named("target_member_id").unwrap_or(&own) == member && own == *profile
}

/// A member in this program, with the room as it was when somebody asked for the way to it.
struct Member<'a>(Live<'a>);

impl<'a> Member<'a> {
    fn of(service: &Live<'a>) -> Self {
        Self(service.clone())
    }

    /// The check of the member. The database does it in the same step as the write.
    async fn guard(&self, task: &Value, attempt: &Value) -> Done<Value> {
        let profile: Value = self.0.given("profile").field("").await?;
        let home: Value = self.0.given("home").field("").await?;
        let owner: Value = self.0.given("owner").field("").await?;
        let member: Value = self.0.given("member").field("").await?;
        let home = path_of(&home);
        let homes: Dictionary = self.0.call("profile_homes", ()).await?;
        let is_here = homes.get(&profile).is_some_and(|now| path_of(now) == home);
        let task = (!task.is_null()).then(|| Record {
            class: IDENTITY.to_owned(),
            fields: task["f"].clone(),
        });
        let binding: Record<Dictionary> = self.0.given("binding").field("").await?;
        let guard = json!({
            "room_id": binding.fields.value("room_id"), "owner": owner,
            "gateway_id": binding.fields.value("gateway_id"),
            "authority_epoch": binding.fields.value("authority_epoch"),
            "member_id": member, "profile": profile, "home_current": is_here,
            "task": task, "generation": attempt,
        });
        Ok(json!(Record {
            class: "persistence.gateway.hosted_rooms:HostedMemberGuard".to_owned(),
            fields: guard,
        }))
    }
}

impl<'a> Service<'a> {
    async fn own_storage(&self) -> Done<Live<'a>> {
        storage(&self.0.part("authority").await?).await
    }

    /// The homes that can answer for the stop of a turn of this member.
    async fn stopping_homes(
        &self,
        room: &Value,
        member: &str,
        task: &Value,
    ) -> Done<BTreeSet<String>> {
        let seated = Seated::named(self, room, member).await?;
        let mut homes: BTreeSet<_> = seated.of_stops().await?.into_iter().collect();
        homes.extend(homes::older_homes(self, room, member, task).await?);
        Ok(homes)
    }

    /// Says to another program whether a step for one of its bots is right. It gives the owner of the room, and for
    /// a turn also its text and its files.
    async fn attest(
        &self,
        selector: &Dictionary,
        operation: &str,
        params: &Dictionary,
    ) -> Done<Dictionary> {
        if !has_only(selector, &["room_id", "member_id", "profile"]) {
            return Err(refusal("invalid_params"));
        }
        let [room, member, profile] =
            ["room_id", "member_id", "profile"].map(|name| selector.value(name));
        let owner: Value = self.0.call("_owner", [&room]).await?;
        let find = async {
            self.owned(&room).await?;
            self.room(&room).await
        };
        let found = match find.await {
            Err(error) if operation == "execute" && is_a(&self.0, &error, &[NO_ROOM]).await? => {
                // The room is gone for good, so a turn of it can never run.
                return Err(stale(DISBANDED));
            }
            found => found?,
        };
        let seats = found.value("members");
        let seats = members(&seats).map_or_default(Vec::as_slice);
        let has_seat = seats.iter().filter_map(Dictionary::of).any(|seat| {
            seat.value("member_id") == member && seat.value("profile") == profile && is_local(&seat)
        });
        if !has_seat {
            return Err(refusal("permission_denied"));
        }
        let homes: Dictionary = self.0.call("profile_homes", ()).await?;
        let home = homes.get(&profile).filter(|home| !home.is_null());
        let home = home.map(|home| homes::text(&path_of(home)));
        let claimed = params.value("_target_home");
        let claimed = claimed.as_str();
        let mut is_right = claimed.is_some() && claimed == home.as_deref();
        if !is_right
            && OF_STOP.contains(&operation)
            && let Some(claimed) = claimed
        {
            let task = params.value("expected_task_id");
            let homes = self.stopping_homes(&room, &str_of(&member), &task).await?;
            is_right = homes.contains(claimed);
        }
        let home = claimed.filter(|_| is_right);
        let home = home.ok_or_else(|| refusal("permission_denied"))?;
        let mut result = Dictionary::default();
        result.put("owner", owner);
        result.put("target_home", home);
        if !["submit", "execute", "attachment"].contains(&operation) {
            return Ok(result);
        }
        let authority = self.0.part("authority").await?;
        let files = Files::new(&authority, room.clone(), member.clone()).await?;
        let tasks = self.all_tasks(&room).await?;
        let attempt = params.value("execution_generation");
        if operation == "execute"
            && let Some(names) = identity(&params.part("task"))
            && names.fields.value("room_id") == room
        {
            let id = names.fields.value("task_id");
            let same = |task: &&Dictionary| task.value("identity")["f"]["task_id"] == id;
            let mut same = tasks.iter().filter(same).peekable();
            if same.peek().is_none() {
                return Err(stale(NOT_HELD));
            }
            let own = json!(names.fields);
            let mut same = same.filter(|task| equal(&task.value("identity")["f"], &own));
            if let Some(task) = same.next()
                && is_for(task, &member, &profile)
                && is_retired(task, &attempt)
            {
                // The text goes with the answer, so the other side still refuses a row that somebody changed.
                result.put("retired", true);
                add_text(&mut result, task, &files).await?;
                return Ok(result);
            }
        }
        let is_it = |task: &&Dictionary| {
            equal(&task.value("identity")["f"], &params.value("task"))
                && equal(&task.value("execution_generation"), &attempt)
                && status_of(task) == "running"
                && is_for(task, &member, &profile)
                && (operation == "execute" || has_input(task, params))
        };
        let mut running = tasks.iter().filter(is_it);
        let (Some(task), None) = (running.next(), running.next()) else {
            return Err(refusal("permission_denied"));
        };
        if operation == "submit" {
            let seated = Seated::named(self, &room, member).await?;
            let id = task.value("identity")["f"]["task_id"].clone();
            let home = PathBuf::from(home);
            seated.keep_attempt(&id, attempt_of(task), &home).await?;
        }
        if operation == "attachment" {
            // Only the bytes, because the text would take room in the answer.
            let part = files.part(&manifest_of(task), params).await?;
            result.update(part);
        } else {
            add_text(&mut result, task, &files).await?;
        }
        Ok(result)
    }

    /// The way to the member of a turn. The service keeps it for the next turn.
    async fn way_to(&self, binding: &Live<'a>, task: &Dictionary) -> Done<Option<Live<'a>>> {
        let room: Value = binding.field("room_id").await?;
        let member = member_of(task);
        if self.is_remote(&room, &member).await? {
            return self.way(binding, task).await;
        }
        let profile = task.part("payload").value("target_profile");
        let owner: Value = self.0.call("_owner", [&room]).await?;
        let seated = Seated::named(self, &room, member.clone()).await?;
        // A stop goes to the home that took the turn, also when the profile has another home now.
        let mut home = seated.of_stop(task).await?;
        if home.is_none() {
            let homes: Dictionary = self.0.call("profile_homes", ()).await?;
            let known = homes.get(&profile).filter(|home| !home.is_null());
            home = known.map(path_of);
        }
        let home = home.ok_or_else(|| refusal("permission_denied"))?;
        let own: Value = self.0.field("authority.profile_id").await?;
        let is_own = path_of(&own) == home;
        if !is_own {
            seated.remember(&home).await?;
        }
        let key = Tuple {
            items: (&room, &member, &profile, &owner, homes::text(&home)),
        };
        let ways = self.0.part("member_rpcs").await?;
        if let Some(way) = ways.make("get", [&key]).await? {
            return Ok(Some(way));
        }
        let home = HermesPath { path: home };
        let way = if is_own {
            let known = json!({
                "self": self.0, "binding": binding, "owner": owner, "member": member,
                "profile": profile, "home": home,
            });
            let params = ["operation", "identity", "generation"];
            let guard = self.0.callback(GUARD, known.clone(), &params[1..]);
            let guard = guard.await?;
            let allow = self.0.callback(ALLOW, known, &params).await?;
            let rights = [
                "session:create",
                "session:read",
                "session:submit",
                "session:control",
                "session:approve",
            ];
            let rights = Set {
                items: rights.to_vec(),
                is_frozen: true,
            };
            let place = format!("hosted:{}:{member}", str_of(&room));
            let actor = "gateway.session_contract:SessionActor";
            let named = json!({
                "room_id": room, "member_id": member, "profile": profile,
                "principal": made(actor, &(&owner, own, rights, place)), "authorize": allow,
                "hosted_guard": guard,
            });
            let args = ["authority", "loop"].map(|name| inside(&self.0, name));
            let new = "gateway.session_hosted_rpc:HostedRoomAuthorityRPC";
            self.0.other(new).part_of_named("", args, named).await?
        } else {
            let named = json!({
                "home": home, "source_home": own, "room_id": room, "member_id": member,
                "profile": profile,
            });
            let new = "gateway.session_hosted_transport:HostedRoomOwnerRPC";
            self.0.other(new).part_of_named("", (), named).await?
        };
        ways.put("", key, &way).await?;
        Ok(Some(way))
    }

    /// Looks at a turn in the queue of a member right before it runs. The room must still have it, with the same text
    /// and the same files.
    async fn check_admission(&self, row: &Dictionary) -> Done<Dictionary> {
        let checked = self.checked(row).await.map_err(as_denied)?;
        match checked {
            (_, true) => Err(retired()),
            (task, false) => Ok(task),
        }
    }

    /// The turn of a row, and whether its attempt is over.
    async fn checked(&self, row: &Dictionary) -> Done<(Dictionary, bool)> {
        let request = str_of(&row.value("request_id"));
        let request = request.strip_prefix("hosted:");
        let request = request.ok_or_else(|| mismatch("not a hosted admission"))?;
        let turn = loads(&self.0, request).await?;
        let [names, attempt] = turn.as_array().map_or_default(Vec::as_slice) else {
            return Err(mismatch("the request names no turn"));
        };
        let names = Dictionary::of(names).and_then(|names| identity(&names));
        let names = names.ok_or_else(|| mismatch("the request names no turn"))?;
        if attempt.as_i64().is_none_or(|attempt| attempt < 1) {
            return Err(mismatch("invalid generation"));
        }
        let room = names.fields.value("room_id");
        let owner: Value = self.0.call("_owner", [&room]).await?;
        let same = "gateway.owner_identity:same_owner";
        let args = (owner, row.value("principal_id"));
        if !self.0.function::<bool>(same, args).await? {
            return Err(mismatch("foreign owner"));
        }
        let found = match self.room(&room).await {
            Err(error) if is_a(&self.0, &error, &[NO_ROOM]).await? => return Err(stale(DISBANDED)),
            found => found?,
        };
        let id = names.fields.value("task_id");
        let mut tasks = self.all_tasks(&room).await?;
        tasks.retain(|task| task.value("identity")["f"]["task_id"] == id);
        if tasks.is_empty() {
            return Err(stale(NOT_HELD));
        }
        let own = json!(names.fields);
        let mut tasks = tasks.into_iter();
        let task = tasks.find(|task| equal(&task.value("identity")["f"], &own));
        let task = task.ok_or_else(|| mismatch("the turn has another identity"))?;
        // A profile can be away for a moment. So a missing home does not say that the turn is dead.
        let place = (
            room,
            found.value("authority_gateway_id"),
            found.value("authority_epoch"),
        );
        let binding = self.0.other(BINDING).part_of("", place).await?;
        let way = self
            .0
            .part_of("_resolve_member_transport", (binding, &task));
        let way = match way.await {
            Err(error) if error.is(REFUSAL) => {
                return Err(refusal("permission_denied").because(&error));
            }
            way => way?,
        };
        let payload = task.part("payload");
        let place: Option<Value> = way.known_field("ref").await?;
        let own_place: Value = self.0.given("ref").field("").await?;
        let is_same = place.as_ref() == Some(&own_place) && {
            let prompt = str_of(&payload.value("prompt"));
            let files = payload.value("attachments");
            let expected = inputs::committed(&way, &prompt, &files).await?;
            equal(&row.value("payload"), &expected.into())
        };
        if !is_same {
            return Err(mismatch("changed hosted binding"));
        }
        let is_over = is_retired(&task, attempt);
        // The member must have its seat, also for a turn that is over.
        let turn = if is_over {
            (Value::Null, Value::Null)
        } else {
            (json!(names), attempt.clone())
        };
        let args = ("execute", turn.0, turn.1);
        if !is_yes(&way.call("authorizer", args).await?) {
            return Err(mismatch("changed hosted binding"));
        }
        Ok((task, is_over))
    }
}

fn manifest_of(task: &Dictionary) -> Vec<Dictionary> {
    let files = task.part("payload").value("attachments");
    let files = members(&files).map_or_default(Vec::as_slice);
    files.iter().filter_map(Dictionary::of).collect()
}

/// Adds the text of a turn and its files to an answer.
async fn add_text(result: &mut Dictionary, task: &Dictionary, files: &Files<'_>) -> Done<()> {
    let manifest = manifest_of(task);
    result.put("prompt", task.part("payload").value("prompt"));
    result.put("attachments", json!(manifest));
    result.put("attachment_digests", files.digests(&manifest).await?);
    Ok(())
}

/// Whether a request has the text and the files of the turn. A long text comes as its hash.
fn has_input(task: &Dictionary, params: &Dictionary) -> bool {
    let payload = task.part("payload");
    let prompt = payload.value("prompt");
    let is_text = match params.named("prompt_sha256") {
        Some(digest) => *digest == hash(str_of(&prompt)),
        None => prompt == params.value("prompt"),
    };
    let files = params.value("attachments");
    let files = if is_true(&files) { files } else { json!([]) };
    let own = payload.named("attachments").cloned();
    is_text && equal(&own.unwrap_or_else(|| json!([])), &files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(status: &str) -> Dictionary {
        let task = json!({
            "status": status, "execution_generation": 2,
            "payload": {"target_profile": "ada", "target_member_id": "one", "prompt": "Hi"},
        });
        Dictionary::of(&task).unwrap()
    }

    #[test]
    fn a_turn_is_over_when_the_room_went_on() {
        assert!(is_retired(&task("running"), &1.into()));
        assert!(!is_retired(&task("running"), &2.into()));
        assert!(!is_retired(&task("stopping"), &2.into()));
        assert!(is_retired(&task("deferred"), &2.into()));
        assert!(!is_retired(&task("deferred"), &3.into()));
        assert!(!is_retired(&task("settled"), &true.into()));
    }

    #[test]
    fn a_long_text_comes_as_its_hash() {
        let params = |value: Value| Dictionary::of(&value).unwrap();
        assert!(has_input(
            &task("running"),
            &params(json!({"prompt": "Hi"}))
        ));
        let digest = hash("Hi");
        let given = params(json!({"prompt_sha256": digest, "attachments": null}));
        assert!(has_input(&task("running"), &given));
        let given = params(json!({"prompt": "Hi", "attachments": [{"name": "a"}]}));
        assert!(!has_input(&task("running"), &given));
    }

    #[test]
    fn a_claim_needs_a_person_and_a_room() {
        assert!(check_claim(&"uid:1".into(), &"room-1".into()).is_ok());
        assert!(check_claim(&"".into(), &"room-1".into()).is_err());
        assert!(check_claim(&"uid:1".into(), &" room-1".into()).is_err());
        assert!(check_claim(&"uid:1".into(), &Value::Null).is_err());
    }
}
