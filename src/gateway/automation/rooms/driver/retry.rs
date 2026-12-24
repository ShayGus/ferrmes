//! A person starts a turn again whose end nobody knows. When its member has an answer, that one counts.

use serde_json::{Value, json};

use super::{KEPT, NO_ANSWER, Rooms, STALE_TASK, Task, receipt::Receipt, wrong_step};
use crate::gateway::{
    access::ask::{Done, is_a},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

/// The step that ends a turn whose member cancelled it.
const CANCELLED: &str = "resolve_indeterminate_cancellation";
pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime.retry_indeterminate",
        |call, execution_generation: Option<i64>| async {
            let rooms = Rooms::of(call);
            let identity = Live::argument(call, "identity");
            rooms.retry(&identity, execution_generation).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_driver:HostedRoomRuntime._resolve_indeterminate",
        |call, terminal: Receipt, publish: bool| async {
            let binding = Live::argument(call, "binding");
            let binding = publish.then_some(&binding);
            let (task, lease) = (Task::of(call).await?, Live::argument(call, "lease"));
            let rooms = Rooms::of(call);
            let done = rooms.resolve(binding, &task, &lease, &terminal).await?;
            Ok(done.object)
        }
    )
    .keeps(KEPT),
];

/// The arguments for the step that ends a cancelled turn.
fn cancelled(task: &Task<'_>) -> Done<Value> {
    let generation = task.generation()?;
    Ok(json!({"cancel_id": format!("remote-cancel:{generation}")}))
}

impl<'a> Rooms<'a> {
    async fn retry(&self, identity: &Live<'a>, wanted: Option<i64>) -> Done<Live<'a>> {
        let task = self.task(identity).await?;
        let generation = task.generation()?;
        // The step below also checks the number of the attempt. The person saw this one, not a newer one.
        if wanted.is_some_and(|wanted| wanted != generation) {
            return Err(HermesError::new(
                STALE_TASK,
                "task attempt changed before retry",
            ));
        }
        if !task.is(&["indeterminate", "deferred"]) {
            let text = format!("cannot retry task in state '{}'", task.status());
            return Err(wrong_step(text));
        }
        let room = task.room();
        let binding = self.need_binding(&room).await?;
        let lease = self.lease(&binding).await?;
        if task.is(&["deferred"]) {
            let done = self.retry_deferred(&binding, &task).await?;
            return Ok(done.object);
        }
        // The person asks for it, so a chat of this program can open again too.
        let found = self.look(&binding, &task).await?;
        if let Some(receipt) = found.terminal {
            let done = self.resolve(Some(&binding), &task, &lease, &receipt);
            return Ok(done.await?.object);
        }
        if found.status.as_deref() == Some("cancelled") {
            let done = self.fenced(CANCELLED, Some(&binding), &task, &lease, cancelled(&task)?);
            return Ok(done.await?.object);
        }
        if found.active {
            self.block(&room, true).await?;
            return Err(wrong_step(
                "cannot retry while the original task attempt is still active",
            ));
        }
        if let Some(error) = found.history_error {
            // The messages can hold an answer, and a second run would answer twice.
            return Err(error);
        }
        let step = "requeue_indeterminate_task";
        Ok(self.requeue(step, &task, &lease).await?.object)
    }

    /// Starts a turn again that waited for the person. A member on another gateway can have run this attempt already,
    /// so the attempt keeps its number there.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._retry_deferred` of Hermes.
    pub(super) async fn retry_deferred(
        &self,
        binding: &Live<'a>,
        task: &Task<'a>,
    ) -> Done<Task<'a>> {
        if !self.is_remote(task).await? {
            if let Some(ended) = self.answer_of_lost(binding, task).await? {
                return Ok(ended);
            }
            let lease = self.lease(binding).await?;
            return self.requeue("requeue_deferred_task", task, &lease).await;
        }
        // This sends the attempt to the other gateway again, with the same number, or fails when nobody is there. After
        // it the attempt belongs to that gateway, so the turn opens before anything else can fail.
        self.transport(binding, task).await?;
        // The call can last longer than the lease.
        let lease = self.lease(binding).await?;
        let step = "reopen_deferred_task";
        let open = self.fenced(step, None, task, &lease, json!({})).await?;
        let found = match self.look(binding, &open).await {
            Err(error) if is_a(&self.0, &error, &NO_ANSWER).await? => {
                let about = format!("task {} retry is being watched", open.id());
                self.note_error(&about, &error).await?;
                self.wake().await?;
                return Ok(open);
            }
            found => found?,
        };
        if let Some(receipt) = found.terminal {
            return self.resolve(Some(binding), &open, &lease, &receipt).await;
        }
        if found.status.as_deref() == Some("cancelled") {
            let more = cancelled(&open)?;
            return self
                .fenced(CANCELLED, Some(binding), &open, &lease, more)
                .await;
        }
        self.wake().await?;
        Ok(open)
    }

    /// Puts a turn back into the queue, with a new number for its next attempt.
    /// `tui_gateway.hosted_room_driver:HostedRoomRuntime._requeue` of Hermes.
    pub(super) async fn requeue(
        &self,
        step: &str,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<Task<'a>> {
        let queued = self.fenced(step, None, task, lease, json!({})).await?;
        // Only now the old attempt is over. Before that its progress still counts.
        if self.0.child("retire_task_progress").await?.is_some() {
            let args = (task.room(), task.id(), task.generation()?);
            self.0.make("retire_task_progress", args).await?;
        }
        self.block(&task.room(), false).await?;
        self.wake().await?;
        Ok(queued)
    }

    /// Ends a turn of unknown state with the receipt that was found.
    pub(super) async fn resolve(
        &self,
        binding: Option<&Live<'a>>,
        task: &Task<'a>,
        lease: &Live<'a>,
        receipt: &Receipt,
    ) -> Done<Task<'a>> {
        let step = "resolve_indeterminate_task";
        let more = receipt.fields.named();
        self.fenced(step, binding, task, lease, more).await
    }

    /// The same for the service of a profile, which has another id for the cancel.
    pub(in crate::gateway::automation::rooms) async fn cancel_lost(
        runtime: Live<'a>,
        binding: &Live<'a>,
        task: &Live<'a>,
        lease: &Live<'a>,
        cancel: &str,
    ) -> Done<Live<'a>> {
        let task = Task::read(task.clone()).await?;
        let more = json!({"cancel_id": cancel});
        let rooms = Rooms(runtime);
        let done = rooms.fenced(CANCELLED, Some(binding), &task, lease, more);
        Ok(done.await?.object)
    }

    /// Ends a turn of unknown state that its member cancelled.
    pub(super) async fn resolve_cancelled(
        &self,
        task: &Task<'a>,
        lease: &Live<'a>,
    ) -> Done<Task<'a>> {
        self.fenced(CANCELLED, None, task, lease, cancelled(task)?)
            .await
    }
}
