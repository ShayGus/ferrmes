//! Commands for the rooms go from the older server to the gateway that owns the room. The older server also has rooms
//! of its own, from a time without a gateway. The first gateway takes these rooms over, one time. So a room has always
//! one owner, and no list hides a room that was there before:
//!
//! - A room that only the older server has stays there.
//! - A room that a gateway took over is at the gateway of the root home.
//! - All others are at the gateway of the profile.
//!
//! Without a gateway the older server does the work itself. While a gateway starts, the command waits for it, because
//! that gateway would not see what is written here in the meantime.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use tokio::time::{Instant, sleep};

use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    files::resolve,
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Object, Set, members},
    },
    turn::tools::or_nothing,
};

/// The name in the module of Hermes.
macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.methods_groups_forward:", $name)
    };
}

const BUSY: &str = here!("_OwnerBusy");
const LIST: &str = "groups.list";
const LIST_ALL: &str = "groups.list_all";
/// The code of a command whose owner is there but does not answer.
const LOST: i64 = 5124;
/// These arguments stay in Python.
const KEPT: &[&str] = &["endpoint", "server"];

pub(in crate::gateway::automation) const RULES: &[Rule] =
    &[
        flow!(here!("forwarded"), |call| async {
            let names = Live::name(call, "gateway.session_group_controls:GROUP_METHODS");
            let items: Vec<String> = names.function("builtins:list", [&names]).await?;
            Done::Ok(Set {
                items,
                is_frozen: true,
            })
        }),
        flow!(here!("_home"), |call, params: Dictionary| async {
            let server = Live::argument(call, "server");
            let profile = or_nothing(&params.value("profile"));
            let profile = strip(&profile);
            if !profile.is_empty() {
                let own: Value = server.call("_current_profile_name", ()).await?;
                if strip(&or_nothing(&own)) != profile {
                    let home = server.make("_profile_home", [profile]).await?;
                    let missing = || wrong(format!("profile '{profile}' is unavailable"));
                    let home = home.ok_or_else(missing)?;
                    return home.function::<HermesPath>("pathlib:Path", [&home]).await;
                }
            }
            let home = server.other("hermes_constants:get_hermes_home");
            let home = home.part_of("", ()).await?;
            home.function("pathlib:Path", [&home]).await
        })
        .keeps(KEPT),
        flow!(here!("_root_home"), |call| async {
            // The gateway of this home takes over the rooms of the older server.
            let file = Live::name(call, "gateway.hosted_rooms:default_db_path");
            let file: HermesPath = file.call("", ()).await?;
            let path = file.path.parent().map(Path::to_path_buf);
            Done::Ok(HermesPath {
                path: path.unwrap_or_default(),
            })
        }),
        flow!(here!("_discover"), |call, home: Value| async {
            let find = Live::name(call, "hermes_cli.gateway_runtime:discover_gateway_endpoint");
            find.make_named("", [home], json!({"timeout": 5})).await
        }),
        flow!(here!("owner_endpoint"), |call, home: Value| async {
            endpoint(&Live::name(call, here!("_discover")), &home).await
        }),
        flow!(here!("_standalone_holder"), |call, room_id: String| async {
            let near = Live::name(call, "gateway.hosted_rooms:room_state");
            holder(&near, &room_id).await
        }),
        flow!(
            here!("_standalone_rooms"),
            |call, params: Option<Dictionary>| async {
                let near = Live::name(call, "gateway.hosted_rooms:list_rooms");
                own_rooms(&near, &params.unwrap_or_default()).await
            }
        ),
        flow!(
            here!("_call"),
            |call, rid: Value, home: Value, method: String, params: Value| async {
                let endpoint = Live::argument(call, "endpoint");
                let desk = Desk::of(Live::argument(call, "server"), rid);
                desk.pass(&home, &endpoint, &method, &params).await
            }
        )
        .keeps(KEPT),
        flow!(here!("_busy"), |call, rid: Value, data: Value| async {
            let why = Live::argument(call, "why");
            let why: String = why.function("builtins:str", [&why]).await?;
            Ok(busy(&rid, &why, &data))
        })
        .keeps(&["server", "why"]),
        flow!(
            here!("forward"),
            |call, rid: Value, method: String, params: Dictionary| async {
                let desk = Desk::of(Live::argument(call, "server"), rid);
                desk.forward(&method, params).await
            }
        )
        .keeps(KEPT),
        flow!(
            here!("_list"),
            |call, rid: Value, home: HermesPath, params: Dictionary, method: String| async {
                let desk = Desk::of(Live::argument(call, "server"), rid);
                desk.list(home, &params, &method).await
            }
        )
        .keeps(KEPT),
        flow!(
            here!("forward_bound"),
            |call, rid: Value, method: Value, params: Value| async {
                let near = Live::name(call, here!("forward"));
                let all = Object::name("sys:modules");
                let module = made("operator:getitem", &(all, "tui_gateway.methods_groups"));
                let server = near.made_by("builtins:getattr", (module, "_bound_server"));
                let Some(server) = server.await? else {
                    return Ok(None);
                };
                near.make("", (server, rid, method, params)).await
            }
        ),
        flow!(here!("local_rooms"), |call, rooms: Vec<Dictionary>| async {
            let near = Live::name(
                call,
                "gateway.hosted_rooms_gateway_import:handoff_gateway_id",
            );
            let taken: Value = near.call("", ()).await?;
            let mut rooms = rooms;
            rooms.retain(|room| room.value("authority_gateway_id") != taken);
            Ok(rooms)
        }),
    ];

