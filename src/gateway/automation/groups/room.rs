//! One group chat of a profile: who is in it, what is said, and its end.

use serde_json::{Value, json};

use super::{
    KEPT,
    control::{METHODS, execution, is_running, must_run, page_size, refused},
    no_driver, peers, store_of,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::{
        bots::reason_of,
        tools::{refusal, refusal_of},
    },
    python::one_line,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true},
    },
    turn::tools::{attributes, some},
};

const ROOMS: &str = "gateway.hosted_rooms";
const INVALID_MEMBER: &str = "gateway.hosted_room_discussion:DiscussionValidationError";
/// The states of a task that is not at its end.
const OPEN: [&str; 5] = ["queued", "running", "stopping", "indeterminate", "deferred"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_group_controls:_group",
        |call, method: String, params: Dictionary, host_scope: Value| async {
            let (owner, actor) = (
                Live::argument(call, "authority"),
                Live::argument(call, "actor"),
            );
            let subject: Value = actor.field("subject").await?;
            let asked = Asked::new(&owner, &actor, subject, is_true(&host_scope));
            asked.answer(&method, &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_disband",
        |call, gateway_id: Value, params: Dictionary| async {
            let service = Live::optional(call, "service");
            let room = Room {
                attached: Live::optional(call, "attached"),
                service,
                store: Live::argument(call, "store"),
                gateway: gateway_id,
            };
            room.disband(&params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_revoke_routes_first",
        |call, room_id: Value| async {
            revoke_routes(&Live::argument(call, "service"), &room_id).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_execution_control",
        |call, method: String, params: Dictionary| async {
            execution(&Live::argument(call, "service"), &method, &params).await
        }
    )
    .keeps(KEPT),
];

/// Who asks about the rooms of a profile.
pub(super) struct Asked<'a> {
    owner: Live<'a>,
    actor: Live<'a>,
    subject: Value,
    sees_all: bool,
}

/// The parts that work for the rooms. `attached` is there also when `service`, which runs the turns, stopped.
struct Room<'a> {
    attached: Option<Live<'a>>,
    service: Option<Live<'a>>,
    store: Live<'a>,
    gateway: Value,
}

impl<'a> Asked<'a> {
    pub(super) fn new(owner: &Live<'a>, actor: &Live<'a>, subject: Value, sees_all: bool) -> Self {
        Self {
            owner: owner.clone(),
            actor: actor.clone(),
            subject,
            sees_all,
        }
    }

    pub(super) async fn answer(&self, method: &str, params: &Dictionary) -> Done<Value> {
        let owner = &self.owner;
        let mut params = params.clone();
        if method == "groups.disband" {
            let check = format!("{ROOMS}:_room_id");
            let id: Value = owner.function(&check, [params.value("room_id")]).await?;
            params.put("room_id", id);
        }
        let store = store_of(owner).await?;
        let find = format!("{ROOMS}:local_authority_gateway_id");
        let gateway = owner.function(&find, ()).await?;
        let attached = owner.child("hosted_room_service").await?;
        let mut service = attached.clone();
        if let Some(found) = &attached {
            let scopes = (found.part("store.scope").await?, store.part("scope").await?);
            if found.field::<Value>("placement").await? != "profile"
                || !owner.function("operator:eq", scopes).await?
            {
                return Err(refusal("profile_mismatch"));
            }
            if !is_running(found).await? {
                service = None;
            }
        }
        let room = Room {
            attached,
            service,
            store,
            gateway,
        };
        let mut writer = Value::Null;
        if let (Some(attached), true) = (&room.attached, params.has("room_id")) {
            if method == "groups.create" {
                // The new room and its owner go into the database together.
                writer = self.subject.clone();
                must_authorize(attached).await?;
            } else {
                self.authorize(attached, &params.value("room_id")).await?;
            }
        }
        self.run(&room, method, &params, &writer).await
    }

    /// Whether this person may see the room.
    async fn authorize(&self, attached: &Live<'_>, room: &Value) -> Done<()> {
        must_authorize(attached).await?;
        attached
            .make("authorize_room", (&self.subject, room))
            .await
            .map(drop)
    }

    async fn run(
        &self,
        room: &Room<'_>,
        method: &str,
        params: &Dictionary,
        writer: &Value,
    ) -> Done<Value> {
        let service = room.service.as_ref();
        match method {
            "groups.attachment.upload" | "groups.attachment.download" => {
                let service = service.ok_or_else(no_driver)?;
                let word = method.rsplit('.').next().unwrap_or_default();
                let find = format!("gateway.session_hosted_attachments:{word}");
                let args = (service, &self.actor, params);
                self.owner.function(&find, args).await
            }
            "groups.send" | "groups.stop" | "groups.continue" | "groups.retry"
            | "groups.discard" | "groups.approve" => {
                let Some(service) = service else {
                    // Nobody took the message, so its sender can send it again.
                    let is_message = method == "groups.send";
                    let admitted = if is_message {
                        false.into()
                    } else {
                        Value::Null
                    };
                    return Err(refused("runtime_coordination_required", &admitted));
                };
                if params.some("room_id").is_none() {
                    return Err(refusal("invalid_params"));
                }
                execution(service, method, params).await
            }
            "groups.members.update" => {
                let service = must_run(service, params)?;
                let (homes, refused) = self.members().await?;
                let mut named = params.clone();
                named.put("eligible_profiles", json!(homes));
                named.put("refused_profiles", json!(refused));
                let room = service
                    .call_named::<Value>("replace_members", (), named.into())
                    .await;
                let room = or_member(&self.owner, room).await?;
                Ok(json!({"room": room}))
            }
            "groups.peer.register" => {
                let service = service.ok_or_else(no_driver)?;
                peers::register(service, params).await
            }
            "groups.capabilities" => self.capabilities(room).await,
            "groups.list" => self.list(room, params).await,
            "groups.create" => self.create(room, params, writer).await,
            "groups.state" => {
                let state = room.call("room_state", params).await?;
                let find = "gateway.hosted_room_context:groups_state_result";
                let named = json!({"placement": "profile"});
                let find = self.owner.other(find);
                find.call_named("", (&room.store, state, service), named)
                    .await
            }
            "groups.log" => room.call("read_events", params).await,
            "groups.rename" => {
                let new = room.call("rename_room", params).await?;
                Ok(json!({"room": new}))
            }
            "groups.context" => {
                let set = "gateway.hosted_room_context:set_room_context";
                let set = self.owner.other(set);
                set.call_named("", [&room.store], placed(params)).await
            }
            "groups.disband" => room.disband(params).await,
            other => Err(HermesError::new("builtins:KeyError", other)),
        }
    }

    /// The profiles that can take part in a room, and those that cannot with the reason.
    async fn members(&self) -> Done<(Live<'a>, Live<'a>)> {
        let find = "gateway.session_hosted_members:member_roster";
        let find = self.owner.other(find);
        let named = json!({"siblings": self.sees_all});
        let found = find.part_of_named("", [&self.owner], named).await?;
        let homes = found.part_of("__getitem__", [0]).await?;
        Ok((homes, found.part_of("__getitem__", [1]).await?))
    }

    async fn capabilities(&self, room: &Room<'_>) -> Done<Value> {
        let owner = &self.owner;
        let (homes, refused) = self.members().await?;
        let homes: Vec<String> = owner.function("builtins:list", [homes]).await?;
        let refused: Vec<String> = owner.function("builtins:list", [refused]).await?;
        let mut names: Vec<_> = homes
            .into_iter()
            .filter(|name| !refused.contains(name))
            .collect();
        names.sort();
        let parts = [
            Object::name("gateway.hosted_rooms:PROTOCOL_VERSION"),
            Object::name("gateway.hosted_rooms:MAX_LOG_LIMIT"),
        ];
        let [version, limit]: [Value; 2] = owner.function("builtins:list", [parts]).await?;
        let methods: Vec<_> = METHODS.iter().map(|method| method.name).collect();
        Ok(json!({
            "protocol_version": version,
            "driver": room.service.is_some(),
            "persistent_process": true,
            "authority_gateway_id": room.gateway,
            "room_link": peers::link(owner).await?,
            "features": [
                "room_identity", "monotonic_log", "replayable_disband", "peer_renewal_horizon",
            ],
            "methods": methods,
            "max_log_limit": limit,
            "seatable_profiles": names,
        }))
    }

    /// One page of the rooms that this person may see. `next_offset` is the place of the next one of them.
    async fn list(&self, room: &Room<'_>, params: &Dictionary) -> Done<Value> {
        let most = page_size(&self.owner).await?;
        let number = async |key: &str, default: i64| {
            let value = params.named(key).cloned();
            let value = value.unwrap_or_else(|| default.into());
            self.owner.function::<i64>("builtins:int", [value]).await
        };
        let limit = number("limit", most).await?;
        let mut place = number("offset", 0).await?;
        let count = |rows: &[Value]| i64::try_from(rows.len()).unwrap_or(i64::MAX);
        let Some(attached) = &room.attached else {
            let rows: Vec<Value> = room.call_as("list_rooms", params).await?;
            let next = (count(&rows) == limit).then_some(place + limit);
            return Ok(json!({"rooms": rows, "next_offset": next}));
        };
        must_authorize(attached).await?;
        let mut found: Vec<Value> = Vec::new();
        let mut next = None;
        while next.is_none() {
            let mut named = params.clone();
            named.put("offset", place);
            let page: Vec<Value> = room.call_as("list_rooms", &named).await?;
            let is_last = count(&page) < limit;
            for row in page {
                if self.may_see(attached, &row["room_id"]).await? {
                    if count(&found) == limit {
                        next = Some(place);
                        break;
                    }
                    found.push(row);
                }
                place += 1;
            }
            if is_last {
                break;
            }
        }
        Ok(json!({"rooms": found, "next_offset": next}))
    }

    async fn may_see(&self, attached: &Live<'_>, room: &Value) -> Done<bool> {
        match self.authorize(attached, room).await {
            Err(error) => {
                let near = &self.owner;
                let reason = reason_of(near, &error).await?;
                if reason.as_deref() == Some("permission_denied") {
                    Ok(false)
                } else {
                    Err(error)
                }
            }
            Ok(()) => Ok(true),
        }
    }

    async fn create(&self, room: &Room<'_>, params: &Dictionary, writer: &Value) -> Done<Value> {
        let owner = &self.owner;
        let (homes, refused) = self.members().await?;
        let wished = params.value("members");
        let check = "gateway.session_hosted_members:refuse_unseatable";
        owner.other(check).make("", (&wished, refused)).await?;
        let check = owner.other("gateway.hosted_room_discussion:validate_roster");
        let named = json!({"local_profiles": homes});
        let members = check.part_of_named("", [wished], named).await;
        let members = or_member(owner, members).await?;
        if let Some(service) = &room.service {
            let mut named = params.clone();
            named.put("owner", writer.clone());
            let new = service
                .call_named::<Value>("create_room", (), named.into())
                .await;
            let new = or_member(owner, new).await?;
            return Ok(json!({"room": new}));
        }
        let mut rows = Vec::new();
        for place in 0..members.length().await? {
            let member = members.part_of("__getitem__", [place]).await?;
            let wanted = ["member_id", "profile", "handle", "target", "display_name"];
            let [id, profile, handle, target, name] = attributes(&member, wanted).await?;
            let target = Dictionary::or_empty(Some(&target));
            let mut row = json!({
                "member_id": id, "profile": profile, "handle": handle, "target": target,
            });
            if let Some(name) = some(&name) {
                row["display_name"] = name.clone();
            }
            rows.push(row);
        }
        let mut named = json!({
            "room_id": params.value("room_id"), "name": params.value("name"), "members": rows,
        });
        let new: Value = match &room.attached {
            Some(attached) if !writer.is_null() => {
                named["owner"] = writer.clone();
                attached.call_named("insert_room", (), named).await?
            }
            _ => {
                named["authority_gateway_id"] = room.gateway.clone();
                let named = Dictionary::or_empty(Some(&named));
                room.call("create_room", &named).await?
            }
        };
        Ok(json!({"room": new}))
    }
}

/// A part that cannot check who asks shows nothing.
async fn must_authorize(attached: &Live<'_>) -> Done<()> {
    let check = attached.child("authorize_room").await?;
    check.map(drop).ok_or_else(|| refusal("permission_denied"))
}

/// An error in the list of members names the member that is wrong.
async fn or_member<T>(near: &Live<'_>, result: Done<T>) -> Done<T> {
    match result {
        Err(error) if is_a(near, &error, &[INVALID_MEMBER]).await? => {
            let line = one_line(&error.text(), 160);
            let line = (!line.is_empty()).then_some(line);
            let refusal = refusal_of("invalid_params", Some("members"));
            Err(refusal.with("detail", line).because(&error))
        }
        result => result,
    }
}

/// The arguments of a function for the rooms of one profile.
fn placed(params: &Dictionary) -> Value {
    let mut named = params.clone();
    named.put("placement", "profile");
    named.into()
}

impl Room<'_> {
    /// A function that works with the rooms in the database.
    async fn call(&self, function: &str, params: &Dictionary) -> Done<Value> {
        self.call_as(function, params).await
    }

    async fn call_as<T: serde::de::DeserializeOwned>(
        &self,
        function: &str,
        params: &Dictionary,
    ) -> Done<T> {
        let function = self.store.other(&format!("{ROOMS}:{function}"));
        function.call_named("", [&self.store], placed(params)).await
    }

    async fn state(&self, room: &Value) -> Done<Value> {
        let mut named = Dictionary::default();
        named.put("room_id", room.clone());
        named.put("include_disbanded", true);
        self.call("room_state", &named).await
    }

    /// Ends a room: first its work stops, then the gateways of members on other computers forget it, and then it is
    /// gone. An error before the last step leaves the room for another try.
    async fn disband(&self, params: &Dictionary) -> Done<Value> {
        let check = format!("{ROOMS}:_room_id");
        let id: Value = self
            .store
            .function(&check, [params.value("room_id")])
            .await?;
        let fence = self
            .store
            .other("tui_gateway.hosted_room_service:disband_fence");
        let args = (&self.attached, &id);
        fence.within("", args, self.end(&id, params)).await
    }

    async fn end(&self, id: &Value, params: &Dictionary) -> Done<Value> {
        let store = &self.store;
        let lock = store.other("tui_gateway.hosted_room_service:route_publication_lock");
        let is_open = |state: &Value| state["disbanded_at"].is_null();
        let state = self.state(id).await?;
        let mut named = Dictionary::default();
        named.put("room_id", id.clone());
        if is_open(&state)
            && self.attached.is_none()
            && is_true(&self.call("room_has_peer_obligations", &named).await?)
        {
            return Err(no_driver());
        }
        if let Some(service) = &self.service
            && is_open(&state)
        {
            let cancel = params.some("cancel_id").cloned();
            let named = json!({
                "cancel_id": cancel.unwrap_or_else(|| "room-disbanded".into()),
                "require_acknowledged": true,
            });
            service.make_named("stop_room", [id], named).await?;
        }
        let found = async {
            let state = self.state(id).await?;
            // Without the part that runs the turns, nobody can stop them.
            if self.service.is_none() && self.has_work(id).await? {
                return Err(no_driver());
            }
            Ok(state)
        };
        let mut state = lock.within("", [&self.attached], found).await?;
        for attempt in 0.. {
            if let Some(attached) = &self.attached
                && is_open(&state)
            {
                let find = "gateway.session_group_controls:_revoke_routes_first";
                store.other(find).make("", (attached, id)).await?;
            }
            let end = async {
                let now = self.state(id).await?;
                let mut named = Dictionary::default();
                named.put("room_id", id.clone());
                named.put("expected_gateway_id", self.gateway.clone());
                named.put("expected_epoch", now["authority_epoch"].clone());
                let done = self.call("disband_room", &named).await;
                Ok((now, done))
            };
            let (now, done) = lock.within("", [&self.attached], end).await?;
            let pending = "persistence.gateway.hosted_rooms:RoomHeldGrantsPendingError";
            match done {
                Err(error) if is_a(store, &error, &[pending]).await? => {
                    if self.attached.is_none() {
                        return Err(no_driver());
                    }
                    if attempt == 2 {
                        return Err(error);
                    }
                    state = now;
                }
                done => return done.map(|gone| json!({"tombstone": gone})),
            }
        }
        Ok(Value::Null)
    }

    async fn has_work(&self, id: &Value) -> Done<bool> {
        let list = self.store.other("gateway.hosted_room_driver:list_tasks");
        for state in OPEN {
            let named = json!({"placement": "profile", "room_id": id, "status": state});
            let tasks: Value = list.call_named("", [&self.store], named).await?;
            if is_true(&tasks) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Tells the gateways of members on other computers that the room ends. A gateway that nobody reaches keeps the room.
async fn revoke_routes(service: &Live<'_>, room: &Value) -> Done<()> {
    let class = "tui_gateway.hosted_room_peer_http:PeerRunsHTTPError";
    match service.make("revoke_room_routes", [room]).await {
        Err(error) if is_a(service, &error, &[class]).await? => {
            Err(refusal("peer_unreachable").because(&error))
        }
        done => done.map(drop),
    }
}
