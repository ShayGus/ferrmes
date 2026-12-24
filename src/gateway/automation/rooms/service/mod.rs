//! The service of the rooms of one gateway. It keeps the ways to the members, plans the next turn of each room, and
//! does what the people in the rooms want: write, stop, try again, allow, and change the members.
//!
//! The state is in the object of Python, because the gateway makes its own kind of this service there.

pub(in crate::gateway::automation) mod activity;
pub(in crate::gateway::automation) mod facts;
pub(in crate::gateway::automation) mod peers;
pub(in crate::gateway::automation) mod prepare;
pub(in crate::gateway::automation) mod revokes;
pub(in crate::gateway::automation) mod router;
pub(in crate::gateway::automation) mod routes;
pub(in crate::gateway::automation) mod stall;
pub(in crate::gateway::automation) mod start;
pub(in crate::gateway::automation) mod stops;
pub(in crate::gateway::automation) mod talk;
pub(in crate::gateway::automation) mod tracked;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::driver::can;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::with_all,
    python::str_of,
    rules::{
        Call, HermesError,
        live::Live,
        values::{Items, Record, Tuple},
    },
    turn::tools::{inside, or_nothing, tell},
};

const SERVICE: &str = "tui_gateway.hosted_room_service";
const ROUTE: &str = "tui_gateway.hosted_room_peer_transport:PeerMemberRoute";
const PEER_CLIENT: &str = "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient";
const LOG_MOVED: &str = "persistence.gateway.hosted_rooms:EventCursorConflictError";
const NOT_OURS: &str = "persistence.gateway.hosted_rooms:AuthorityConflictError";
pub(in crate::gateway::automation::rooms) const WRONG_STEP: &str =
    "persistence.gateway.hosted_rooms:InvalidTaskTransitionError";
const RUNTIME_ERROR: &str = "builtins:RuntimeError";
/// Nobody may take this lock and then wait for the network.
pub(in crate::gateway::automation::rooms) const PLANS: &str = "_policy_lock";
/// The lock of the two lists that a look at the rooms reads. Nothing slow happens while it is taken.
const LISTS: &str = "_state_lock";
/// The lock for a change of the ways to the members. It comes before [`PLANS`].
const ROUTES: &str = "peer_route_lock";

/// The version of a turn between two gateways.
const VERSION: i64 = 2;

/// These arguments stay in Python.
const KEPT: &[&str] = &["binding", "client", "server", "service"];

/// The states of a turn that runs now, or that waits for its start.
const LIVE: [&str; 3] = ["queued", "running", "stopping"];
/// The states in which a person can try a turn again.
const CAN_RETRY: [&str; 2] = ["indeterminate", "deferred"];

/// `tui_gateway.hosted_room_service:HostedRoomService` of Hermes.
#[derive(Clone)]
pub(in crate::gateway::automation::rooms) struct Service<'a>(
    pub(in crate::gateway::automation::rooms) Live<'a>,
);

/// The key of a member in the lists of Python: the room and the member.
type Seat = Tuple<(String, String)>;

fn seat(room: impl Into<String>, member: impl Into<String>) -> Seat {
    Tuple {
        items: (room.into(), member.into()),
    }
}

/// The way to a member on another gateway, with its permit.
#[derive(Clone, PartialEq)]
struct Route(Dictionary);

impl Route {
    fn text(&self, name: &str) -> String {
        or_nothing(&self.0.value(name))
    }

    fn with(&self, name: &str, value: impl Into<Value>) -> Self {
        let mut route = self.clone();
        route.0.put(name, value);
        route
    }

    fn in_python(&self) -> Record<Dictionary> {
        Record {
            class: ROUTE.to_owned(),
            fields: self.0.clone(),
        }
    }
}

impl<'a> Service<'a> {
    pub(in crate::gateway::automation::rooms) fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    /// Calls a function of the log of the rooms. All of them take the storage first, and the part of the database.
    async fn log<T: DeserializeOwned>(&self, name: &str, named: Value) -> Done<T> {
        self.in_store(&format!("gateway.hosted_rooms:{name}"), Vec::new(), named)
            .await
    }

    /// The same for a function of another module.
    pub(in crate::gateway::automation::rooms) async fn in_store<T: DeserializeOwned>(
        &self,
        name: &str,
        args: Vec<Value>,
        named: Value,
    ) -> Done<T> {
        let args: Vec<_> = [inside(&self.0, "store")].into_iter().chain(args).collect();
        let named = with_all(json!({"placement": inside(&self.0, "placement")}), named);
        self.0.other(name).call_named("", args, named).await
    }

    /// The same for a function whose result nobody needs.
    async fn write(&self, name: &str, named: Value) -> Done<()> {
        let args = [inside(&self.0, "store")];
        let named = with_all(json!({"placement": inside(&self.0, "placement")}), named);
        let write = self.0.other(&format!("gateway.hosted_rooms:{name}"));
        write.make_named("", args, named).await.map(drop)
    }

    /// Does the work while no other thread has this lock.
    pub(in crate::gateway::automation::rooms) async fn locked<T>(
        &self,
        lock: &str,
        work: impl Future<Output = Done<T>>,
    ) -> Done<T> {
        self.0.hold(lock, work).await
    }

    pub(in crate::gateway::automation::rooms) async fn wake(&self) -> Done<()> {
        tell(&self.0, "runtime.wakeup", ()).await
    }

