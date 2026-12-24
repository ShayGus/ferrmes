//! The worker of the rooms. One thread looks which rooms have work, and each room with work gets a thread of its own for
//! a while. So a room that waits for a person does not hold the others.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use super::{KEPT, NO_ROOM, Rooms, STALE_LEASE, keeper::LETTERS, leases::number_of};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    busy::made,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Tuple, is_true},
    },
    turn::tools::{inside, tell},
};

/// One pass of the worker. It is a call of its own, so Python can forget its objects at the end of the pass.
const PASS: &str = "tui_gateway.hosted_room_driver:HostedRoomRuntime._worker_loop.<locals>.a_pass";
const NAME: &str = "hosted-room-driver-supervisor";
const HELD: &str = "persistence.gateway.hosted_rooms:LeaseHeldError";
const THREADS: &str = "_room_threads";
/// The leases that this program looked through after a restart.
const SEEN: &str = "_recovered_leases";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.start",
        |call| async {
            let rooms = Rooms::of(call);
            rooms.locked(rooms.start()).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.stop",
        |call, timeout: f64| async { Rooms::of(call).stop(timeout).await }
    ),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.wakeup",
        |call| async {
            let rooms = Rooms::of(call).0;
            // A room whose thread ends now gets one more look, because its last one can be too early.
            let threads = inside(&rooms, THREADS);
            let again = tell(&rooms, "_rooms_needing_reschedule.update", [threads]);
            rooms.hold("_status_lock", again).await?;
            tell(&rooms, "_wake.set", ()).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.status",
        |call| async {
            let rooms = Rooms::of(call);
            rooms.locked(rooms.status()).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._worker_loop",
        |call| async {
            let rooms = Rooms::of(call);
            let done = rooms.work().await;
            rooms.wait_for_threads().await?;
            rooms.give_back_leases().await?;
            done
        }
    ),
    inner!(PASS, |call, delay: f64| async {
        Rooms::of(call).pass(delay).await
    }),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._run_cycle",
        |call| async { Rooms::of(call).cycle().await }
    ),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._run_room_once",
        |call| async {
            let binding = Live::argument(call, "binding");
            Rooms::of(call).run_room(&binding).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._process_room",
        |call| async {
            let binding = Live::argument(call, "binding");
            Rooms::of(call).room(&binding).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._record_error",
        |call, message: String| async { Rooms::of(call).note(&message).await }
    ),
];

async fn is_alive(thread: &Live<'_>) -> Done<bool> {
    thread.call("is_alive", ()).await
}

fn is_float(value: &Value) -> bool {
    value.as_f64().is_some()
}

impl<'a> Rooms<'a> {
    async fn start(&self) -> Done<()> {
        if let Some(thread) = self.0.child("_thread").await?
            && is_alive(&thread).await?
        {
            return Ok(());
        }
        tell(&self.0, "_stop.clear", ()).await?;
        tell(&self.0, "_wake.set", ()).await?;
        let named = json!({
            "target": inside(&self.0, "_worker_loop"), "name": NAME, "daemon": true,
        });
        let thread = self
            .0
            .other("tui_gateway.hosted_room_driver:threading.Thread");
        let thread = thread.part_of_named("", (), named).await?;
        self.0.set("_thread", &thread).await?;
        tell(&thread, "start", ()).await
    }

