//! Makes the service: the limits from the settings, the ways to other gateways that the storage has, and the start and
//! the stop of the program that runs the turns.

use serde_json::{Value, json};

use super::{Route, SERVICE, Service, VERSION, seat};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, is_a, variable},
        dictionary::Dictionary,
    },
    automation::rooms::links::catalog::Catalog,
    python::{number, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Items, Record, Tuple},
    },
    turn::tools::{inside, tell},
};

const LIMITS: &str = "gateway.hosted_room_discussion:DiscussionLimits";
const WRONG_LIMITS: &str = "gateway.hosted_room_discussion:DiscussionValidationError";
/// The time of an agent for one turn, in seconds.
const TURN: f64 = 1800.0;
/// The end of a turn has this much time more.
const GRACE: f64 = 30.0;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:_discussion_limits",
        |call, root: HermesPath| async { limits(&Live::name(call, LIMITS), &root).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:_hosted_room_turn_timeout_seconds",
        |call| async {
            let near = Live::name(call, "builtins:object");
            let seconds = variable(&near, "HERMES_AGENT_TIMEOUT").await?;
            let seconds = seconds.map_or(Some(TURN), |seconds| number(&seconds.into()));
            let seconds = seconds.filter(|seconds| *seconds > 0.0);
            Done::Ok(seconds.unwrap_or(TURN) + GRACE)
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._make_rpc",
        |call| async {
            let own = Live::argument(call, "self");
            let named = json!({
                "db_path": inside(&own, "db_path"), "root": inside(&own, "_root"),
                "placement": inside(&own, "placement"), "progress_owner": inside(&own, "progress_owner"),
            });
            let rpc = own.other(&format!("{SERVICE}:HostedRoomServerRPC"));
            rpc.make_named("", [Live::argument(call, "server")], named).await
        }
    )
    .keeps(super::KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._load_stored_links",
        |call| async { Service::of(call).load().await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.start",
        |call| async { tell(&Live::argument(call, "self"), "runtime.start", ()).await }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.stop",
        |call, timeout: Value| async {
            let own = Live::argument(call, "self");
            own.call_named::<bool>("runtime.stop", (), json!({"timeout": timeout})).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.wakeup",
        |call| async { Service::of(call).wake().await }
    ),
];

/// The most rounds and messages of a talk, from the settings of the owner of the rooms. Wrong settings count as none,
/// so that they do not stop all rooms.
async fn limits<'a>(near: &Live<'a>, root: &HermesPath) -> Done<Option<Live<'a>>> {
    let set = "hermes_constants:set_hermes_home_override";
    let token = near.made_by(set, [root.path.to_string_lossy()]).await?;
    let path = HermesPath {
        path: root.path.join("config.yaml"),
    };
    let load = "hermes_cli.config_effective:load_user_config_effective";
    let config = near.made_by(load, [&path]).await;
    tell(
        &near.other("hermes_constants:reset_hermes_home_override"),
        "",
        [token],
    )
    .await?;
    let config = config?.ok_or_else(|| super::runtime_error("the settings are not there"))?;
    let made = async {
        let part = |given: &Value, text: &str| {
            Dictionary::of(given).ok_or_else(|| HermesError::new(WRONG_LIMITS, text))
        };
        let rooms: Value = config.call("get", ("hosted_rooms", json!({}))).await?;
        let rooms = part(&rooms, "hosted_rooms must be a mapping")?;
        let talk = rooms
            .named("discussion")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let talk = part(&talk, "hosted_rooms.discussion must be a mapping")?;
        let mut named = Dictionary::default();
        for name in ["max_rounds", "max_messages"] {
            if let Some(value) = talk.named(name) {
                named.put(name, value.clone());
            }
        }
        near.make_named("", (), named.into()).await
    };
    match made.await {
        Err(error) if is_a(near, &error, &[WRONG_LIMITS]).await? => {
            let (root, why) = (root.path.display(), error.text());
            tracing::warn!("ignoring hosted_rooms.discussion in {root}/config.yaml: {why}");
            near.make("", ()).await
        }
        limits => limits,
    }
}

impl Service<'_> {
    /// Takes the ways to other gateways from the storage. A bad one does not stop the others.
    async fn load(&self) -> Done<()> {
        let load = "gateway.hosted_room_links:load_room_links_tolerant";
        let loaded: Tuple<(Items<Record<Dictionary>>, Items<String>)> =
            self.in_store(load, Vec::new(), json!({})).await?;
        let (links, mut errors) = loaded.items;
        let own = self.own_id().await?;
        for Record { fields: link, .. } in links.0 {
            let part = |name: &str| str_of(&link.value(name));
            let (room, member) = (part("room_id"), part("member_id"));
            let catalog: Option<Record<Catalog>> =
                serde_json::from_value(link.value("catalog")).ok();
            let catalog = catalog.filter(|catalog| catalog.fields.knows(VERSION));
            let Some(Record {
                fields: catalog, ..
            }) = catalog
            else {
                errors
                    .0
                    .push(format!("{room}:{member}:protocol-upgrade-required"));
                continue;
            };
            let route = json!({
                "home_install_id": own, "member_id": member,
                "target_install_id": catalog.installation_id,
                "target_profile": link.value("target_profile"),
                "capability_digest": catalog.catalog_digest,
                "execution_policy_digest": catalog.policy_digest(),
                "cancellation_scope_id": link.value("cancellation_scope_id"),
                "trace_id": link.value("trace_id"), "grant": link.value("grant"),
            });
            let route = Route(Dictionary::or_empty(Some(&route)));
            let client = json!({
                (NEW.as_str()): format!("{SERVICE}:PeerRunsHTTPClient"), "args": [],
                "named": {
                    "base_url": link.value("target_url"), "api_key": "",
                    "receipt_store": inside(&self.0, "store"),
                    "receipt_placement": inside(&self.0, "placement"),
                },
            });
            let seat = seat(room, member);
            self.0.put("peer_routes", &seat, route.in_python()).await?;
            self.0.put("peer_clients", &seat, client).await?;
            self.0
                .put("_peer_route_status", &seat, link.value("status"))
                .await?;
        }
        if !errors.0.is_empty() {
            self.0.set("_link_load_error", errors.0.join(",")).await?;
        }
        Ok(())
    }
}
