//! The members on other gateways: how a turn gets there, what this gateway knows about it after a restart, and the end
//! of a turn that nobody answers for.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    KEPT, Route, Seat, Service, attempt_of, is_refusal, member_of, name_of, runtime_error, seat,
    text_of,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::rooms::remote::{
        poll::HAS_ENDED,
        transport::{OWNER, Turn},
    },
    busy::made,
    python::str_of,
    rules::{Rule, live::Live, macros::flow, values::Object},
    turn::tools::{attributes, inside, or_nothing},
};

const NO_ROUTE: &str = "peer room route is unavailable";
const NO_IDENTITY: &str = "peer room admission identity is unavailable for recovery";
const TRACKED: &str = "tui_gateway.hosted_room_service:_RouteStatusPeerClient";
const TRANSPORT: &str = "tui_gateway.hosted_room_service:PeerHostedRoomTransport";
const BINDING: &str = "tui_gateway.hosted_room_driver:HostedRoomBinding";
const IDENTITY: &str = "persistence.gateway.hosted_rooms:HostedTaskIdentity";
/// The states of a turn that can run on the other gateway while this one does not know it.
const UNSURE: [&str; 3] = ["indeterminate", "stopping", "deferred"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._resolve_member_transport",
        |call, task: Dictionary| async {
            Service::of(call)
                .way(&Live::argument(call, "binding"), &task)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.close_peer_admission",
        |call, task: Dictionary| async {
            Service::of(call)
                .close(&Live::argument(call, "binding"), &task)
                .await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.peer_admission_receipt",
        |call, room_id: String, task: Dictionary| async {
            Service::of(call).receipt(&room_id, &task).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService._stop_deferred_peer",
        |call, room_id: String, task: Dictionary| async {
            Service::of(call).stop_away(&room_id, &task).await
        }
    ),
];

/// A turn as the other gateway gets it.
struct Sent<'a> {
    binding: &'a Live<'a>,
    route: &'a Route,
    task: &'a Dictionary,
    event: i64,
    prompt: &'a str,
}

impl Sent<'_> {
    async fn named(&self) -> Done<Value> {
        let turn = Turn {
            room: name_of(self.task, "room_id"),
            task: name_of(self.task, "task_id"),
            profile: self.route.0.value("target_profile"),
            generation: attempt_of(self.task).into(),
            event: self.event.into(),
            prompt: self.prompt.to_owned(),
            trace: self.route.0.value("trace_id"),
        };
        let owner = attributes(self.binding, OWNER).await?;
        let sent = turn.sent(owner, |name| self.route.0.value(name))?;
        Ok(json!({"dispatch": sent, "grant": self.route.0.value("grant")}))
    }
}

