//! Takes back the permits of rooms that are gone. Another gateway can be away at that time, so the storage keeps what
//! this gateway still owes, and the program that runs the turns pays one of them with each look at the rooms.

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    KEPT, LISTS, PEER_CLIENT, PLANS, ROUTES, Route, SERVICE, Seat, Service, is_dead_permit,
    is_refusal, text_of,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    automation::tools::with_all,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Record, Set},
    },
    turn::tools::{or_nothing, tell},
};

const REFUSED: &str = "tui_gateway.hosted_room_service:RoomDisbandRefusedError";
const CHANGED: &str = "persistence.gateway.hosted_rooms:RoomConflictError";
const NOT_FOUND: &str = "persistence.gateway.hosted_rooms:RoomNotFoundError";
/// The storage has no place for one more permit that this gateway owes.
const FULL: &str = "persistence.gateway.hosted_rooms:OwedRevokesFullError";
const LAST_DAY: &str = "gateway.hosted_room_peer:room_grant_hard_expiry";
/// How many permits one look at the rooms can take back.
const AT_ONCE: i64 = 1;
const FIRST_WAIT: f64 = 5.0;
const LONGEST_WAIT: f64 = 3600.0;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.revoke_room_routes",
        |call, room_id: Value| async { Service::of(call).revoke_all(&room_id).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.hold_grant_revoke",
        |call, room_id: Value, member_id: Value, target_url: Value, grant: String| async {
            let permit = Permit {
                room_id,
                member_id,
                target_url,
                grant,
            };
            let service = Service::of(call);
            if service
                .keep("hold_room_grant_revoke", &permit, None)
                .await?
            {
                return service.wake().await;
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.owe_grant_revoke",
        |call, room_id: Value, member_id: Value, target_url: Value, grant: String| async {
            let permit = Permit {
                room_id,
                member_id,
                target_url,
                grant,
            };
            let service = Service::of(call);
            let client = Live::optional(call, "client");
            if service
                .keep("owe_room_grant_revoke", &permit, client.as_ref())
                .await?
            {
                service.keep_client(&permit.grant, client).await?;
                return service.wake().await;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.ended_room",
        |call, room_id: Value| async {
            let service = Service::of(call);
            let named = json!({"room_id": room_id, "include_disbanded": true});
            let room = service.log::<Dictionary>("room_state", named).await;
            let room = match room {
                Err(error) if is_a(&service.0, &error, &[NOT_FOUND]).await? => return Ok(None),
                room => room?,
            };
            if room.value("disbanded_at").is_null() {
                return Ok(None);
            }
            let is_ours = str_of(&room.value("authority_gateway_id")) == service.own_id().await?;
            Ok(is_ours.then_some(room))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._maintain",
        |call| async {
            let service = Service::of(call);
            tell(&service.0, "retry_owed_revokes", ()).await?;
            service.0.field::<bool>("_may_owe_revokes").await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.retry_owed_revokes",
        |call| async { Service::of(call).pay().await }
    ),
];

/// A permit that this gateway got for a room.
struct Permit {
    room_id: Value,
    member_id: Value,
    target_url: Value,
    grant: String,
}

/// The name of a permit in the storage and in the log.
/// `persistence.gateway.hosted_rooms:grant_digest` of Hermes.
fn digest_of(grant: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(grant))
}

/// The routes of one room, in the order of the list.
fn of_room(routes: &Dictionary, room: &Value) -> Vec<(Seat, Route)> {
    let row = |(seat, route): &(Value, Value)| {
        let seat: Seat = serde_json::from_value(seat.clone()).ok()?;
        let route: Record<Dictionary> = serde_json::from_value(route.clone()).ok()?;
        (*room == seat.items.0).then_some((seat, Route(route.fields)))
    };
    routes.0.iter().filter_map(row).collect()
}

impl<'a> Service<'a> {
    async fn routes_of(&self, room: &Value) -> Done<Vec<(Seat, Route)>> {
        let routes: Dictionary = self.0.call("peer_routes.copy", ()).await?;
        Ok(of_room(&routes, room))
    }

    /// Takes back all permits of a room, and forgets the ways to its members. When another gateway does not answer, the
    /// room stays, because its permit still works.
    async fn revoke_all(&self, room: &Value) -> Done<usize> {
        let mut revoked = self.revoke_kept(room).await?;
        let routes = self.locked(PLANS, self.routes_of(room)).await?;
        for (seat, route) in &routes {
            let client = self.client(seat).await?;
            let Some(client) = self.hook(client.as_ref(), "revoke_grant").await? else {
                let reason = "peer_revoke_unsupported";
                let text =
                    "The member cannot revoke its group chat grant; retry after upgrading it.";
                return Err(HermesError::new(REFUSED, text).with("reason", reason));
            };
            self.revoke(&client, &route.text("grant")).await?;
        }
        let forget = async {
            if self.routes_of(room).await? != routes {
                let text = "Group chat peer routes changed during Disband; retry.";
                return Err(HermesError::new(CHANGED, text));
            }
            revoked.extend(
                routes
                    .iter()
                    .map(|(_, route)| digest_of(&route.text("grant"))),
            );
            revoked.sort_unstable();
            revoked.dedup();
            let digests = Set {
                items: revoked,
                is_frozen: false,
            };
            let named = json!({"room_id": room, "revoked_digests": digests});
            self.write("retire_room_link_records", named).await?;
            for (seat, _) in &routes {
                for list in ["peer_routes", "peer_clients"] {
                    tell(&self.0, &format!("{list}.pop"), (seat, Value::Null)).await?;
                }
                let forget = tell(&self.0, "_peer_route_status.pop", (seat, Value::Null));
                self.locked(LISTS, forget).await?;
            }
            Ok(())
        };
        self.locked(ROUTES, self.locked(PLANS, forget)).await?;
        self.wake().await?;
        Ok(routes.len())
    }

    /// Takes one permit back. An answer that the permit has no use any more is good too.
    async fn revoke(&self, client: &Live<'a>, grant: &str) -> Done<()> {
        let named = json!({"grant": grant});
        match client.make_named("revoke_grant", (), named).await {
            Err(error) if !(is_dead_permit(&error)) => Err(error),
            _ => Ok(()),
        }
    }

    /// Takes back the older permits of a room, one by one. The end of the newest one says nothing about them.
    /// `tui_gateway.hosted_room_service:HostedRoomService._revoke_retained_room_grants` of Hermes.
    async fn revoke_kept(&self, room: &Value) -> Done<Vec<String>> {
        let named = json!({"room_id": room, "now": self.now().await?});
        let held: Vec<Dictionary> = self.log("held_room_grant_revokes", named).await?;
        let mut revoked = Vec::new();
        for held in held {
            let named = json!({"base_url": held.value("target_url"), "api_key": ""});
            let client = self.new_client(named).await?;
            let grant = or_nothing(&held.value("grant"));
            self.revoke(&client, &grant).await?;
            revoked.push(digest_of(&grant));
        }
        Ok(revoked)
    }

    async fn new_client(&self, named: Value) -> Done<Live<'a>> {
        let class = format!("{SERVICE}:PeerRunsHTTPClient");
        self.0.other(&class).part_of_named("", (), named).await
    }

    /// A client that waits only a short time, because the turns of all rooms wait for it.
    async fn quick_client(&self, url: &Value) -> Done<Live<'a>> {
        let limit = Object::name(&format!("{SERVICE}:_OWED_REVOKE_TIMEOUT_SECONDS"));
        let named = json!({
            "base_url": str_of(url), "api_key": "", "timeout_seconds": limit, "total_deadline": true,
        });
        self.new_client(named).await
    }

    /// Writes into the storage that this gateway must take the permit back. When there is no place for it, the other
    /// gateway gets the request now, and nothing is left to do.
    async fn keep(&self, step: &str, permit: &Permit, client: Option<&Live<'a>>) -> Done<bool> {
        let end: Value = self.0.function(LAST_DAY, [&permit.grant]).await?;
        let named = json!({
            "room_id": permit.room_id, "member_id": permit.member_id, "target_url": permit.target_url,
            "grant": permit.grant, "expires_at": end,
        });
        match self.write(step, named).await {
            Err(error) if is_a(&self.0, &error, &[FULL]).await? => {
                self.revoke_now(permit, client).await?;
                return Ok(false);
            }
            kept => kept?,
        }
        self.locked(PLANS, self.0.set("_may_owe_revokes", true))
            .await?;
        Ok(true)
    }

    /// `tui_gateway.hosted_room_service:HostedRoomService._revoke_unowed` of Hermes.
    async fn revoke_now(&self, permit: &Permit, client: Option<&Live<'a>>) -> Done<()> {
        let client = match self.hook(client, "revoke_grant").await? {
            Some(client) => client,
            None => self.quick_client(&permit.target_url).await?,
        };
        let Err(error) = self.revoke(&client, &permit.grant).await else {
            return Ok(());
        };
        if !is_refusal(&error) {
            return Err(error);
        }
        let (member, room) = (str_of(&permit.member_id), str_of(&permit.room_id));
        let why = text_of(&self.0, &error).await?;
        let text = format!(
            "revoke for member {member} of room {room} could not be recorded (too many owed revokes) or sent: {why}"
        );
        self.note(&text).await?;
        Err(HermesError::new(FULL, text).because(&error))
    }

    /// `tui_gateway.hosted_room_service:HostedRoomService._keep_revoke_client` of Hermes.
    async fn keep_client(&self, grant: &str, client: Option<Live<'a>>) -> Done<()> {
        match client {
            Some(client) if !client.is_one_of(&[PEER_CLIENT]).await? => {
                self.0
                    .put("_revoke_clients", digest_of(grant), client)
                    .await
            }
            _ => Ok(()),
        }
    }

    /// Pays one permit that this gateway owes, if its time is there. Only the other gateway can say that it is paid.
    async fn pay(&self) -> Done<i64> {
        if !self.0.field::<bool>("_may_owe_revokes").await? {
            return Ok(0);
        }
        let named = json!({"limit": AT_ONCE, "now": self.now().await?});
        let owed: Vec<Dictionary> = self.log("due_room_grant_revokes", named).await?;
        let mut paid = 0;
        for owed in owed {
            let part = |name: &str| str_of(&owed.value(name));
            let digest = part("grant_digest");
            let key = json!({
                "room_id": part("room_id"), "member_id": part("member_id"), "grant_digest": digest,
            });
            let done = except(self.pay_one(&owed, &digest).await)?;
            if let Err(error) = done.or_else(|error| match is_dead_permit(&error) {
                true => Ok(()),
                false => Err(error),
            }) {
                let time = self.now().await? + wait_after(owed.value("attempts").as_i64());
                self.write(
                    "settle_room_grant_revoke",
                    with_all(key, json!({"retry_at": time})),
                )
                .await?;
                let (member, room) = (part("member_id"), part("room_id"));
                let why = text_of(&self.0, &error).await?;
                let text =
                    format!("revoke owed for member {member} of room {room} is pending: {why}");
                self.note(&text).await?;
                continue;
            }
            self.write("settle_room_grant_revoke", key).await?;
            tell(&self.0, "_revoke_clients.pop", (digest, Value::Null)).await?;
            paid += 1;
        }
        // Another thread sets it in the same lock, after it wrote what it owes.
        let look = async {
            let has_routes: usize = self.0.call("peer_routes.__len__", ()).await?;
            let is_open = has_routes > 0 || self.log("owes_room_grant_revokes", json!({})).await?;
            self.0.set("_may_owe_revokes", is_open).await
        };
        self.locked(PLANS, look).await?;
        Ok(paid)
    }

    async fn pay_one(&self, owed: &Dictionary, digest: &str) -> Done<()> {
        let client = match self.0.make("_revoke_clients.get", [digest]).await? {
            Some(client) => client,
            None => self.quick_client(&owed.value("target_url")).await?,
        };
        let named = json!({"grant": str_of(&owed.value("grant"))});
        client.make_named("revoke_grant", (), named).await.map(drop)
    }
}

/// The time to the next try. It gets longer each time, and never longer than one hour.
fn wait_after(tries: Option<i64>) -> f64 {
    let tries = tries.unwrap_or_default().clamp(0, 20);
    let tries = i32::try_from(tries).unwrap_or(20);
    (FIRST_WAIT * f64::powi(2.0, tries)).min(LONGEST_WAIT)
}

#[cfg(test)]
mod tests {
    use super::{super::seat, *};

    #[test]
    fn the_wait_gets_longer_to_one_hour() {
        let waits = [0, 1, 3, 9, 10, 500].map(|tries| wait_after(Some(tries)));
        assert_eq!(waits, [5.0, 10.0, 40.0, 2560.0, 3600.0, 3600.0]);
    }

    #[test]
    fn only_the_ways_of_the_room_count() {
        let route = json!({"$": super::super::ROUTE, "f": {"grant": "g"}});
        let routes = json!({"$map": [[seat("a", "x"), route], [seat("b", "x"), route]]});
        let routes = of_room(&Dictionary::of(&routes).unwrap(), &"b".into());
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].0, seat("b", "x"));
    }
}