fn wrong(text: String) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

/// The answer to a command that did not work.
fn refused(id: &Value, code: i64, text: &str, data: &Value) -> Value {
    let mut error = json!({"code": code, "message": text});
    if !data.is_null() {
        error["data"] = data.clone();
    }
    json!({"jsonrpc": "2.0", "id": id, "error": error})
}

fn busy(id: &Value, why: &str, data: &Value) -> Value {
    let text = format!("The Hermes gateway is not ready yet ({why}). Try again in a moment.");
    refused(id, LOST, &text, data)
}

fn answered(id: &Value, result: impl Into<Value>) -> Value {
    let result: Value = result.into();
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// The way to the gateway of a home. `None` when no gateway serves this home.
async fn endpoint<'a>(near: &Live<'a>, home: &Value) -> Done<Option<Live<'a>>> {
    let number = |name: &str| {
        let name = format!("tui_gateway.methods_groups_forward:{name}");
        async move {
            near.other("copy:copy")
                .call::<f64>("", [Object::name(&name)])
                .await
        }
    };
    let end = Instant::now() + Duration::from_secs_f64(number("READY_WAIT_S").await?);
    loop {
        let found = near.other(here!("_discover")).part_of("", [home]).await?;
        let state: Value = found.field("state").await?;
        let state = str_of(&state);
        match state.as_str() {
            // An old gateway never takes rooms over, and a new one takes over also what comes now.
            "absent" | "incompatible" => return Ok(None),
            "ready" => {
                if let Some(endpoint) = found.child("endpoint").await? {
                    return Ok(Some(endpoint));
                }
            }
            "starting" | "draining" if Instant::now() < end => {
                sleep(Duration::from_secs_f64(number("_READY_POLL_S").await?)).await;
                continue;
            }
            _ => {}
        }
        let reason: Value = found.field("reason_code").await?;
        let reason = or_nothing(&reason);
        return Err(HermesError::new(
            BUSY,
            if reason.is_empty() { state } else { reason },
        ));
    }
}

/// The file with the rooms of the older server, if there is one.
async fn own_file(near: &Live<'_>) -> Done<Option<PathBuf>> {
    let find = "gateway.hosted_rooms:default_db_path";
    let file: HermesPath = near.function(find, ()).await?;
    Ok(Some(file.path).filter(|file| file.is_file()))
}