impl<'a> Service<'a> {
    /// The way to the member of a turn.
    pub(in crate::gateway::automation::rooms) async fn way(
        &self,
        binding: &Live<'a>,
        task: &Dictionary,
    ) -> Done<Option<Live<'a>>> {
        let room: String = binding.field("room_id").await?;
        let seat = seat(room, member_of(task));
        let Some(route) = self.route(&seat).await? else {
            if self.0.call("_member_is_peer", &seat.items).await? {
                return Err(runtime_error(NO_ROUTE));
            }
            return self.0.child("rpc").await;
        };
        let client = self.client(&seat).await?;
        let client = client.ok_or_else(|| runtime_error("peer room client is unavailable"))?;
        let attempt = attempt_of(task);
        let id = Some(name_of(task, "task_id")).filter(|_| is_identity(task));
        if attempt > 0
            && let Some(id) = &id
            && self
                .hook(Some(&client), "bind_observation")
                .await?
                .is_some()
        {
            let named = json!({"task_id": id, "execution_generation": attempt});
            client.make_named("bind_observation", (), named).await?;
        }
        let client = self.tracked(&seat, &client).await?;
        self.recover(binding, task, &route, &client).await?;
        let event = task.part("payload").value("source_event_seq").as_i64();
        let named = json!({
            "binding": binding, "route": route.in_python(), "client": client,
            "source_event_seq": event.unwrap_or_default(),
            "task_id": id, "execution_generation": attempt,
        });
        self.0.other(TRANSPORT).make_named("", (), named).await
    }

    /// The client, with a look at each answer.
    async fn tracked(&self, seat: &Seat, client: &Live<'a>) -> Done<Live<'a>> {
        let (room, member) = &seat.items;
        let state = |state: &str| {
            let change = inside(&self.0, "_set_route_status");
            made("functools:partial", &(change, room, member, state))
        };
        let renew = inside(&self.0, "_rotate_route_grant");
        let is_live = (
            Object::name("operator:contains"),
            inside(&self.0, "peer_routes"),
            seat,
        );
        let named = json!({
            "live": made("functools:partial", &is_live),
            "on_ready": state("ready"),
            "on_reauthorization": state("needs_reauthorization"),
            "on_unavailable": state("unavailable"),
            "on_refreshed": made("functools:partial", &(renew, room, member)),
        });
        self.0
            .other(TRACKED)
            .part_of_named("", [client], named)
            .await
    }

    /// Finds a turn that the other gateway perhaps has already. It never gets a new number.
    /// `tui_gateway.hosted_room_service:HostedRoomService._recover_peer_admission` of Hermes.
    async fn recover(
        &self,
        binding: &Live<'a>,
        task: &Dictionary,
        route: &Route,
        client: &Live<'a>,
    ) -> Done<()> {
        let status = super::status_of(task);
        if !UNSURE.contains(&status)
            || attempt_of(task) < 1
            || !is_identity(task)
            || Dictionary::of(&task.value("payload")).is_none()
            || self.hook(Some(client), "recover_dispatch").await?.is_none()
        {
            return Ok(());
        }
        let payload = task.part("payload");
        let event = payload
            .value("source_event_seq")
            .as_i64()
            .unwrap_or_default();
        let prompt = payload.value("prompt");
        let prompt = prompt
            .as_str()
            .filter(|_| event > 0 && !route.text("trace_id").is_empty());
        let prompt = prompt.ok_or_else(|| runtime_error(NO_IDENTITY))?;
        let sent = Sent {
            binding,
            route,
            task,
            event,
            prompt,
        };
        let sent = sent.named().await?;
        if status == "deferred" && self.hook(Some(client), "refresh_receipt").await?.is_some() {
            client
                .make_named("refresh_receipt", (), sent.clone())
                .await?;
        }
        client
            .make_named("recover_dispatch", (), sent)
            .await
            .map(drop)
    }

    /// Asks the other gateway to close the key of a turn, so that the turn can never start there. `false` means that
    /// it has the turn already.
    async fn close(&self, binding: &Live<'a>, task: &Dictionary) -> Done<bool> {
        let room: String = binding.field("room_id").await?;
        let place = seat(room, member_of(task));
        let (route, client) = (self.route(&place).await?, self.client(&place).await?);
        let client = self.hook(client.as_ref(), "close_admission").await?;
        let (Some(route), Some(client)) = (route, client) else {
            return Err(runtime_error(NO_ROUTE));
        };
        if route.text("trace_id").is_empty() {
            return Err(runtime_error(NO_IDENTITY));
        }
        let payload = task.part("payload");
        let event = payload.value("source_event_seq").as_i64();
        let sent = Sent {
            binding,
            route: &route,
            task,
            event: event.unwrap_or_default(),
            prompt: &str_of(&payload.value("prompt")),
        };
        let answer: Value = client
            .call_named("close_admission", (), sent.named().await?)
            .await?;
        let answer = Dictionary::of(&answer);
        Ok(answer.is_some_and(|answer| answer.value("closed") == true))
    }

    /// The names of the room and of the member for the other gateway.
    async fn scope(&self, room: &str, route: &Route) -> Done<Dictionary> {
        let known = self.room(&room.into()).await?;
        let mut scope = Dictionary::default();
        scope.put("room_id", room);
        scope.put("home_install_id", route.0.value("home_install_id"));
        scope.put(
            "authority_gateway_id",
            str_of(&known.value("authority_gateway_id")),
        );
        scope.put("authority_epoch", known.value("authority_epoch"));
        for name in ["member_id", "target_install_id", "target_profile"] {
            scope.put(name, route.0.value(name));
        }
        Ok(scope)
    }

    /// The receipt that this gateway has for a turn. `None` means that nobody knows if the other gateway has it.
    async fn receipt(&self, room: &str, task: &Dictionary) -> Done<Option<Dictionary>> {
        let Some(route) = self.route(&seat(room, member_of(task))).await? else {
            return Ok(None);
        };
        let mut record = self.scope(room, &route).await?;
        record.put("task_id", name_of(task, "task_id"));
        record.put("execution_generation", attempt_of(task));
        self.log("remote_run_receipt", json!({"record": record}))
            .await
    }

    /// Whether this gateway can end a turn that waits for another one. Only the other gateway can say that its turn is
    /// over, and without a receipt it gets no request, because the request could start the turn.
    pub(in crate::gateway::automation::rooms) async fn stop_away(
        &self,
        room: &str,
        task: &Dictionary,
    ) -> Done<bool> {
        let member = member_of(task);
        if !self
            .0
            .call::<bool>("_member_is_peer", (room, &member))
            .await?
        {
            return self
                .0
                .call("runtime.deferred_stop_confirmed", (room, task))
                .await;
        }
        let seat = seat(room, member);
        let (route, client) = (self.route(&seat).await?, self.client(&seat).await?);
        let client = self.hook(client.as_ref(), "stop_receipt").await?;
        let (Some(route), Some(client)) = (route, client) else {
            return Ok(false);
        };
        let stop = async {
            if self.hook(Some(&client), "bind_room_scope").await?.is_some() {
                let scope = self.scope(room, &route).await?;
                client
                    .make_named("bind_room_scope", (), scope.into())
                    .await?;
            }
            let named = json!({
                "task_id": name_of(task, "task_id"), "execution_generation": attempt_of(task),
                "grant": route.0.value("grant"),
            });
            client
                .call_named::<Option<Dictionary>>("stop_receipt", (), named)
                .await
        };
        let error = match stop.await {
            Ok(answer) => {
                let status = answer.map(|answer| or_nothing(&answer.value("status")));
                return Ok(status.is_some_and(|status| HAS_ENDED.contains(&status.as_str())));
            }
            Err(error) if is_refusal(&error) => error,
            Err(error) => return Err(error),
        };
        if error.field("error_code") == "run_not_found"
            && self.close_missing(room, task, &client).await?
        {
            return Ok(true);
        }
        self.unsure("stop", task, &error).await
    }

    async fn unsure(&self, step: &str, task: &Dictionary, error: impl Serialize) -> Done<bool> {
        let id = str_of(&name_of(task, "task_id"));
        let why = text_of(&self.0, error).await?;
        self.note(&format!(
            "{step} of deferred task {id} is unconfirmed: {why}"
        ))
        .await?;
        Ok(false)
    }

    /// The other gateway does not have the turn of the receipt. The receipt goes, and the key of the turn is closed.
    /// `tui_gateway.hosted_room_service:HostedRoomService._close_missing_peer_run` of Hermes.
    async fn close_missing(&self, room: &str, task: &Dictionary, client: &Live<'a>) -> Done<bool> {
        let receipt: Option<Dictionary> =
            self.0.call("peer_admission_receipt", (room, task)).await?;
        let Some(receipt) = receipt else {
            return Ok(false);
        };
        if self.hook(Some(client), "forget_receipt").await?.is_none() {
            return Ok(false);
        }
        let named = json!({
            "task_id": name_of(task, "task_id"), "execution_generation": attempt_of(task),
            "run_id": str_of(&receipt.value("run_id")),
        });
        client.make_named("forget_receipt", (), named).await?;
        let close = async {
            let (gateway, epoch) = self.owned(&room.into()).await?;
            let binding = made(BINDING, &(room, gateway, epoch));
            self.0.call("close_peer_admission", (binding, task)).await
        };
        match close.await {
            Err(error)
                if is_refusal(&error) || is_a(&self.0, &error, &[super::RUNTIME_ERROR]).await? =>
            {
                self.unsure("close", task, &error).await
            }
            closed => closed,
        }
    }
}

/// Whether the turn has its four names.
fn is_identity(task: &Dictionary) -> bool {
    task.value("identity")["$"] == IDENTITY
}
