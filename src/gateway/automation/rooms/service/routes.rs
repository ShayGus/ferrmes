//! The ways to the members on other gateways. A way goes to the disk first and counts only then, so no way gets lost
//! with a restart.

use serde_json::{Value, json};

use super::{
    KEPT, LISTS, NOT_OURS, PEER_CLIENT, PLANS, ROUTES, Route, Seat, Service, VERSION,
    runtime_error, seat,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::{rooms::links::catalog::Catalog, tools::refusal},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, Record, Tuple, members},
    },
    turn::tools::{inside, or_nothing, tell},
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.register_peer_route",
        |call,
         room_id: String,
         member_id: String,
         route: Record<Dictionary>,
         target_url: Option<String>,
         catalog: Option<Record<Catalog>>| async {
            let new = New {
                seat: seat(room_id, member_id),
                route: Route(route.fields),
                client: Live::argument(call, "client"),
                url: target_url,
                catalog: catalog.map(|catalog| catalog.fields),
            };
            Service::of(call).register(new).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._save_link",
        |call, link: Dictionary| async {
            let service = Service::of(call);
            let make = service
                .0
                .other("gateway.hosted_room_links:make_stored_link");
            let link: Value = make.call_named("", (), json!(link)).await?;
            let save = "gateway.hosted_room_links:save_room_link";
            service.in_store::<()>(save, vec![link], json!({})).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.route_authority",
        |call, room_id: Value| async {
            let items = Service::of(call).may_change(&room_id).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._owned_authority",
        |call, room_id: Value| async {
            let service = Service::of(call);
            let (gateway, epoch) = owner_of(&service.room(&room_id).await?);
            if gateway != service.own_id().await? {
                let text = "This Group Chat is managed by another gateway.";
                return Err(HermesError::new(NOT_OURS, text));
            }
            Ok(Tuple {
                items: (gateway, epoch),
            })
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._rotate_route_grant",
        |call,
         room_id: String,
         member_id: String,
         grant: String,
         catalog: Option<Record<Catalog>>,
         previous: Option<String>| async {
            let catalog = catalog.map(|catalog| catalog.fields);
            let seat = seat(room_id, member_id);
            Service::of(call)
                .renew(&seat, &grant, catalog, previous.as_deref())
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._set_route_status",
        |call, room_id: String, member_id: String, status: String| async {
            Service::of(call)
                .set_state(&seat(room_id, member_id), &status)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._member_is_peer",
        |call, room_id: Value, member_id: String| async {
            Service::of(call).is_remote(&room_id, &member_id).await
        }
    ),
];

/// A way that the gateway checked already.
struct New<'a> {
    seat: Seat,
    route: Route,
    client: Live<'a>,
    /// The address. A way without one lives only until the next restart.
    url: Option<String>,
    catalog: Option<Catalog>,
}

/// The gateway of a room, and the number of its time as the owner.
/// `tui_gateway.hosted_room_service:_authority` of Hermes.
pub(super) fn owner_of(room: &Dictionary) -> (String, i64) {
    let epoch = room.value("authority_epoch").as_i64();
    let gateway = str_of(&room.value("authority_gateway_id"));
    (gateway, epoch.unwrap_or_default())
}

impl<'a> Service<'a> {
    /// The owner of a room whose ways can change now. While the room goes away, no new way can start.
    pub(super) async fn may_change(&self, room: &Value) -> Done<(String, i64)> {
        if self
            .0
            .call("_disbanding_rooms.__contains__", [room])
            .await?
        {
            // The room can stay in the end, so this error must not take the permit away.
            return Err(refusal("room_disbanding_retry"));
        }
        self.owned(room).await
    }

    async fn register(&self, new: New<'a>) -> Done<()> {
        let New {
            seat,
            mut route,
            client,
            url,
            catalog,
        } = new;
        if self
            .hook(Some(&client), "bind_receipt_store")
            .await?
            .is_some()
        {
            let [store, placement] = ["store", "placement"].map(|name| inside(&self.0, name));
            let named = json!({"placement": placement});
            client
                .make_named("bind_receipt_store", [store], named)
                .await?;
        }
        if let Some(catalog) = catalog {
            if route.text("execution_policy_digest").is_empty() {
                route = route.with("execution_policy_digest", catalog.policy_digest());
            }
            if route.text("capability_digest") != catalog.catalog_digest
                || route.text("execution_policy_digest") != catalog.policy_digest()
            {
                let text = "peer route does not match its target catalog";
                return Err(HermesError::new("builtins:ValueError", text));
            }
            if let Some(url) = url {
                let part = |name: &str| route.0.value(name);
                let link = json!({
                    "room_id": seat.items.0, "member_id": seat.items.1, "target_url": url,
                    "target_profile": part("target_profile"), "grant": part("grant"),
                    "catalog": catalog.in_python(),
                    "cancellation_scope_id": part("cancellation_scope_id"),
                    "trace_id": part("trace_id"),
                });
                self.0.make_named("_save_link", (), link).await?;
            }
        }
        self.publish_route(&seat, &route, Some(client)).await?;
        self.wake().await
    }

    /// The way counts from now on. `tui_gateway.hosted_room_service:HostedRoomService._publish_route` of Hermes.
    async fn publish_route(
        &self,
        seat: &Seat,
        route: &Route,
        client: Option<Live<'a>>,
    ) -> Done<()> {
        let publish = async {
            let mut client = client;
            let (known, now) = (self.route(seat).await?, self.client(seat).await?);
            let is_same =
                known.is_some_and(|known| known.with("grant", route.0.value("grant")) == *route);
            if is_same
                && let (Some(new), Some(now)) = (&client, now)
                && new.is_one_of(&[PEER_CLIENT]).await?
                && now.is_one_of(&[PEER_CLIENT]).await?
                && new.field::<Value>("base_url").await? == now.field::<Value>("base_url").await?
            {
                // A turn asks with the old client now, and it knows which questions the person saw.
                client = Some(now);
            }
            self.0.put("peer_routes", seat, route.in_python()).await?;
            self.locked(LISTS, self.0.put("_peer_route_status", seat, "ready"))
                .await?;
            self.0.set("_may_owe_revokes", true).await?;
            match client {
                Some(client) => self.0.put("peer_clients", seat, client).await,
                None => Ok(()),
            }
        };
        self.locked(PLANS, publish).await
    }

    /// Whether the member is on another gateway.
    pub(in crate::gateway::automation::rooms) async fn is_remote(
        &self,
        room: &Value,
        member: &str,
    ) -> Done<bool> {
        let room = self.room(room).await?;
        let seats = room.value("members");
        let seats = members(&seats).map_or_default(Vec::as_slice);
        let mut seats = seats.iter().filter_map(Dictionary::of);
        let found = seats.find(|found| {
            let name = found.some("member_id").or_else(|| found.some("profile"));
            name.map(str_of).unwrap_or_default() == member
        });
        Ok(found.is_some_and(|found| found.part("target").value("kind") == "peer"))
    }

    async fn set_state(&self, seat: &Seat, state: &str) -> Done<()> {
        let change = async {
            let known: Value = self.0.call("_peer_route_status.get", [seat]).await?;
            if known == state {
                return Ok(false);
            }
            self.0.put("_peer_route_status", seat, state).await?;
            Ok(true)
        };
        if !self.locked(PLANS, self.locked(LISTS, change)).await? {
            return Ok(());
        }
        let mark = "gateway.hosted_room_links:mark_room_link_status";
        let (room, member) = &seat.items;
        let named = json!({"room_id": room, "member_id": member, "status": state});
        self.in_store::<()>(mark, Vec::new(), named).await
    }

    /// Keeps a new permit from the other gateway. It counts only while the way still has the permit that asked for it.
    async fn renew(
        &self,
        seat: &Seat,
        grant: &str,
        catalog: Option<Catalog>,
        before: Option<&str>,
    ) -> Done<()> {
        let renew = async {
            let room = Value::from(seat.items.0.as_str());
            tell(&self.0, "route_authority", [&room]).await?;
            self.renew_live(seat, grant, catalog, before).await
        };
        self.locked(ROUTES, renew).await
    }

    /// `tui_gateway.hosted_room_service:HostedRoomService._rotate_live_route_grant` of Hermes.
    async fn renew_live(
        &self,
        seat: &Seat,
        grant: &str,
        catalog: Option<Catalog>,
        before: Option<&str>,
    ) -> Done<()> {
        let route = self.route(seat).await?;
        let mut route = route.ok_or_else(|| runtime_error("peer room route is unavailable"))?;
        if before.is_some_and(|before| route.text("grant") != before) {
            return Ok(());
        }
        let load = "gateway.hosted_room_links:load_room_links";
        let links: Items<Record<Dictionary>> = self.in_store(load, Vec::new(), json!({})).await?;
        let (room, member) = &seat.items;
        let mut links = links.0.into_iter().map(|link| link.fields);
        let link =
            links.find(|link| link.value("room_id") == *room && link.value("member_id") == *member);
        let no_link = || runtime_error("peer room route cannot be renewed before persistence");
        let link = link.ok_or_else(no_link)?;
        let mut stored = link.value("catalog");
        if let Some(catalog) = catalog {
            let part = |name: &str| route.text(name);
            let (gateway, profile) = (part("target_install_id"), part("target_profile"));
            let policy = part("execution_policy_digest");
            if !catalog.knows(VERSION) || !catalog.is_still(&gateway, &profile, &policy) {
                self.set_state(seat, "needs_reauthorization").await?;
                let text = "peer room execution policy changed; reauthorization is required";
                return Err(runtime_error(text));
            }
            route = route
                .with("capability_digest", catalog.catalog_digest.clone())
                .with("execution_policy_digest", catalog.policy_digest());
            stored = json!(catalog.in_python());
        }
        let named = json!({
            "room_id": room, "member_id": member, "target_url": link.value("target_url"),
            "target_profile": link.value("target_profile"), "grant": grant, "catalog": stored,
            "cancellation_scope_id": link.value("cancellation_scope_id"),
            "trace_id": link.value("trace_id"),
        });
        self.0.make_named("_save_link", (), named).await?;
        self.publish_route(seat, &route.with("grant", grant), None)
            .await
    }

    /// The states of all ways, or of those of one room.
    /// `tui_gateway.hosted_room_service:HostedRoomService._route_statuses` of Hermes.
    pub(super) async fn states(&self, room: Option<&Value>) -> Done<Vec<Value>> {
        let states: Dictionary = self
            .locked(LISTS, self.0.call("_peer_route_status.copy", ()))
            .await?;
        let mut rows: Vec<(Seat, String)> = states
            .0
            .into_iter()
            .filter_map(|(seat, state)| {
                Some((serde_json::from_value(seat).ok()?, or_nothing(&state)))
            })
            .collect();
        rows.sort_by(|(one, _), (other, _)| one.items.cmp(&other.items));
        let rows = rows
            .into_iter()
            .filter(|(seat, _)| room.is_none_or(|room| *room == seat.items.0));
        let row = |(seat, state): (Seat, String)| json!({"room_id": seat.items.0, "member_id": seat.items.1, "status": state});
        Ok(rows.map(row).collect())
    }
}