/// Who has a room of the older server: a gateway that took it over, or still the older server.
async fn holder(near: &Live<'_>, room: &str) -> Done<Option<&'static str>> {
    if own_file(near).await?.is_none() {
        return Ok(None);
    }
    let store = near.other("tui_gateway.methods_groups:_active_store");
    let store = store.part_of("", ()).await?;
    let named = json!({"placement": "shared", "room_id": room, "include_disbanded": true});
    let state = near.other("gateway.hosted_rooms:room_state");
    let found: Dictionary = match state.call_named("", [store], named).await {
        Err(error)
            if is_a(
                near,
                &error,
                &["persistence.gateway.hosted_rooms:HostedRoomError"],
            )
            .await? =>
        {
            return Ok(None);
        }
        found => found?,
    };
    let taken = "gateway.hosted_rooms_gateway_import:handoff_gateway_id";
    let taken: String = near.function(taken, ()).await?;
    let is_taken = str_of(&found.value("authority_gateway_id")) == taken;
    Ok(Some(if is_taken { "gateway" } else { "local" }))
}

/// The rooms that the older server still has.
async fn own_rooms(near: &Live<'_>, params: &Dictionary) -> Done<Value> {
    if own_file(near).await?.is_none() {
        return Ok(json!([]));
    }
    let store = near.other("tui_gateway.methods_groups:_active_store");
    let store = store.part_of("", ()).await?;
    let named = json!({
        "placement": "shared", "limit": Object::name("gateway.hosted_rooms:MAX_ROOM_LIST_LIMIT"),
        "include_disbanded": params.value("include_disbanded") == true,
    });
    let list = near.other("gateway.hosted_rooms:list_rooms");
    let rooms: Value = list.call_named("", [store], named).await?;
    near.function(here!("local_rooms"), [rooms]).await
}

/// The rooms in an answer.
fn rooms_of(answer: &Value) -> Vec<Value> {
    members(&answer["result"]["rooms"])
        .cloned()
        .unwrap_or_default()
}

fn room_id(room: &Value) -> String {
    str_of(&room["room_id"])
}

/// One command that came to the older server.
struct Desk<'a> {
    server: Live<'a>,
    id: Value,
}

impl<'a> Desk<'a> {
    fn of(server: Live<'a>, id: Value) -> Self {
        Self { server, id }
    }

    /// Gives the command to the gateway. No answer counts as an answer: the older server never does the work then.
    async fn pass(
        &self,
        home: &Value,
        endpoint: &Live<'a>,
        method: &str,
        params: &Value,
    ) -> Done<Value> {
        let near = &self.server;
        let send = near.other("tui_gateway.owner_forward:forward_rpc");
        let result = match except(
            send.call::<Value>("", (home, endpoint, method, params))
                .await,
        )? {
            Ok(result) => Dictionary::of(&result).unwrap_or_default(),
            Err(error) => {
                let text: String = near.function("builtins:str", [&error]).await?;
                let refusal = "hermes_cli.gateway_client:GatewayRPCError";
                if is_a(near, &error, &[refusal]).await? {
                    let code = error.field("code").as_i64().unwrap_or(5000);
                    let data = error.field("data");
                    let is_empty = !crate::gateway::rules::values::is_true(data);
                    let data = if is_empty { &Value::Null } else { data };
                    return Ok(refused(&self.id, code, &text, data));
                }
                tracing::warn!(
                    "Group Chat {method}: the gateway that owns it did not answer: {text}"
                );
                let text = "The Hermes gateway did not answer. Try again.";
                return Ok(refused(&self.id, LOST, text, &Value::Null));
            }
        };
        let mut result = result;
        if method == "groups.state" {
            // This program cannot see what happens at the other one, so its windows must look there again and again.
            result.remove(&"change_events".into());
        }
        if method == "groups.capabilities"
            && let Some(names) = members(&result.value("methods"))
        {
            let known: Set<Value> = near.function(here!("forwarded"), ()).await?;
            let names = names.iter().filter(|name| known.items.contains(name));
            let names: Vec<_> = names.cloned().collect();
            result.put("methods", names);
        }
        Ok(answered(&self.id, result))
    }

    /// The answer of the gateway. `None` when the older server does the work itself.
    async fn forward(&self, method: &str, params: Dictionary) -> Done<Option<Value>> {
        let near = &self.server;
        let known: Set<Value> = near.function(here!("forwarded"), ()).await?;
        if !known.items.iter().any(|name| name == method) {
            return Ok(None);
        }
        // Nobody has a message that ends here, so the window can send it again.
        let data = if method == "groups.send" {
            json!({"admitted": false})
        } else {
            Value::Null
        };
        match self.to_owner(method, params, &data).await {
            Err(error) if is_a(near, &error, &[BUSY]).await? => {
                let why: String = near.function("builtins:str", [&error]).await?;
                Ok(Some(busy(&self.id, &why, &data)))
            }
            Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => {
                let text: String = near.function("builtins:str", [&error]).await?;
                Ok(Some(refused(&self.id, 4000, &text, &data)))
            }
            done => done,
        }
    }

