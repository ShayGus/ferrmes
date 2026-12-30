//! The calls of a parallel group (`_ConcurrentBatch` and `ConcurrentBatchLanding`).
//!
//! Each result is saved as soon as it is there, so a stop of the program loses none, also if an earlier call still
//! runs. The guardrails must read the results in the order of the calls, or their counts of equal calls would depend
//! on the speed of the tools. So a result that comes early is saved without their note and *held*. When all earlier
//! results are there, the guardrails read it, and a note of them changes the saved row at its place.

use std::{collections::HashMap, sync::Arc, time::Duration};

use ferrmes_types::Effect;
use tokio::{
    task::{Id, JoinError, JoinSet},
    time::{Instant, timeout},
};
use tracing::{info, warn};
use uuid::Uuid;

use super::{
    Batch, Call, Deadline, Ended, ExecutedToolResult, MAX_TOOL_WORKERS, STOP_GRACE, ToolExecutor,
    batch_deadline, finished_output, let_go, log_error, shown_text,
};
use crate::{
    approval::SerialApprovals,
    calls::IncomingToolCall,
    context::{Interrupt, ToolContext},
    traits::ToolOutput,
};

struct Slot {
    call: Call,
    state: SlotState,
}

enum SlotState {
    Queued,
    Running {
        started: Instant,
        interrupt: Interrupt,
    },
    Ended(Ended),
    Committed {
        result: Box<ExecutedToolResult>,
        /// The rules of folders at the end of the text for the model.
        rules: Option<String>,
        /// Saved before the guardrails read it.
        is_held: bool,
    },
}

/// Why the group stopped before all of its calls ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupStop {
    Deadline,
    Turn,
}

struct Group<'g, 'b> {
    batch: &'g mut Batch<'b>,
    slots: Vec<Slot>,
    /// Each slot before this one is committed and read by the guardrails.
    next: usize,
    /// While a call still waits for its check by the guardrails, they read no result: it could refuse the waiting
    /// call or not, depending on the speed of the tools.
    is_admitting: bool,
    deadline: Deadline,
}

impl Batch<'_> {
    pub(super) async fn run_together(&mut self, calls: &[IncomingToolCall]) {
        if self.ctx.is_cancelled() {
            self.skip(calls, "cancelled tool result", |name, why| {
                format!("[Tool execution cancelled — {name} was skipped. {why}]")
            })
            .await;
            return;
        }
        let slots: Vec<_> = calls.iter().map(Slot::new).collect();
        let registry = &self.executor.registry;
        let runnable = slots.iter().filter(|slot| slot.is_queued());
        let runnable: Vec<_> = runnable
            .map(|slot| (slot.call.name.as_str(), &slot.call.args))
            .collect();
        let limit = batch_deadline(registry, self.executor.config.concurrent_timeout, &runnable);
        let has_images = runnable.iter().any(|(name, _)| *name == "image_generate");
        let workers = self.executor.worker_count(has_images);

        let mut group = Group {
            deadline: Deadline::new(limit, self.ctx),
            batch: self,
            slots,
            next: 0,
            is_admitting: true,
        };
        let stop = group.run(workers).await;
        group.finish(stop).await;
        let slots = group.slots.into_iter();
        let results: Vec<_> = slots.filter_map(Slot::into_result).collect();
        let ids: Vec<_> = results
            .iter()
            .map(|result| result.tool_call_id.as_str())
            .collect();
        self.log.order_last_results(&ids);
        self.results.extend(results);
    }
}

impl ToolExecutor {
    fn worker_count(&self, has_images: bool) -> usize {
        let limit = |count: usize| count.clamp(1, MAX_TOOL_WORKERS);
        let workers = limit(self.config.max_workers);
        if has_images {
            workers.min(limit(self.config.image_gen_max_parallel))
        } else {
            workers
        }
    }
}

impl Slot {
    fn new(incoming: &IncomingToolCall) -> Self {
        let (call, error) = Call::parse(incoming);
        let state = error.map_or(SlotState::Queued, |error| {
            SlotState::Ended(Ended {
                output: ToolOutput::Text(error),
                duration: Duration::ZERO,
                is_error: true,
                blocked: true,
                effect: Some(Effect::Nothing),
            })
        });
        Self { call, state }
    }

    const fn is_queued(&self) -> bool {
        matches!(self.state, SlotState::Queued)
    }

    const fn is_committed(&self) -> bool {
        matches!(self.state, SlotState::Committed { .. })
    }

    fn into_result(self) -> Option<ExecutedToolResult> {
        match self.state {
            SlotState::Committed { result, .. } => Some(*result),
            _ => None,
        }
    }
}