    /// Asks the worker to end, and waits some seconds for it. Turns that run go on. Whether all threads ended.
    async fn stop(&self, seconds: f64) -> Done<bool> {
        tell(&self.0, "_stop.set", ()).await?;
        tell(&self.0, "_wake.set", ()).await?;
        let Some(thread) = self.locked(self.0.child("_thread")).await? else {
            return Ok(true);
        };
        let start = Instant::now();
        let most = Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX);
        let join = async |thread: &Live<'a>| {
            let rest = most.saturating_sub(start.elapsed()).as_secs_f64();
            tell(thread, "join", [rest]).await
        };
        join(&thread).await?;
        let mut threads = self.locked(self.threads()).await?;
        for thread in &threads {
            join(thread).await?;
        }
        threads.push(thread);
        for thread in &threads {
            if is_alive(thread).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The threads that work on a room.
    async fn threads(&self) -> Done<Vec<Live<'a>>> {
        let threads = self.0.part_of("_room_threads.values", ()).await?;
        threads.items().await
    }

    async fn status(&self) -> Done<Value> {
        let is_running = match self.0.child("_thread").await? {
            Some(thread) => is_alive(&thread).await?,
            None => false,
        };
        let is_stopping = self.is_stopping().await?;
        let of = async |name: &str| self.0.field::<Value>(name).await;
        let names = async |name: &str| {
            let names = made("builtins:list", &[inside(&self.0, name)]);
            let mut names: Vec<String> = self.0.function("builtins:list", [names]).await?;
            names.sort_unstable();
            Done::Ok(Tuple { items: names })
        };
        let tasks: Dictionary = self.0.field("_current_tasks").await?;
        let tasks: Vec<_> = tasks.0.into_iter().map(|(_, task)| task).collect();
        Ok(json!({
            "running": is_running, "stopping": is_stopping,
            "process_generation": of("process_generation").await?,
            "current_task": tasks.first(), "current_tasks": Tuple { items: &tasks },
            "leased_rooms": names("_leases").await?,
            "blocked_rooms": names("_blocked_rooms").await?,
            "last_error": of("_last_error").await?, "cycles": of("_cycles").await?,
        }))
    }

    async fn work(&self) -> Done<()> {
        let pass = self
            .0
            .callback(PASS, json!({"self": self.0}), &["delay"])
            .await?;
        let pass = must(pass)?;
        let mut delay = self.seconds("poll_interval_seconds").await?;
        while !self.is_stopping().await? {
            delay = pass.call("", [delay]).await?;
        }
        Ok(())
    }

    /// Looks at all rooms one time and waits. Gives the seconds for the wait of the next pass.
    async fn pass(&self, mut delay: f64) -> Done<f64> {
        // Before the work: something new that comes during the work gives one more pass.
        tell(&self.0, "_wake.clear", ()).await?;
        // A stop that came just before is not lost with it, else the worker sleeps until the next pass.
        if self.is_stopping().await? {
            return Ok(delay);
        }
        self.0.set("_idle_tick", false).await?;
        let cycle = self.0.call::<()>("_run_cycle", ()).await;
        self.or_note("worker cycle failed", cycle).await?;
        if self.0.child("maintain").await?.is_some() {
            let maintain = async {
                let owes = self.0.make("maintain", ()).await?;
                match owes {
                    Some(owes) => owes.is_true().await,
                    None => Ok(false),
                }
            };
            let owes = maintain.await;
            // More work waits, so the next pass comes after the normal time.
            if self.or_note("worker maintenance failed", owes).await? == Some(true) {
                self.0.set("_idle_tick", false).await?;
            }
        }
        let count = async {
            let cycles: i64 = self.0.field("_cycles").await?;
            self.0.set("_cycles", cycles + 1).await
        };
        self.locked(count).await?;
        // Without any room, each pass waits longer than the one before. A new room always wakes the worker.
        let is_idle: bool = self.0.field("_idle_tick").await?;
        let normal = self.seconds("poll_interval_seconds").await?;
        if !is_idle {
            delay = normal;
        }
        let is_awake = self.0.call::<Value>("_wake.wait", [delay]).await?;
        if !is_idle || is_true(&is_awake) {
            return Ok(normal);
        }
        let most = self.seconds("idle_poll_backoff_max_seconds").await?;
        Ok((delay * 2.0).min(most))
    }

    async fn wait_for_threads(&self) -> Done<()> {
        let seconds: Value = self.0.field("active_poll_interval_seconds").await?;
        loop {
            let mut is_free = true;
            for thread in self.locked(self.threads()).await? {
                if is_alive(&thread).await? {
                    is_free = false;
                    tell(&thread, "join", [&seconds]).await?;
                }
            }
            if is_free {
                return Ok(());
            }
        }
    }

    /// Gives a thread to each room, as many as may work at the same time.
    async fn cycle(&self) -> Done<()> {
        let worker = self.locked(self.0.child("_thread")).await?;
        let this = self.0.other("threading:current_thread");
        let this = this.part_of("", ()).await?;
        let is_worker = match worker {
            Some(worker) => worker.same(&this).await?,
            None => false,
        };
        if !is_worker {
            for binding in self.all().await? {
                if self.is_stopping().await? {
                    return Ok(());
                }
                self.0.make("_run_room_once", [&binding]).await?;
            }
            return Ok(());
        }
        let mut busy = self.locked(self.busy_rooms()).await?;
        let most: usize = self.0.field("max_concurrent_rooms").await?;
        let mut free = most.saturating_sub(busy.len());
        if free == 0 {
            return Ok(());
        }
        let all = self.all().await?;
        if all.is_empty() {
            return self.0.set("_idle_tick", true).await;
        }
        // Each pass starts with another room, so each of them gets its time.
        let cursor: usize = self.0.field("_room_schedule_cursor").await?;
        let start = cursor % all.len();
        let next = (start + 1) % all.len();
        self.0.set("_room_schedule_cursor", next).await?;
        for binding in all[start..].iter().chain(&all[..start]) {
            if free == 0 || self.is_stopping().await? {
                return Ok(());
            }
            let room: Value = binding.field("room_id").await?;
            if busy.contains(&room) {
                continue;
            }
            let letters: String = str_of(&room).chars().take(LETTERS).collect();
            let named = json!({
                "target": inside(&self.0, "_run_room_once"), "daemon": true,
                "args": Tuple { items: [binding] }, "name": format!("hosted-room-{letters}"),
            });
            let thread = self
                .0
                .other("tui_gateway.hosted_room_driver:threading.Thread");
            let thread = thread.part_of_named("", (), named).await?;
            self.locked(self.0.put(THREADS, &room, &thread)).await?;
            busy.push(room);
            free -= 1;
            tell(&thread, "start", ()).await?;
        }
        Ok(())
    }

    /// The rooms that this gateway owns.
    async fn all(&self) -> Done<Vec<Live<'a>>> {
        let all = self.0.part_of("_rooms_provider", ()).await?;
        // They can come one by one.
        let all = self.0.other("builtins:tuple").part_of("", [all]).await?;
        all.items().await
    }

    /// The rooms that have a thread. Those of threads that ended go out of the list.
    async fn busy_rooms(&self) -> Done<Vec<Value>> {
        let threads = self.0.part_of("_room_threads.items", ()).await?;
        let threads = self
            .0
            .other("builtins:tuple")
            .part_of("", [threads])
            .await?;
        let mut busy = Vec::new();
        for row in threads.items().await? {
            let room: Value = row.value(0).await?;
            if is_alive(&row.part_of("__getitem__", [1]).await?).await? {
                busy.push(room);
            } else {
                tell(&self.0, "_room_threads.pop", (room, Value::Null)).await?;
            }
        }
        Ok(busy)
    }

    async fn run_room(&self, binding: &Live<'a>) -> Done<()> {
        let room: Value = binding.field("room_id").await?;
        let done = self.0.call::<()>("_process_room", [binding]).await;
        let done = match except(done)? {
            Err(error) => self.after_room(&room, &error).await,
            done => done,
        };
        let end = async {
            let this = self.0.other("threading:current_thread");
            let this = this.part_of("", ()).await?;
            let own = self.0.make("_room_threads.get", [&room]).await?;
            if let Some(own) = own
                && own.same(&this).await?
            {
                tell(&self.0, "_room_threads.pop", (&room, Value::Null)).await?;
            }
            let again = "_rooms_needing_reschedule";
            let is_again: bool = self
                .0
                .call(&format!("{again}.__contains__"), [&room])
                .await?;
            tell(&self.0, &format!("{again}.discard"), [&room]).await?;
            Ok(is_again)
        };
        if self.locked(end).await? {
            self.wake().await?;
        }
        done
    }

    async fn after_room(&self, room: &Value, error: &HermesError) -> Done<()> {
        if is_a(&self.0, error, &[HELD]).await? {
            return Ok(());
        }
        if is_a(&self.0, error, &[NO_ROOM, STALE_LEASE]).await? {
            self.drop_lease(room).await?;
            self.block(room, false).await?;
        }
        self.note_error(&format!("room {}", str_of(room)), error)
            .await
    }

    /// The work of one room: its stops, the turns of a program that ended, and then its queue.
    async fn room(&self, binding: &Live<'a>) -> Done<()> {
        let room: Value = binding.field("room_id").await?;
        // A stop of a person comes before all other work.
        if !self.tasks(&room, Some("stopping")).await?.is_empty() {
            let lease = self.lease(binding).await?;
            let must_wait = self.retry_stops(binding, lease).await?;
            self.block(&room, must_wait).await?;
            if must_wait {
                return Ok(());
            }
        }
        if self.0.child("prepare_room").await?.is_some() {
            self.0.make("prepare_room", [binding]).await?;
        }
        self.look_at_old(binding).await?;
        let until: Value = self.0.call("_ambiguous_rooms.get", [&room]).await?;
        if is_float(&until) {
            let is_early = !self.tasks(&room, Some("running")).await?.is_empty()
                && self.now().await? < until.as_f64().unwrap_or_default();
            if is_early {
                return Ok(());
            }
            tell(&self.0, "_ambiguous_rooms.pop", (&room, Value::Null)).await?;
        }
        let lease = self.lease(binding).await?;
        let key = Tuple {
            items: (&room, number_of(&lease).await?),
        };
        if !self
            .0
            .call::<bool>(&format!("{SEEN}.__contains__"), [&key])
            .await?
        {
            let named = json!({"clock": self.clock()});
            self.quiet_step("recover_room", vec![json!(lease)], named)
                .await?;
            tell(&self.0, &format!("{SEEN}.add"), [&key]).await?;
        }
        if self.retry_stops(binding, lease.clone()).await? {
            return self.block(&room, true).await;
        }
        let args = (binding, &lease);
        if self.0.call("_reconcile_indeterminate", args).await? {
            return Ok(());
        }
        self.queue(binding, &room, lease).await
    }

    /// Runs the turns that wait, one after the other.
    async fn queue(&self, binding: &Live<'a>, room: &Value, mut lease: Live<'a>) -> Done<()> {
        for task in self.tasks(room, Some("queued")).await? {
            let pause: Option<Dictionary> = self
                .0
                .call("_unavailable_route_retries.get", [task.route()])
                .await?;
            if self.is_stopping().await? {
                return Ok(());
            }
            let until = pause.and_then(|pause| pause.value("next_attempt_at").as_f64());
            if let Some(until) = until
                && self.now().await? < until
            {
                return Ok(());
            }
            lease = self.renewed(lease, false).await?;
            let named = json!({
                "expected_cancel_generation": task.value("cancel_generation"),
                "clock": self.clock(),
            });
            let args = vec![task.lazy("identity"), json!(lease)];
            let attempt = self.step("start_task", args, named).await?;
            self.run(binding, &task, &attempt).await?;
            if !self.task(task.lazy("identity")).await?.has_ended() {
                return Ok(());
            }
        }
        Ok(())
    }
}