    async fn to_owner(
        &self,
        method: &str,
        mut params: Dictionary,
        data: &Value,
    ) -> Done<Option<Value>> {
        let near = &self.server;
        let mut home: Value = near.function(here!("_home"), (near, &params)).await?;
        let room = or_nothing(&params.value("room_id"));
        let mut is_taken = false;
        if !room.is_empty() {
            let holder: Option<String> =
                near.function(here!("_standalone_holder"), [&room]).await?;
            match holder.as_deref() {
                Some("local") => return Ok(None),
                Some("gateway") => {
                    // The gateway of the root home answers for its own profile, whoever asks.
                    is_taken = true;
                    home = near.function(here!("_root_home"), ()).await?;
                    params.remove(&"profile".into());
                }
                _ => {}
            }
        }
        if method == LIST || method == LIST_ALL {
            let args = (near, &self.id, home, params, method);
            return near.function(here!("_list"), args).await;
        }
        let endpoint = near.made_by(here!("owner_endpoint"), [&home]).await?;
        if let Some(endpoint) = endpoint {
            let args = (near, &self.id, home, endpoint, method, params);
            return near.function(here!("_call"), args).await.map(Some);
        }
        if is_taken {
            // The older server has only an old copy, and nobody would ever see a change there.
            let text = "The Hermes gateway that holds this Group Chat is not running. Start it and \
                        try again.";
            return Ok(Some(refused(&self.id, LOST, text, data)));
        }
        Ok(None)
    }

    /// One list with all rooms: those of the gateway of the profile, those of the older server, and for a profile with
    /// a name also those that the gateway of the root home took over.
    async fn list(
        &self,
        home: HermesPath,
        params: &Dictionary,
        method: &str,
    ) -> Done<Option<Value>> {
        let near = &self.server;
        let find = here!("owner_endpoint");
        let endpoint = near.made_by(find, [&home]).await?;
        let root: HermesPath = near.function(here!("_root_home"), ()).await?;
        let mut taken = BTreeSet::new();
        if let Some(file) = own_file(near).await? {
            let list = "gateway.hosted_rooms_gateway_import:handed_room_ids";
            let ids: Set<String> = near.function(list, [HermesPath { path: file }]).await?;
            taken.extend(ids.items);
        }
        let mut root_endpoint = None;
        if !taken.is_empty() && resolve(&home.path) != resolve(&root.path) {
            root_endpoint = near.made_by(find, [&root]).await?;
        }
        if endpoint.is_none() && root_endpoint.is_none() {
            return Ok(None);
        }
        let pass = near.other(here!("_call"));
        let mut answer = match endpoint {
            None => answered(&self.id, json!({"rooms": [], "next_offset": null})),
            Some(endpoint) => {
                pass.call("", (near, &self.id, &home, endpoint, method, params))
                    .await?
            }
        };
        let offset = str_of(params.some("offset").unwrap_or(&json!(0)));
        if answer.get("error").is_some() || offset != "0" {
            return Ok(Some(answer));
        }
        let more: Value = near.function(here!("_standalone_rooms"), [params]).await?;
        let mut more = members(&more).cloned().unwrap_or_default();
        if let Some(endpoint) = root_endpoint {
            let wanted = json!({
                "include_disbanded": params.value("include_disbanded") == true,
                "limit": Object::name("gateway.hosted_rooms:MAX_ROOM_LIST_LIMIT"),
            });
            let args = (near, &self.id, &root, endpoint, LIST, wanted);
            let page: Value = pass.call("", args).await?;
            if page.get("error").is_some() {
                return Ok(Some(page));
            }
            let rooms = rooms_of(&page).into_iter();
            more.extend(rooms.filter(|room| taken.contains(&room_id(room))));
        }
        if method == LIST_ALL {
            let find = "tui_gateway.methods_groups:_requested_profile";
            let profile: Value = near.function(find, [params]).await?;
            for room in &mut more {
                room["profile"] = profile.clone();
            }
        }
        let mut rooms = rooms_of(&answer);
        let mut seen: BTreeSet<_> = rooms.iter().map(room_id).collect();
        for room in more {
            if seen.insert(room_id(&room)) {
                rooms.push(room);
            }
        }
        answer["result"]["rooms"] = rooms.into();
        Ok(Some(answer))
    }
}