impl Group<'_, '_> {
    /// Starts the calls in their order and commits each one when it ends. Gives the reason if some of them did not.
    async fn run(&mut self, worker_count: usize) -> Option<GroupStop> {
        let mut workers = JoinSet::new();
        let mut slot_of_worker = HashMap::new();
        let ctx = ToolContext {
            approval: Arc::new(SerialApprovals::new(Arc::clone(&self.batch.ctx.approval))),
            ..self.batch.ctx.clone()
        };
        let stop = loop {
            while let Some(ended) = workers.try_join_next_with_id() {
                self.record(ended, &slot_of_worker);
            }
            self.land().await;
            if self.batch.save_error.is_none()
                && workers.len() < worker_count
                && !self.deadline.is_over(self.batch.ctx)
                && !self.batch.ctx.is_cancelled()
                && let Some(index) = self.slots.iter().position(Slot::is_queued)
            {
                self.start(index, &ctx, &mut workers, &mut slot_of_worker)
                    .await;
                continue;
            }
            if workers.is_empty() && !self.may_still_start() {
                break None;
            }
            tokio::select! {
                biased;
                Some(ended) = workers.join_next_with_id() => self.record(ended, &slot_of_worker),
                () = self.deadline.over(self.batch.ctx) => break Some(GroupStop::Deadline),
                () = self.batch.ctx.interrupt.stopped() => break Some(GroupStop::Turn),
            }
        };
        match stop {
            None => return None,
            Some(GroupStop::Deadline) => self.abandon(),
            Some(GroupStop::Turn) => {
                let open = self.slots.iter();
                let open = open.filter(|slot| {
                    matches!(slot.state, SlotState::Queued | SlotState::Running { .. })
                });
                self.batch.ctx.events.print(format!(
                    "⚡ Interrupt: cancelling {} pending concurrent tool(s)",
                    open.count()
                ));
                let all_ended = async {
                    while let Some(ended) = workers.join_next_with_id().await {
                        self.record(ended, &slot_of_worker);
                    }
                };
                // Without an answer in time the slots stay as they are, and `finish` gives them a text.
                if timeout(STOP_GRACE, all_ended).await.is_ok() {
                    return stop;
                }
            }
        }
        let_go(workers);
        stop
    }

    /// True for a call that waits although nothing runs: the deadline or a stop of the turn came first.
    fn may_still_start(&self) -> bool {
        self.batch.save_error.is_none() && self.slots.iter().any(Slot::is_queued)
    }

    async fn start(
        &mut self,
        index: usize,
        ctx: &ToolContext,
        workers: &mut JoinSet<ToolOutput>,
        slot_of_worker: &mut HashMap<Id, usize>,
    ) {
        let started = Instant::now();
        let slot = &mut self.slots[index];
        let name = &slot.call.name;
        if let Some(refusal) = self.batch.refusal(&slot.call) {
            let ended = Ended::with_output(name, refusal, started.elapsed());
            log_ended(name, &ended);
            slot.state = SlotState::Ended(Ended {
                blocked: true,
                effect: Some(Effect::Nothing),
                ..ended
            });
            return;
        }
        self.batch.begin(&slot.call).await;
        let ctx = slot.call.context(ctx);
        slot.state = SlotState::Running {
            started,
            interrupt: ctx.interrupt.clone(),
        };
        let executor = self.batch.executor.clone();
        let worker = workers.spawn(executor.run_tool(name.clone(), slot.call.args.clone(), ctx));
        slot_of_worker.insert(worker.id(), index);
    }

    fn record(
        &mut self,
        ended: Result<(Id, ToolOutput), JoinError>,
        slot_of_worker: &HashMap<Id, usize>,
    ) {
        let (id, output) = match ended {
            Ok((id, output)) => (id, Ok(output)),
            Err(error) => (error.id(), Err(error)),
        };
        let Some(&index) = slot_of_worker.get(&id) else {
            return;
        };
        let Slot { call, state } = &mut self.slots[index];
        if let SlotState::Running { started, .. } = state {
            let output = finished_output(output, &call.name);
            let ended = Ended::with_output(&call.name, output, started.elapsed());
            log_ended(&call.name, &ended);
            *state = SlotState::Ended(ended);
        }
    }

    /// The deadline passed: tells the running tools to end.
    fn abandon(&self) {
        let limit = self.deadline.limit.unwrap_or_default().as_secs_f64();
        let open = self
            .slots
            .iter()
            .filter(|slot| matches!(slot.state, SlotState::Queued | SlotState::Running { .. }));
        let names: Vec<_> = open.map(|slot| slot.call.name.as_str()).collect();
        warn!(target: "agent.tool_executor",
            "concurrent tool batch timed out after {limit:.1}s; {} tool(s) still running: {}",
            names.len(),
            names[..names.len().min(5)].join(", ")
        );
        for slot in &self.slots {
            if let SlotState::Running { interrupt, .. } = &slot.state {
                interrupt.abandon_call();
            }
        }
    }

    /// Commits all calls that ended (`on_progress`).
    async fn land(&mut self) {
        if self.batch.save_error.is_some() {
            return;
        }
        if self.is_admitting && !self.slots.iter().any(Slot::is_queued) {
            self.end_admission().await;
        }
        for index in self.next..self.slots.len() {
            if matches!(self.slots[index].state, SlotState::Ended(_)) {
                self.commit(index, None).await;
                if self.batch.save_error.is_some() {
                    return;
                }
            }
        }
    }

