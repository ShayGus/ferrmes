//! The lease of a room: only its owner may start and end turns there. It ends after some seconds, so another program
//! can go on when this one is gone.

use serde_json::{Value, json};

use super::{KEPT, Rooms, STALE_LEASE, WRONG_STATE};
use crate::gateway::{
    access::ask::{Done, is_a},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Set, Tuple},
    },
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._ensure_lease",
        |call| async {
            let binding = Live::argument(call, "binding");
            Rooms::of(call).lease(&binding).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._renew_lease_if_needed",
        |call, force: bool| async {
            let lease = Live::argument(call, "lease");
            Rooms::of(call).renewed(lease, force).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._set_blocked",
        |call, room_id: Value, blocked: bool| async {
            Rooms::of(call).block(&room_id, blocked).await
        }
    ),
];

impl<'a> Rooms<'a> {
    /// The lease that this program has for a room, with enough time left.
    pub(super) async fn lease(&self, binding: &Live<'a>) -> Done<Live<'a>> {
        let room: Value = binding.field("room_id").await?;
        let known = self.locked(self.0.make("_leases.get", [&room])).await?;
        if let Some(known) = known {
            match self.renewed(known, false).await {
                Err(error) if is_a(&self.0, &error, &[STALE_LEASE]).await? => {
                    self.drop_lease(&room).await?;
                }
                lease => return lease,
            }
        }
        let named = json!({
            "room_id": room,
            "gateway_id": binding.field::<Value>("gateway_id").await?,
            "authority_epoch": binding.field::<Value>("authority_epoch").await?,
            "process_generation": self.0.field::<Value>("process_generation").await?,
            "ttl_seconds": self.0.field::<Value>("lease_ttl_seconds").await?,
            "clock": self.clock(),
        });
        let lease = self.step("acquire_lease", Vec::new(), named).await?;
        let lease = self.remember(lease).await?;
        // The turns of the old lease need a new look.
        let forget = async {
            let mut done: Set<Tuple<(Value, Value)>> = self.0.field("_recovered_leases").await?;
            done.items.retain(|lease| lease.items.0 != room);
            self.0.set("_recovered_leases", done).await
        };
        self.locked(forget).await?;
        Ok(lease)
    }

    /// Keeps a lease, or gives the one that is known and ends later. Two threads can renew a lease at the same time,
    /// and their ends can come in any order.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._cache_lease` of Hermes.
    async fn remember(&self, lease: Live<'a>) -> Done<Live<'a>> {
        let room: Value = lease.field("room_id").await?;
        let work = async {
            if let Some(known) = self.0.make("_leases.get", [&room]).await?
                && is_same_owner(&known, &lease).await?
                && ends_at(&known).await? >= ends_at(&lease).await?
            {
                return Ok(known);
            }
            self.0.put("_leases", &room, &lease).await?;
            Ok(lease)
        };
        self.locked(work).await
    }

    /// The lease, with a new end when less than half of its time is left.
    pub(super) async fn renewed(&self, lease: Live<'a>, must_renew: bool) -> Done<Live<'a>> {
        let room: Value = lease.field("room_id").await?;
        let known = self.locked(self.0.make("_leases.get", [room])).await?;
        let mut lease = lease;
        if let Some(known) = known
            && number_of(&known).await? == number_of(&lease).await?
            && ends_at(&known).await? > ends_at(&lease).await?
        {
            lease = known;
        }
        if !must_renew {
            let now = self.now().await?;
            let seconds = self.seconds("lease_ttl_seconds").await?;
            if now < ends_at(&lease).await? - seconds / 2.0 {
                return Ok(lease);
            }
        }
        let named = json!({
            "ttl_seconds": self.0.field::<Value>("lease_ttl_seconds").await?, "clock": self.clock(),
        });
        let lease = self.step("renew_lease", vec![json!(lease)], named).await?;
        self.remember(lease).await
    }

    /// Forgets a lease. `tui_gateway.hosted_room_driver:HostedRoomRuntime._drop_lease` of Hermes.
    pub(super) async fn drop_lease(&self, room: &Value) -> Done<()> {
        let args = (room, Value::Null);
        self.locked(self.0.make("_leases.pop", args))
            .await
            .map(drop)
    }

    /// Ends all leases, when the program stops.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._release_idle_leases` of Hermes.
    pub(super) async fn give_back_leases(&self) -> Done<()> {
        let leases = self.0.part_of("_leases.items", ()).await?;
        for row in leases.items().await? {
            let lease = row.part_of("__getitem__", [1]).await?;
            let named = json!({"clock": self.clock()});
            let end = self.quiet_step("release_lease", vec![json!(lease)], named);
            match end.await {
                Err(error) if is_a(&self.0, &error, &[WRONG_STATE]).await? => {}
                done => {
                    done?;
                    self.drop_lease(&row.value(0).await?).await?;
                }
            }
        }
        Ok(())
    }
}

/// The number of a lease. Each new lease of a room has a new one.
pub(super) async fn number_of(lease: &Live<'_>) -> Done<Value> {
    lease.field("lease_generation").await
}

pub(super) async fn ends_at(lease: &Live<'_>) -> Done<f64> {
    lease.field("expires_at").await
}

async fn is_same_owner(one: &Live<'_>, other: &Live<'_>) -> Done<bool> {
    let owner = async |lease: &Live<'_>| {
        let process: Value = lease.field("process_generation").await?;
        Done::Ok((process, number_of(lease).await?))
    };
    Ok(owner(one).await? == owner(other).await?)
}
