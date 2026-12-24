//! Members of a group chat that live on another gateway. A signed grant lets the room of one gateway ask a bot of
//! another one, and only for this room.

use serde_json::{Value, json};

use super::{KEPT, store_of};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::{bots::reason_of, tools::refusal},
    busy::{fields, made},
    python::{equal, is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_word, members},
    },
    turn::tools::attributes,
};

const SERVED: &str = "gateway.session_authorities:served_profile_name";
const OWN_ID: &str = "gateway.hosted_rooms:local_authority_gateway_id";
const LINK: &str = "gateway.session_group_peers:room_link";
const PEER: &str = "gateway.hosted_room_peer";
const PEER_ERROR: &str = "gateway.hosted_room_peer:HostedRoomPeerError";
const HTTP_ERROR: &str = "tui_gateway.hosted_room_peer_http:PeerRunsHTTPError";
const ENDS: &str = "room_disbanding_retry";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_group_peers:_api_server", |call| async {
        server(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(LINK, |call| async {
        link(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_group_peers:dispatch_target",
        |call, method: String, params: Dictionary| async {
            let owner = Live::argument(call, "authority");
            if method == "groups.peer.invite" {
                invite(&owner, &params).await
            } else {
                revoke(&owner, &params).await
            }
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_peers:_invite",
        |call, params: Dictionary| async {
            invite(&Live::argument(call, "authority"), &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_peers:_revoke",
        |call, params: Dictionary| async {
            revoke(&Live::argument(call, "authority"), &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_peers:_probe",
        |call, grant: Value, scope: Dictionary| async {
            let client = Live::argument(call, "client");
            probe(&client, &grant, &Live::argument(call, "catalog"), &scope).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_peers:register",
        |call, params: Dictionary| async {
            register(&Live::argument(call, "service"), &params).await
        }
    )
    .keeps(KEPT),
];

/// The web server of the gateway, which the other gateways talk to.
async fn server<'a>(owner: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Some(adapters) = owner.child("runner.adapters").await? else {
        return Ok(None);
    };
    adapters
        .make("get", [Object::name("gateway.config:Platform.API_SERVER")])
        .await
}

/// The name of the profile that an authority serves.
async fn name_of(owner: &Live<'_>) -> Done<Value> {
    let own: Value = owner.field("profile_id").await?;
    owner.function(SERVED, [made("pathlib:Path", &[own])]).await
}

/// Whether another gateway can have a member here, or else the first thing that is missing.
pub(super) async fn link(owner: &Live<'_>) -> Done<Value> {
    let no = |reason: &str| Ok(json!({"enabled": false, "reason": reason}));
    let profile = name_of(owner).await?;
    let Some(server) = server(owner).await? else {
        return no("api_server_required");
    };
    let store = server.child("_run_idempotency_store").await?;
    let lasts = match &store {
        Some(store) => {
            let [lasts] = attributes(store, ["durable"]).await?;
            is_true(&lasts)
        }
        None => false,
    };
    if !lasts {
        return no("durable_run_storage_required");
    }
    let find = format!("{PEER}:gateway_room_grant_secret_available");
    if !is_true(&owner.function(&find, ()).await?) {
        return no("gateway_roomlink_secret_unavailable");
    }
    let find = "gateway.platforms.api_server_room_grants:_local_room_catalog";
    let own: Value = owner.function(OWN_ID, ()).await?;
    let catalog = owner.function::<Tuple<(Value, Value)>>(find, (server, &profile, own));
    let catalog = match catalog.await {
        Err(error) => {
            let classes = [
                "builtins:OSError",
                "builtins:RuntimeError",
                "sqlite3:Error",
                "builtins:TypeError",
                "builtins:ValueError",
            ];
            // For example the approvals are off. A turn for somebody far away never runs without them.
            return if is_a(owner, &error, &classes).await? {
                no("execution_policy_unsupported")
            } else {
                Err(error)
            };
        }
        Ok(found) => found.items.1,
    };
    let endpoint = catalog["endpoint"].clone();
    if !is_true(&endpoint["available"]) {
        return no("endpoint_required");
    }
    Ok(json!({"enabled": true, "profile": profile, "catalog": catalog, "endpoint": endpoint}))
}

/// Makes a grant for one member of one room of another gateway.
pub(super) async fn invite(owner: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let names = [
        "room_id",
        "home_install_id",
        "authority_gateway_id",
        "member_id",
    ];
    let epoch = params.value("authority_epoch").as_i64();
    let is_time = |key: &str| params.named(key).is_none_or(Value::is_number);
    if names.iter().any(|name| text_of(params, name).is_none())
        || epoch.is_none_or(|epoch| epoch < 1)
        || !is_time("ttl_seconds")
        || !is_time("status_ttl_seconds")
    {
        return Err(refusal("invalid_params"));
    }
    let link: Value = owner.function(LINK, [owner]).await?;
    if link["enabled"] != true {
        return Err(refusal("room_link_unavailable"));
    }
    let find = "gateway.platforms.api_server_room_grants:_issue_invitation";
    let args = (server(owner).await?, params, &link["profile"]);
    let invitation: Value = owner.function(find, args).await?;
    Ok(json!({
        "grant": invitation["grant"],
        "target_profile": invitation["target_profile"],
        "catalog": invitation["catalog"],
        "endpoint": invitation["catalog"]["endpoint"],
    }))
}

/// Takes back all grants for one room.
pub(super) async fn revoke(owner: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let Some(grant) = text_of(params, "grant") else {
        return Err(refusal("invalid_params"));
    };
    let secret = made(&format!("{PEER}:gateway_room_grant_secret"), &json!([]));
    let read = owner.other(&format!("{PEER}:decode_room_grant"));
    let named = json!({"permission": "status"});
    let claims = read.call_named::<Value>("", (secret, grant), named).await;
    let claims = match claims {
        Err(error) if is_a(owner, &error, &[PEER_ERROR]).await? => {
            return Err(refusal("invalid_room_grant").because(&error));
        }
        claims => claims?,
    };
    let own: Value = owner.function(OWN_ID, ()).await?;
    if claims["target_profile"] != name_of(owner).await? || claims["target_install_id"] != own {
        return Err(refusal("permission_denied"));
    }
    let end = claims.get("status_expires_at");
    let end = end.unwrap_or(&claims["expires_at"]);
    let end = made("builtins:float", &[end]);
    let named = json!({"placement": "shared", "claims": claims, "expires_at": end});
    let revoke = owner.other("gateway.hosted_rooms:revoke_room_grant_scope");
    revoke
        .make_named("", [store_of(owner).await?], named)
        .await?;
    Ok(json!({"revoked": true}))
}

/// A text with something in it.
fn text_of<'b>(params: &'b Dictionary, key: &str) -> Option<&'b str> {
    let text = params.named(key)?.as_str()?;
    (!text.is_empty()).then_some(text)
}

/// Asks the gateway of the member if the grant is good, for the same room and with the same abilities.
async fn probe(
    client: &Live<'_>,
    grant: &Value,
    catalog: &Live<'_>,
    scope: &Dictionary,
) -> Done<()> {
    let ask = async {
        let named = json!({"grant": grant});
        let probe: Dictionary = client.call_named("probe", (), named).await?;
        let read = client.other(&format!("{PEER}:GatewayRoomCatalog.from_mapping"));
        let live = read.part_of("", [probe.value("catalog")]).await?;
        Ok((probe, live))
    };
    let (answer, live) = match ask.await {
        Err(error) if is_a(client, &error, &[HTTP_ERROR]).await? => {
            let get = client.other("builtins:getattr");
            let code: Value = get.call("", (&error, "error_code")).await?;
            let known = ["invalid_room_grant", "room_reauthorization_required"];
            let code = code.as_str().filter(|code| known.contains(code));
            return Err(refusal(code.unwrap_or("peer_unreachable")).because(&error));
        }
        Err(error) if is_a(client, &error, &[PEER_ERROR]).await? => {
            return Err(refusal("peer_target_mismatch").because(&error));
        }
        answer => answer?,
    };
    let is_same: bool = client.function("operator:eq", (live, catalog)).await?;
    let mut rows = scope.0.iter();
    if !is_same || !rows.all(|(key, value)| equal(&answer.value(&str_of(key)), value)) {
        return Err(refusal("peer_target_mismatch"));
    }
    Ok(())
}

/// A member on another gateway, with the grant that its gateway made.
struct Member<'a> {
    service: Live<'a>,
    room: Value,
    id: Value,
    profile: Value,
    grant: Value,
    url: Value,
    catalog: Live<'a>,
}

/// Binds a grant to the member of the room. The gateway of the member must know it, and it must be the one that the
/// room names.
pub(super) async fn register(service: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let names = ["room_id", "member_id", "target_profile", "grant"];
    if names.iter().any(|name| text_of(params, name).is_none()) {
        return Err(refusal("invalid_params"));
    }
    let read = async {
        let check = format!("{PEER}:validate_room_link_url");
        let place: Tuple<(Value, Value)> = service
            .function(&check, [params.value("target_url")])
            .await?;
        let read = service.other(&format!("{PEER}:GatewayRoomCatalog.from_mapping"));
        let catalog = read.part_of("", [params.value("catalog")]).await?;
        Ok((place.items, catalog))
    };
    let ((url, security), catalog) = match read.await {
        Err(error) => {
            let classes = [PEER_ERROR, "builtins:TypeError", "builtins:KeyError"];
            return if is_a(service, &error, &classes).await? {
                Err(refusal("invalid_params").because(&error))
            } else {
                Err(error)
            };
        }
        found => found?,
    };
    let [room, id, profile, grant] = names.map(|name| params.value(name));
    let member = Member {
        service: service.clone(),
        room,
        id,
        profile,
        grant,
        url,
        catalog,
    };
    let place = member.check().await?;
    let installation: Value = member.catalog.field("installation_id").await?;
    member.bind(place).await?;
    Ok(json!({
        "registered": true,
        "mode": "direct",
        "transport_security": security,
        "target_install_id": installation,
        "target_profile": member.profile,
    }))
}

/// The gateway of a room, and how many times the room changed it.
type Place = Tuple<(Value, Value)>;

impl<'a> Member<'a> {
    async fn place(&self) -> Done<Place> {
        self.service.call("route_authority", [&self.room]).await
    }

    fn named(&self) -> Value {
        json!({
            "room_id": self.room, "member_id": self.id, "target_url": self.url, "grant": self.grant,
        })
    }

    /// The gateway of the member shall forget the grant, as soon as the end of the room is clear.
    async fn hold(&self) -> Done<()> {
        let hold = self
            .service
            .make_named("hold_grant_revoke", (), self.named());
        hold.await.map(drop)
    }

    /// The gateway of the member shall forget the grant.
    async fn owe(&self, client: Option<&Live<'_>>) -> Done<()> {
        let mut named = self.named();
        if let Some(client) = client {
            named["client"] = json!(client);
        }
        let owe = self.service.make_named("owe_grant_revoke", (), named);
        owe.await.map(drop)
    }

    /// Whether the room really names this member. A room that ends gives its error here, after it noted the grant.
    async fn check(&self) -> Done<Place> {
        let service = &self.service;
        let look = async {
            let place = service.hold("peer_route_lock", self.place()).await?;
            let room: Value = service.call("_room", [&self.room]).await?;
            Ok((place, room))
        };
        let gone = "persistence.gateway.hosted_rooms:RoomNotFoundError";
        let (place, room, over, is_ending) = match look.await {
            Ok((place, room)) => (Some(place), room, None, false),
            Err(error) if is_a(service, &error, &[gone]).await? => {
                let room: Value = service.call("ended_room", [&self.room]).await?;
                if room.is_null() {
                    return Err(error);
                }
                (None, room, Some(error), false)
            }
            Err(error) if reason_of(service, &error).await?.as_deref() == Some(ENDS) => {
                let state = service.other("gateway.hosted_rooms:room_state");
                let store = service.part("store").await?;
                let named = json!({
                    "placement": service.field::<Value>("placement").await?,
                    "room_id": self.room,
                    "include_disbanded": true,
                });
                let room = state.call_named("", [store], named).await?;
                (None, room, Some(error), true)
            }
            Err(error) => return Err(error),
        };
        let mismatch = || refusal("peer_target_mismatch");
        if !self.is_named_by(&room).await? {
            return Err(mismatch());
        }
        if let Some(error) = over {
            let gateway = &room["authority_gateway_id"];
            let named = json!({
                "room_id": self.room, "member_id": self.id, "home_install_id": gateway,
                "authority_gateway_id": gateway, "authority_epoch": room["authority_epoch"],
            });
            let matches = service.other(&format!("{PEER}:room_grant_matches_scope"));
            let matches: Value = matches.call_named("", [&self.grant], named).await?;
            if !is_true(&matches) {
                return Err(mismatch());
            }
            if is_ending {
                self.hold().await?;
            } else {
                self.owe(None).await?;
            }
            return Err(error);
        }
        place.ok_or_else(mismatch)
    }

    /// The grant goes only to the address that the room has for this member.
    async fn is_named_by(&self, room: &Value) -> Done<bool> {
        let mut all = room["members"].as_array().into_iter().flatten();
        let member = all.find(|member| member["member_id"] == self.id);
        let target = member.map_or(&Value::Null, |member| &member["target"]);
        let names = [
            "installation_id",
            "catalog_digest",
            "execution_policy.target_profile",
            "endpoint_url",
        ];
        let known: [Value; 4] = fields(&self.catalog, &names).await?;
        let [installation, digest, profile, url] = known;
        Ok(is_word(&target["kind"], "peer")
            && target["installation_id"] == installation
            && target["capability_digest"] == digest
            && target["profile"] == self.profile
            && self.profile == profile
            && self.url == url)
    }

    /// Asks the gateway of the member, and then writes the way to it, when the room is still the same.
    async fn bind(&self, place: Place) -> Done<()> {
        let service = &self.service;
        let wanted = ["text", "attachments", "protocol_versions", "link_modes"];
        let known: [Value; 4] = fields(&self.catalog, &wanted).await?;
        let [text, files, versions, modes] = known;
        let version = Object::name(&format!("{PEER}:PROTOCOL_VERSION"));
        let version: Value = service.function("builtins:int", [version]).await?;
        let has = |all: &Value, one: &Value| members(all).is_some_and(|all| all.contains(one));
        if !is_true(&text)
            || is_true(&files)
            || !has(&versions, &version)
            || !has(&modes, &"direct".into())
        {
            return Err(refusal("peer_target_unsupported"));
        }
        let (gateway, epoch) = &place.items;
        let store = service.part("store").await?;
        let placement: Value = service.field("placement").await?;
        let new = service.other("tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient");
        let named = json!({
            "base_url": self.url, "api_key": "", "receipt_store": store, "receipt_placement": placement,
        });
        let client = new.part_of_named("", (), named).await?;
        let scope = json!({
            "room_id": self.room, "home_install_id": gateway, "authority_gateway_id": gateway,
            "authority_epoch": epoch, "member_id": self.id, "target_profile": self.profile,
        });
        let ask = service.other("gateway.session_group_peers:_probe");
        ask.make("", (&client, &self.grant, &self.catalog, scope))
            .await?;
        let route = self.route(&store, &placement, gateway).await?;
        let lock = service.hold("peer_route_lock", self.publish(&place, &route, &client));
        let Some(error) = lock.await? else {
            return Ok(());
        };
        // The gateway of the member saw the grant already, so somebody must tell it to forget it.
        if reason_of(service, &error).await?.as_deref() == Some(ENDS) {
            self.hold().await?;
        } else {
            self.owe(Some(&client)).await?;
        }
        Err(error)
    }

    async fn route(&self, store: &Live<'a>, placement: &Value, gateway: &Value) -> Done<Live<'a>> {
        let identity = store.other("tui_gateway.hosted_room_peer_transport:route_identity");
        let named = json!({
            "store": store, "placement": placement, "home_install_id": gateway, "room_id": self.room,
            "member_id": self.id,
        });
        let identity: Tuple<(Value, Value)> = identity.call_named("", (), named).await?;
        let (scope, trace) = identity.items;
        let wanted = [
            "installation_id",
            "catalog_digest",
            "execution_policy.policy_digest",
        ];
        let known: [Value; 3] = fields(&self.catalog, &wanted).await?;
        let [installation, digest, policy] = known;
        let new = store.other("tui_gateway.hosted_room_peer_transport:PeerMemberRoute");
        let named = json!({
            "home_install_id": gateway,
            "member_id": self.id,
            "target_install_id": installation,
            "target_profile": self.profile,
            "capability_digest": digest,
            "execution_policy_digest": policy,
            "cancellation_scope_id": scope,
            "trace_id": trace,
            "grant": self.grant,
        });
        new.part_of_named("", (), named).await
    }

    /// Writes the way to the member. The answer is the error that keeps it from that.
    async fn publish(
        &self,
        place: &Place,
        route: &Live<'_>,
        client: &Live<'_>,
    ) -> Done<Option<HermesError>> {
        let service = &self.service;
        let room_error = "persistence.gateway.hosted_rooms:HostedRoomError";
        match self.place().await {
            Ok(now) if now == *place => {}
            Ok(_) => return Ok(Some(refusal("peer_target_mismatch"))),
            Err(error) => {
                let is_known = is_a(service, &error, &[room_error]).await?
                    || reason_of(service, &error).await?.as_deref() == Some(ENDS);
                return if is_known {
                    Ok(Some(error))
                } else {
                    Err(error)
                };
            }
        }
        let named = json!({
            "room_id": self.room, "member_id": self.id, "route": route, "client": client,
            "target_url": self.url, "catalog": self.catalog,
        });
        let full = "persistence.gateway.hosted_rooms:OwedRevokesFullError";
        match service.make_named("register_peer_route", (), named).await {
            Err(error) if is_a(service, &error, &[full]).await? => Ok(Some(error)),
            done => done.map(|_| None),
        }
    }
}