    /// Commits the rest, and gives a text to each call without an answer.
    async fn finish(&mut self, stop: Option<GroupStop>) {
        if self.is_admitting && self.batch.save_error.is_none() {
            self.end_admission().await;
        }
        for index in self.next..self.slots.len() {
            if !self.slots[index].is_committed() {
                self.commit(index, stop).await;
            }
        }
    }

    async fn end_admission(&mut self) {
        self.is_admitting = false;
        self.read_held().await;
    }

    async fn commit(&mut self, index: usize, stop: Option<GroupStop>) {
        let Slot { call, state } = &mut self.slots[index];
        let call = call.clone();
        let (mut ended, has_answer) = match std::mem::replace(state, SlotState::Queued) {
            SlotState::Ended(ended) => (ended, true),
            open => {
                let has_started = matches!(open, SlotState::Running { .. });
                (self.without_answer(&call.name, has_started, stop), false)
            }
        };
        let can_save = self.batch.save_error.is_none();
        let is_held = !can_save || self.is_admitting || index != self.next;
        if has_answer && !is_held && !ended.blocked {
            ended.output = self.batch.observe(&call, ended.output, ended.is_error);
        }
        if has_answer && !ended.blocked {
            self.batch.note_edit(&call, &ended).await;
        }
        if has_answer && ended.is_error {
            let shown: String = ended.output.text_summary().chars().take(200).collect();
            log_error(&call.name, ended.duration.as_secs_f64(), &shown);
        }
        let place = if is_held { " (ahead)" } else { "" };
        let (result, rules) = self.batch.commit(call, ended, place).await;
        self.slots[index].state = SlotState::Committed {
            result: Box::new(result),
            rules,
            is_held: is_held && has_answer,
        };
        if !is_held && self.batch.save_error.is_none() {
            self.read_held().await;
        }
    }

    /// Lets the guardrails read the held results whose earlier calls are all there (`_drain`).
    async fn read_held(&mut self) {
        while let Some(slot) = self.slots.get_mut(self.next)
            && let SlotState::Committed {
                result,
                rules,
                is_held,
            } = &mut slot.state
        {
            if std::mem::take(is_held) && !result.blocked {
                let rules = rules.as_deref();
                self.batch.observe_saved(&slot.call, result, rules).await;
            }
            self.next += 1;
        }
    }

    /// The end of a call that no worker ended (`_unfinished_tool_result`).
    fn without_answer(&self, name: &str, has_started: bool, stop: Option<GroupStop>) -> Ended {
        let why = || self.batch.ctx.interrupt.skip_wording();
        let limit = self.deadline.limit.unwrap_or_default();
        let is_late = stop == Some(GroupStop::Deadline);
        let text = if is_late {
            let limit = limit.as_secs_f64();
            format!("Error executing tool '{name}': timed out after {limit:.1}s")
        } else if stop.is_some() && has_started {
            format!(
                "[Tool execution interrupted — {name} was already running, so its effects are unknown. Check what it \
                 changed before repeating it. {}]",
                why()
            )
        } else if stop.is_some() {
            format!("[Tool execution cancelled — {name} was skipped. {}]", why())
        } else {
            format!(
                "[Tool execution cancelled — {name} was skipped because a tool result could not be saved.]"
            )
        };
        Ended {
            output: ToolOutput::Text(text),
            duration: if is_late { limit } else { Duration::ZERO },
            is_error: true,
            blocked: false,
            effect: Some(if has_started {
                Effect::Unknown
            } else {
                Effect::Nothing
            }),
        }
    }
}

impl Batch<'_> {
    /// The guardrails read a saved result. A note of them goes into the saved row (`_join`).
    async fn observe_saved(
        &mut self,
        call: &Call,
        result: &mut ExecutedToolResult,
        rules: Option<&str>,
    ) {
        let before = &result.display_output;
        let observed = self.observe(call, before.clone(), result.is_error);
        if observed == *before {
            return;
        }
        // The saved row names the first archive. If the row cannot change, that file must still have its text.
        let id = format!("{}_observed_{}", call.id, Uuid::new_v4().simple());
        let (_, output) = self.archive(&call.name, &id, observed).await;
        let (output, _) = self.for_model(&call.name, output, rules);
        if output == result.output {
            return;
        }
        if self.log.change_results(&[(&call.id, &output)]).await {
            result.output = output;
        } else {
            // The next request must have the same text as the chat.
            warn!(target: "agent.tool_batch_publication",
                "Guardrail output for tool result {} not stored; its row stays as saved",
                call.id
            );
        }
    }
}

fn log_ended(name: &str, ended: &Ended) {
    let duration = ended.duration.as_secs_f64();
    if ended.is_error {
        let preview: String = shown_text(&ended.output).chars().take(200).collect();
        info!(target: "agent.tool_executor", "tool {name} failed ({duration:.2}s): {preview}");
    } else {
        let length = shown_text(&ended.output).chars().count();
        info!(target: "agent.tool_executor", "tool {name} completed ({duration:.2}s, {length} chars)");
    }
}