    /// Keeps the text of a problem for the look at the rooms.
    async fn note(&self, text: &str) -> Done<()> {
        tell(&self.0, "runtime._record_error", [text]).await
    }

    async fn now(&self) -> Done<f64> {
        self.0.call("runtime.clock", ()).await
    }

    pub(in crate::gateway::automation::rooms) async fn room(&self, id: &Value) -> Done<Dictionary> {
        self.0.call("_room", [id]).await
    }

    /// The name of this gateway in the rooms.
    async fn own_id(&self) -> Done<String> {
        let own = "gateway.hosted_rooms:local_authority_gateway_id";
        self.0.function(own, ()).await
    }

    /// The gateway and the number of its time as the owner, for a room of this gateway.
    pub(in crate::gateway::automation::rooms) async fn owned(
        &self,
        id: &Value,
    ) -> Done<(String, i64)> {
        let own: Tuple<(String, i64)> = self.0.call("_owned_authority", [id]).await?;
        Ok(own.items)
    }

    /// The room for the program that runs the turns, if this gateway serves it.
    async fn binding(&self, room: &Value) -> Done<Option<Live<'a>>> {
        let bindings = self.0.part_of("bindings", ()).await?;
        for binding in bindings.items().await? {
            if binding.field::<Value>("room_id").await? == *room {
                return Ok(Some(binding));
            }
        }
        Ok(None)
    }

    async fn route(&self, seat: &Seat) -> Done<Option<Route>> {
        let route: Value = self.0.call("peer_routes.get", [seat]).await?;
        if route.is_null() {
            return Ok(None);
        }
        let fields = match Record::deserialize(&route) {
            Ok(Record { fields, .. }) => fields,
            // It is an object of another class with the same fields.
            Err(_) => self.0.function("builtins:vars", [route]).await?,
        };
        Ok(Some(Route(fields)))
    }

    async fn client(&self, seat: &Seat) -> Done<Option<Live<'a>>> {
        self.0.make("peer_clients.get", [seat]).await
    }

    /// The turns of a room in these states, in the order of the states.
    async fn tasks(&self, room: &Value, statuses: &[&str]) -> Done<Vec<Dictionary>> {
        let mut tasks = Vec::new();
        for status in statuses {
            let named = json!({"room_id": room, "status": status});
            let list = "gateway.hosted_room_driver:list_tasks";
            let more: Items<Dictionary> = self.in_store(list, Vec::new(), named).await?;
            tasks.extend(more.0);
        }
        Ok(tasks)
    }

    /// All turns of a room.
    pub(in crate::gateway::automation::rooms) async fn all_tasks(
        &self,
        room: &Value,
    ) -> Done<Vec<Dictionary>> {
        let list = "gateway.hosted_room_driver:list_tasks";
        let named = json!({"room_id": room});
        let tasks: Items<Dictionary> = self.in_store(list, Vec::new(), named).await?;
        Ok(tasks.0)
    }

    /// The part of an object that only some kinds of it have. `tui_gateway.hosted_room_service:_hook` of Hermes.
    async fn hook(&self, client: Option<&Live<'a>>, name: &str) -> Done<Option<Live<'a>>> {
        let Some(client) = client else {
            return Ok(None);
        };
        Ok(can(client, name).await?.then(|| client.clone()))
    }
}

/// The error text as Python writes it.
async fn text_of(near: &Live<'_>, error: impl Serialize) -> Done<String> {
    near.function("builtins:str", [error]).await
}

/// The member that a turn belongs to. `tui_gateway.hosted_room_service:task_member_id` and
/// `tui_gateway.hosted_room_service:_member_of` of Hermes.
pub(in crate::gateway::automation::rooms) fn member_of(task: &Dictionary) -> String {
    let payload = task.part("payload");
    let member = payload.some("target_member_id");
    member
        .or_else(|| payload.some("target_profile"))
        .map(str_of)
        .unwrap_or_default()
}

/// A part of the identity of a turn.
pub(in crate::gateway::automation::rooms) fn name_of(task: &Dictionary, key: &str) -> Value {
    task.value("identity")["f"][key].clone()
}

pub(in crate::gateway::automation::rooms) fn status_of(task: &Dictionary) -> &str {
    let status = task.named("status").and_then(Value::as_str);
    status.unwrap_or_default()
}

/// The number of the attempt of a turn.
pub(in crate::gateway::automation::rooms) fn attempt_of(task: &Dictionary) -> i64 {
    let attempt = task.value("execution_generation").as_i64();
    attempt.unwrap_or_default()
}

fn runtime_error(text: impl Into<String>) -> HermesError {
    HermesError::new(RUNTIME_ERROR, text.into())
}

/// Whether the other gateway says that the permit has no use any more.
/// `tui_gateway.hosted_room_service:_grant_revoke_is_terminal` of Hermes.
fn is_dead_permit(error: &HermesError) -> bool {
    let code = error.field("error_code").as_str();
    is_refusal(error)
        && matches!(error.field("status_code").as_u64(), Some(401 | 403))
        && matches!(
            code,
            Some("invalid_room_grant" | "room_reauthorization_required")
        )
}

/// Whether another gateway refused the request, or did not answer it.
fn is_refusal(error: &HermesError) -> bool {
    error.is(super::remote::http::ERROR)
}
