//! Runs the tool calls of one answer: one after the other, or together where they do not touch the same things.
//!
//! Each result goes to `state.db` before a surface learns about it, and the guardrails read the results in the order
//! of the calls. [`run_tool_round`](ToolExecutor::run_tool_round) is the complete round of the chat loop.
//!
//! Ported from Hermes Agent v1.0.8 `agent/tool_executor.py`, `agent/inline_tool_executors.py`,
//! `agent/tool_batch_publication.py`, `agent/tool_executor_deadline.py` and `agent/turn_tool_round.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

mod concurrent;
mod round;

use std::{
    collections::HashMap,
    panic::resume_unwind,
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

use ferrmes_storage::StoreError;
use ferrmes_types::{Effect, Json, JsonObject, NewMessage};
use serde_json::{Map, Value, json};
use tokio::{
    task::{JoinError, JoinSet, spawn_blocking},
    time::{Instant, sleep, timeout},
};
use tracing::{error, info, warn};

pub(crate) use round::is_bare_marker;
pub use round::{ToolRound, ToolRoundEnd, ToolRoundVerdict};

use crate::{
    approval::HumanWaitClock,
    arg_coercion::coerce_tool_args_with_registry,
    arg_validation::{check_tool_args, flag_unknown_args},
    batch::{
        BatchPlanPolicy, BatchSegment, BatchSegmentKind, NEVER_PARALLEL_TOOLS,
        plan_tool_batch_segments, pruned_arguments_block, tool_output_risk,
        wrap_tool_result_output,
    },
    calls::{
        DEFAULT_MAX_CONCURRENT_CHILDREN, IncomingToolCall, canonical_tool_name,
        handle_function_call, read_tool_arguments,
    },
    context::{ActiveModel, PictureSupport, ToolContext},
    events::{OutputRisk, RiskLevel, ToolLifecycleEvent},
    guardrails::{ToolCallGuardrailController, append_text, toolguard_synthetic_result},
    json_fmt::{json_to_python_value, python_json, python_str},
    persistence::{ChatLog, tool_result_row},
    registry::{ToolRegistry, answer_of_handler},
    results::{
        BudgetConfig, FILE_MUTATING_TOOL_NAMES, TurnToolResult, detect_tool_failure,
        enforce_turn_budget, extract_persisted_path, hide_known_secrets,
        redact_tool_args_for_display, spill_tool_output,
    },
    traits::{ToolHandler, ToolOutput},
};

/// The most calls that run at the same time (`_MAX_TOOL_WORKERS`).
pub const MAX_TOOL_WORKERS: usize = 8;
/// The default of `image_gen.max_parallel_requests` (`_DEFAULT_IMAGE_PARALLEL_REQUESTS`).
pub const DEFAULT_IMAGE_PARALLEL_REQUESTS: usize = 4;
/// The default of `timeouts.tools.concurrent_batch`, in seconds (`_DEFAULT_CONCURRENT_TOOL_TIMEOUT_S`).
pub const DEFAULT_TOOL_TIMEOUT_SECS: f64 = 420.0;
/// How much longer the executor waits than a tool says it needs, so that the limit of the tool ends it first
/// (`_DECLARED_DEADLINE_GRACE_S`).
pub const DECLARED_DEADLINE_GRACE_SECS: f64 = 5.0;
/// Tools that watch their own work and have no deadline here (`_SEQUENTIAL_DEADLINE_EXEMPT_TOOLS`).
pub const SEQUENTIAL_DEADLINE_EXEMPT_TOOLS: [&str; 2] = ["delegate_task", "manage_connections"];

/// How long a running tool has to end by itself after a stop.
const STOP_GRACE: Duration = Duration::from_secs(3);
/// The time that a person needs for an answer moves the deadline while the executor waits for it. A shorter sleep than
/// this would only spin.
const MIN_DEADLINE_SLEEP: Duration = Duration::from_millis(10);

/// The settings of a [`ToolExecutor`].
#[derive(Clone, Debug)]
pub struct ToolExecutorConfig {
    /// `timeouts.tools.sequential_call`. `None` is no limit.
    pub sequential_timeout: Option<Duration>,
    /// `timeouts.tools.concurrent_batch`, for all calls of a parallel group together. `None` is no limit.
    pub concurrent_timeout: Option<Duration>,
    /// Hermes always takes [`MAX_TOOL_WORKERS`]. A larger value counts as that, and zero as one.
    pub max_workers: usize,
    /// `image_gen.max_parallel_requests`: the limit for a group with an `image_generate` call.
    pub image_gen_max_parallel: usize,
    /// How many `delegate_task` calls of one answer run.
    pub max_concurrent_children: usize,
    pub budget: BudgetConfig,
    /// `tool_loop_guardrails.stall_guards`: notes and references for repeated calls.
    pub stall_guards_enabled: bool,
}

impl Default for ToolExecutorConfig {
    fn default() -> Self {
        let default_timeout = Duration::from_secs_f64(DEFAULT_TOOL_TIMEOUT_SECS);
        Self {
            sequential_timeout: Some(default_timeout),
            concurrent_timeout: Some(default_timeout),
            max_workers: MAX_TOOL_WORKERS,
            image_gen_max_parallel: DEFAULT_IMAGE_PARALLEL_REQUESTS,
            max_concurrent_children: DEFAULT_MAX_CONCURRENT_CHILDREN,
            budget: BudgetConfig::default(),
            stall_guards_enabled: true,
        }
    }
}

/// The time that a tool says it needs for this call, and 5 seconds (`declared_deadline_floor`).
#[must_use]
pub fn declared_deadline_floor(
    registry: &ToolRegistry,
    name: &str,
    args: &Value,
) -> Option<Duration> {
    let floor = registry.get_deadline_floor(name, args)?;
    Some(seconds(floor + DECLARED_DEADLINE_GRACE_SECS))
}

/// Raises a limit to `floor`. No limit stays no limit (`deadline_with_floor`).
#[must_use]
pub fn deadline_with_floor(generic: Option<Duration>, floor: Option<Duration>) -> Option<Duration> {
    generic.map(|generic| generic.max(floor.unwrap_or_default()))
}

/// Raises a limit to the `execution_timeout` of the tool (`_extend_tool_timeout`).
#[must_use]
pub fn extend_tool_timeout(
    registry: &ToolRegistry,
    tool_name: &str,
    default: Option<Duration>,
) -> Option<Duration> {
    let own = registry
        .get_entry(tool_name)
        .and_then(|entry| entry.execution_timeout)
        .filter(|own| own.is_finite() && *own > 0.0);
    deadline_with_floor(default, own.map(seconds))
}

/// One limit for a parallel group. It is long enough for each of the calls (`batch_deadline`).
#[must_use]
pub fn batch_deadline(
    registry: &ToolRegistry,
    generic: Option<Duration>,
    calls: &[(&str, &Value)],
) -> Option<Duration> {
    calls.iter().fold(generic, |limit, (name, args)| {
        deadline_with_floor(limit, declared_deadline_floor(registry, name, args))
    })
}

/// A number of seconds above zero. One that is too large for a [`Duration`] is the longest one.
fn seconds(value: f64) -> Duration {
    Duration::try_from_secs_f64(value).unwrap_or(Duration::MAX)
}

/// Registry for agent-level ("inline") tool handlers that run before the main [`ToolRegistry`]
/// (matching `agent/inline_tool_executors.py::INLINE_TOOL_EXECUTORS`).
#[derive(Clone, Default)]
pub struct InlineToolRegistry {
    handlers: Arc<RwLock<HashMap<String, Arc<dyn ToolHandler>>>>,
}

impl std::fmt::Debug for InlineToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self
            .handlers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        f.debug_struct("InlineToolRegistry")
            .field("count", &count)
            .finish()
    }
}

impl InlineToolRegistry {
    /// Creates an empty inline tool registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an inline handler for `name`.
    pub fn register(&self, name: impl Into<String>, handler: Arc<dyn ToolHandler>) {
        self.handlers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name.into(), handler);
    }

    /// Returns the inline handler for `name`, if registered.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<dyn ToolHandler>> {
        self.handlers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .cloned()
    }

    /// True if `name` has an inline handler registered.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.handlers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(name)
    }
}

/// What one tool call gave.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecutedToolResult {
    pub tool_call_id: String,
    pub tool_name: String,
    /// `{}` if the arguments of the call are no JSON object.
    pub args: Value,
    /// What the model reads and the chat keeps.
    pub output: ToolOutput,
    /// The same without the limits and marks for the model. A surface shows it.
    pub display_output: ToolOutput,
    pub duration: Duration,
    pub is_error: bool,
    /// The call never ran: its arguments are bad, or a guardrail refused it.
    pub blocked: bool,
    /// Set if the tool did not end by itself, or did not start.
    pub effect: Option<Effect>,
    /// False if `state.db` does not have the row, after a [`save_error`](BatchOutcome::save_error).
    pub saved: bool,
}

impl ExecutedToolResult {
    /// The row for the chat. The turn saves it again at its end if [`saved`](Self::saved) is false.
    #[must_use]
    pub fn to_row(&self) -> NewMessage {
        tool_result_row(
            &self.tool_call_id,
            &self.tool_name,
            &self.output,
            self.effect.clone(),
        )
    }
}

/// What the calls of one answer gave.
#[derive(Debug)]
pub struct BatchOutcome {
    /// In the order of the calls. After a [`save_error`](Self::save_error) the later calls have no result, because
    /// nothing more started.
    pub results: Vec<ExecutedToolResult>,
    /// A result could not be saved. The turn must end: a later program would not know what the tools did.
    pub save_error: Option<StoreError>,
}

struct RegistryBatchPolicy {
    registry: Arc<ToolRegistry>,
    default_timeout: Option<Duration>,
}

impl BatchPlanPolicy for RegistryBatchPolicy {
    fn requires_extended_deadline(&self, tool_name: &str) -> bool {
        extend_tool_timeout(&self.registry, tool_name, self.default_timeout) != self.default_timeout
    }
}

/// Runs tool calls. A clone shares the tools and the settings.
#[derive(Clone, Debug)]
pub struct ToolExecutor {
    registry: Arc<ToolRegistry>,
    inline: InlineToolRegistry,
    config: Arc<ToolExecutorConfig>,
}

impl ToolExecutor {
    #[must_use]
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        Self::with_config(
            registry,
            InlineToolRegistry::new(),
            ToolExecutorConfig::default(),
        )
    }

    #[must_use]
    pub fn with_config(
        registry: Arc<ToolRegistry>,
        inline: InlineToolRegistry,
        config: ToolExecutorConfig,
    ) -> Self {
        Self {
            registry,
            inline,
            config: Arc::new(config),
        }
    }

    #[must_use]
    pub fn registry(&self) -> &ToolRegistry {
        &self.registry
    }

    #[must_use]
    pub const fn inline(&self) -> &InlineToolRegistry {
        &self.inline
    }

    #[must_use]
    pub fn config(&self) -> &ToolExecutorConfig {
        &self.config
    }

    /// Runs the calls of one answer and saves each result in `log`. The row with the calls must be saved before.
    ///
    /// If the caller drops the future, the running tools end without a result.
    pub async fn execute_batch(
        &self,
        tool_calls: &[IncomingToolCall],
        ctx: &ToolContext,
        guardrails: &mut ToolCallGuardrailController,
        log: &mut ChatLog,
    ) -> BatchOutcome {
        let mut batch = Batch {
            executor: self,
            ctx,
            guardrails,
            log,
            results: Vec::with_capacity(tool_calls.len()),
            save_error: None,
        };
        for segment in self.plan(tool_calls, ctx).await {
            match segment.kind {
                BatchSegmentKind::Sequential => {
                    let of_one_kind = |one: &IncomingToolCall, next: &IncomingToolCall| {
                        is_terminal(one) == is_terminal(next)
                    };
                    for calls in segment.calls.chunk_by(of_one_kind) {
                        batch.run_in_order(calls).await;
                        if batch.save_error.is_some() {
                            break;
                        }
                    }
                }
                BatchSegmentKind::Parallel => batch.run_together(&segment.calls).await,
            }
            if batch.save_error.is_some() {
                break;
            }
        }
        if batch.save_error.is_none() {
            batch.fit_into_budget().await;
        }
        BatchOutcome {
            results: batch.results,
            save_error: batch.save_error,
        }
    }

    async fn plan(
        &self,
        tool_calls: &[IncomingToolCall],
        ctx: &ToolContext,
    ) -> Vec<BatchSegment<IncomingToolCall>> {
        let calls = tool_calls.to_vec();
        if calls.len() < 2 {
            let kind = BatchSegmentKind::Sequential;
            return vec![BatchSegment { kind, calls }];
        }
        let cwd = ctx.cwd.get();
        let policy = RegistryBatchPolicy {
            registry: Arc::clone(&self.registry),
            default_timeout: self.config.concurrent_timeout,
        };
        // It follows the links in the paths of the calls.
        blocking(move || plan_tool_batch_segments(&calls, Some(&cwd), &policy)).await
    }

    /// Runs one tool, without the guardrails and the deadline.
    async fn run_tool(self, name: String, args: Value, ctx: ToolContext) -> ToolOutput {
        let Some(handler) = self.inline.get(&name) else {
            return handle_function_call(&self.registry, &name, args, &ctx).await;
        };
        let args = coerce_tool_args_with_registry(&self.registry, &name, args);
        let check = check_tool_args(self.registry.get_entry(&name).as_ref(), &args);
        if let Some(refusal) = check.refusal {
            return ToolOutput::Text(refusal);
        }
        let answer = handler.execute(args, &ctx).await;
        let failed = answer.is_err();
        let answer = answer_of_handler(&name, answer);
        if failed || check.unknown.is_empty() {
            answer
        } else {
            flag_unknown_args(answer, &name, &check.unknown, &check.valid)
        }
    }

    fn sequential_limit(&self, call: &Call) -> Option<Duration> {
        if SEQUENTIAL_DEADLINE_EXEMPT_TOOLS.contains(&call.name.as_str()) {
            return None;
        }
        let floor = declared_deadline_floor(&self.registry, &call.name, &call.args);
        let limit = deadline_with_floor(self.config.sequential_timeout, floor);
        extend_tool_timeout(&self.registry, &call.name, limit)
    }
}

/// A call with read arguments.
#[derive(Clone, Debug)]
struct Call {
    id: String,
    name: String,
    args: Value,
    exact_args: Option<Arc<JsonObject>>,
}

impl Call {
    /// The call, and the text for the model if its arguments are no JSON object.
    fn parse(call: &IncomingToolCall) -> (Self, Option<String>) {
        let (args, exact_args, error) = match read_tool_arguments(&call.arguments) {
            Ok((args, exact)) => (args, Some(Arc::new(exact)), None),
            Err(error) => (Value::Object(Map::new()), None, Some(error)),
        };
        let parsed = Self {
            id: call.pairing_id(),
            name: canonical_tool_name(&call.name).to_owned(),
            args,
            exact_args,
        };
        (parsed, error)
    }

    /// The arguments with their texts in the form of [`ferrmes_types::python_text`].
    fn python_args(&self) -> Value {
        self.exact_args.as_ref().map_or_else(
            || self.args.clone(),
            |exact| json_to_python_value(&Json::from(&**exact)),
        )
    }

    /// The context of this call, from the one of the turn.
    fn context(&self, turn: &ToolContext) -> ToolContext {
        ToolContext {
            exact_args: self.exact_args.clone(),
            ..turn.with_call_id(self.id.clone())
        }
    }
}

/// Hermes runs the terminal commands beside each other as a group of its own (`terminal_approval_runs`). After a stop, the
/// model reads another text for the calls of a later group than for the rest of the group that ran.
fn is_terminal(call: &IncomingToolCall) -> bool {
    let (call, error) = Call::parse(call);
    let device = call.args["device"].as_str().unwrap_or_default().trim();
    call.name == "terminal" && error.is_none() && matches!(device, "" | "agent")
}

/// The end of a call, before the limits and marks for the model.
struct Ended {
    output: ToolOutput,
    duration: Duration,
    is_error: bool,
    blocked: bool,
    effect: Option<Effect>,
}

impl Ended {
    /// An output that says itself whether it is an error.
    fn with_output(name: &str, output: ToolOutput, duration: Duration) -> Self {
        Self {
            is_error: detect_tool_failure(name, &output).0,
            output,
            duration,
            blocked: false,
            effect: None,
        }
    }
}

/// The deadline of a call or a parallel group. The time that a person needs for an answer does not count.
struct Deadline {
    started: Instant,
    limit: Option<Duration>,
    human_wait_before: Duration,
}

impl Deadline {
    fn new(limit: Option<Duration>, ctx: &ToolContext) -> Self {
        Self {
            started: Instant::now(),
            limit,
            human_wait_before: human_wait(ctx),
        }
    }

    fn remaining(&self, ctx: &ToolContext) -> Option<Duration> {
        let waited = human_wait(ctx).saturating_sub(self.human_wait_before);
        let limit = self.limit?.saturating_add(waited);
        Some(limit.saturating_sub(self.started.elapsed()))
    }

    fn is_over(&self, ctx: &ToolContext) -> bool {
        self.remaining(ctx).is_some_and(|left| left.is_zero())
    }

    async fn over(&self, ctx: &ToolContext) {
        loop {
            match self.remaining(ctx) {
                None => std::future::pending().await,
                Some(Duration::ZERO) => return,
                Some(left) => sleep(left.max(MIN_DEADLINE_SLEEP)).await,
            }
        }
    }
}

fn human_wait(ctx: &ToolContext) -> Duration {
    ctx.approval
        .human_wait()
        .map_or(Duration::ZERO, HumanWaitClock::elapsed)
}

/// The calls of one answer while they run.
struct Batch<'a> {
    executor: &'a ToolExecutor,
    /// The context of the turn. Each call gets its own one from it.
    ctx: &'a ToolContext,
    guardrails: &'a mut ToolCallGuardrailController,
    log: &'a mut ChatLog,
    results: Vec<ExecutedToolResult>,
    save_error: Option<StoreError>,
}

impl Batch<'_> {
    async fn run_in_order(&mut self, calls: &[IncomingToolCall]) {
        for (index, incoming) in calls.iter().enumerate() {
            if self.ctx.is_cancelled() {
                self.print_skipped(calls.len() - index, "tool call(s)");
                self.skip(&calls[index..], "cancelled tool result", |name, why| {
                    format!("[Tool execution cancelled — {name} was skipped. {why}]")
                })
                .await;
                return;
            }
            let (call, error) = Call::parse(incoming);
            if let Some(error) = error {
                self.refuse_arguments(call, error).await;
                if self.save_error.is_some() {
                    return;
                }
                continue;
            }
            let ended = self.run_alone(&call).await;
            self.publish(call, ended).await;
            if self.save_error.is_some() {
                return;
            }
            let rest = &calls[index + 1..];
            if self.ctx.is_cancelled() && !rest.is_empty() {
                self.print_skipped(rest.len(), "remaining tool call(s)");
                self.skip(rest, "skipped tool result", |name, why| {
                    format!("[Tool execution skipped — {name} was not started. {why}]")
                })
                .await;
                return;
            }
        }
    }

    fn print_skipped(&self, count: usize, what: &str) {
        let line = format!("⚡ Interrupt: skipping {count} {what}");
        self.ctx.events.print(line);
    }

    /// Gives a result to calls that do not start, until one of them cannot be saved.
    async fn skip(
        &mut self,
        calls: &[IncomingToolCall],
        stage: &str,
        text: impl Fn(&str, &str) -> String,
    ) {
        let why = self.ctx.interrupt.skip_wording();
        for call in calls {
            // As the model wrote it, also if it is an old name of the tool.
            let name = if call.name.is_empty() {
                "tool"
            } else {
                &call.name
            };
            let display_output = ToolOutput::Text(text(name, &why));
            let (output, _) = self.for_model(name, display_output.clone(), None);
            let effect = Some(Effect::Nothing);
            let id = call.pairing_id();
            let saved = self.save(&id, name, &output, effect.clone(), stage).await;
            self.results.push(ExecutedToolResult {
                tool_call_id: id,
                tool_name: name.to_owned(),
                args: Value::Object(Map::new()),
                output,
                display_output,
                duration: Duration::ZERO,
                is_error: true,
                blocked: false,
                effect,
                saved,
            });
            if !saved {
                return;
            }
        }
    }

    async fn refuse_arguments(&mut self, call: Call, error: String) {
        let display_output = ToolOutput::Text(error);
        let (output, _) = self.for_model(&call.name, display_output.clone(), None);
        let stage = "invalid tool arguments";
        let saved = self.save(&call.id, &call.name, &output, None, stage).await;
        self.results.push(ExecutedToolResult {
            tool_call_id: call.id,
            tool_name: call.name,
            args: call.args,
            output,
            display_output,
            duration: Duration::ZERO,
            is_error: true,
            blocked: true,
            effect: None,
            saved,
        });
    }

    /// The text for the model if a call must not run.
    fn refusal(&mut self, call: &Call) -> Option<ToolOutput> {
        if let Some(body) = pruned_arguments_block(&call.name, &call.args) {
            return Some(ToolOutput::Text(python_json(&Value::Object(body))));
        }
        let decision = self.guardrails.before_call(&call.name, &call.python_args());
        (!decision.allows_execution())
            .then(|| ToolOutput::Text(toolguard_synthetic_result(&decision)))
    }

    /// Announces a call that runs now, and gives its context.
    async fn begin(&self, call: &Call) -> ToolContext {
        let event = ToolLifecycleEvent::Started {
            tool_id: call.id.clone(),
            name: call.name.clone(),
            args: self.display_args(&call.name, &call.args),
            exact_args: call.exact_args.clone(),
            view: Box::default(),
        };
        self.ctx.events.emit(event).await;
        call.context(self.ctx)
    }

    async fn run_alone(&mut self, call: &Call) -> Ended {
        let started = Instant::now();
        let name = &call.name;
        if let Some(refusal) = self.refusal(call) {
            return Ended {
                blocked: true,
                ..Ended::with_output(name, refusal, started.elapsed())
            };
        }
        let ctx = self.begin(call).await;
        let interrupt = ctx.interrupt.clone();
        let deadline = Deadline::new(self.executor.sequential_limit(call), self.ctx);
        let mut worker = JoinSet::new();
        let executor = self.executor.clone();
        worker.spawn(executor.run_tool(name.clone(), call.args.clone(), ctx));

        // These tools ask the user something and wait for the answer or a stop by themselves.
        let waits_for_user = NEVER_PARALLEL_TOOLS.contains(&name.as_str());
        let is_stopped = tokio::select! {
            biased;
            ended = output_of(&mut worker, name) => {
                return Ended::with_output(name, ended, started.elapsed());
            }
            () = deadline.over(self.ctx), if !waits_for_user => false,
            () = self.ctx.interrupt.stopped(), if !waits_for_user => true,
        };
        interrupt.abandon_call();
        if is_stopped && let Ok(ended) = timeout(STOP_GRACE, output_of(&mut worker, name)).await {
            return Ended::with_output(name, ended, started.elapsed());
        }
        let_go(worker);
        let text = if is_stopped {
            let why = self.ctx.interrupt.abandon_wording();
            let elapsed = started.elapsed().as_secs_f64();
            info!(target: "agent.tool_executor", "sequential tool {name} abandoned due to {why} ({elapsed:.1}s elapsed)");
            format!("[Tool execution cancelled — {name} was abandoned: {why}]")
        } else {
            let limit = deadline.limit.unwrap_or_default().as_secs_f64();
            warn!(target: "agent.tool_executor", "sequential tool {name} timed out after {limit:.1}s");
            format!("Error executing tool '{name}': timed out after {limit:.1}s")
        };
        Ended {
            effect: Some(Effect::Unknown),
            ..Ended::with_output(name, ToolOutput::Text(text), started.elapsed())
        }
    }

    /// Observes, logs, saves and announces the end of a sequential call.
    async fn publish(&mut self, call: Call, mut ended: Ended) {
        let length = shown_text(&ended.output).chars().count();
        if !ended.blocked {
            ended.output = self.observe(&call, ended.output, ended.is_error);
            self.note_edit(&call, &ended).await;
        }
        let (name, duration) = (&call.name, ended.duration.as_secs_f64());
        if ended.is_error {
            let shown = match &ended.output {
                ToolOutput::Text(text) => text.chars().take(200).collect(),
                pictures @ ToolOutput::Multimodal { .. } => shown_text(pictures),
            };
            log_error(name, duration, &shown);
        } else {
            info!(target: "agent.tool_executor", "tool {name} completed ({duration:.2}s, {length} chars)");
        }
        let (result, _) = self.commit(call, ended, "").await;
        self.results.push(result);
    }

    /// The guardrails read a result. They can add a note, or put a reference to an equal earlier one in its place.
    fn observe(&mut self, call: &Call, output: ToolOutput, is_error: bool) -> ToolOutput {
        let stall_guards = self.executor.config.stall_guards_enabled;
        let (output, _, _) = self.guardrails.apply_observation(
            &call.name,
            &call.python_args(),
            output,
            is_error,
            &call.id,
            stall_guards,
        );
        output
    }

    /// Remembers a file that a call did not change, for the note at the end of the turn.
    async fn note_edit(&self, call: &Call, ended: &Ended) {
        let Value::Object(args) = &call.args else {
            return;
        };
        if !FILE_MUTATING_TOOL_NAMES.contains(&&*call.name) {
            return;
        }
        let (edits, folder) = (self.ctx.failed_edits.clone(), self.ctx.cwd.get());
        let (tool, args) = (call.name.clone(), args.clone());
        let (output, is_error) = (ended.output.text_summary(), ended.is_error);
        blocking(move || edits.note(&tool, &args, &output, is_error, &folder)).await;
    }

    /// Saves the result of a call. If that works, the surfaces learn about it. It also gives the rules of folders that the
    /// call brought: they are only in the text for the model.
    async fn commit(
        &mut self,
        call: Call,
        ended: Ended,
        place: &str,
    ) -> (ExecutedToolResult, Option<String>) {
        let Call {
            id,
            name,
            args,
            exact_args,
        } = call;
        let (display_output, output) = self.archive(&name, &id, ended.output).await;
        if let Some(path) = archive_path(&output) {
            self.guardrails.record_persisted_result(&id, &path);
        }
        let rules = self.folder_rules(&name, exact_args).await;
        let (output, risk) = self.for_model(&name, output, rules.as_deref());
        let stage = format!("tool result{place}");
        let effect = ended.effect.clone();
        let saved = self.save(&id, &name, &output, effect, &stage).await;
        let result = ExecutedToolResult {
            tool_call_id: id,
            tool_name: name,
            args,
            output,
            display_output,
            duration: ended.duration,
            is_error: ended.is_error,
            blocked: ended.blocked,
            effect: ended.effect,
            saved,
        };
        if saved {
            self.announce(&result, risk).await;
        }
        (result, rules)
    }

    /// The rules of the folders that a call touched for the first time, also if it failed or never ran
    /// (`check_tool_call`). A call without readable arguments touches none.
    async fn folder_rules(&self, name: &str, args: Option<Arc<JsonObject>>) -> Option<String> {
        let (find, name, args) = (self.ctx.folder_rules.clone()?, name.to_owned(), args?);
        blocking(move || find(&name, &args)).await
    }

    /// Moves a long text into the archive of the chat. Gives the output as it was, and the one with only the start of
    /// the text.
    async fn archive(&self, name: &str, id: &str, output: ToolOutput) -> (ToolOutput, ToolOutput) {
        let executor = self.executor.clone();
        let archives = self.ctx.archives.clone();
        let (name, id) = (name.to_owned(), id.to_owned());
        blocking(move || {
            let (budget, registry) = (&executor.config.budget, Some(&*executor.registry));
            let short = spill_tool_output(&output, &name, &id, &archives, budget, registry);
            (output, short)
        })
        .await
    }

    /// Adds the rules of folders, leaves out pictures that the model cannot read, hides the known keys, and marks the output
    /// of a source that nobody trusts.
    fn for_model(
        &self,
        name: &str,
        output: ToolOutput,
        rules: Option<&str>,
    ) -> (ToolOutput, Option<OutputRisk>) {
        let output = match rules {
            Some(rules) => append_text(output, rules),
            None => output,
        };
        let output = readable_for(&self.ctx.model, name, output);
        let output = hide_known_secrets(output, &self.ctx.secrets);
        let scan = self.ctx.threat_scan.as_ref();
        let risk = scan.and_then(|scan| tool_output_risk(name, &output, None, scan));
        (wrap_tool_result_output(name, output, None), risk)
    }

    /// Saves one row, or nothing more after an earlier error.
    async fn save(
        &mut self,
        id: &str,
        name: &str,
        output: &ToolOutput,
        effect: Option<Effect>,
        stage: &str,
    ) -> bool {
        if self.save_error.is_some() {
            return false;
        }
        match self.log.append_result(id, name, output, effect).await {
            Ok(()) => true,
            Err(error) => {
                warn!(target: "agent.tool_executor", "Incremental tool-call persistence failed after {stage} {name}: {}", error.log_message());
                self.save_error = Some(error);
                false
            }
        }
    }

    async fn announce(&self, result: &ExecutedToolResult, risk: Option<OutputRisk>) {
        let (tool_id, name) = (&result.tool_call_id, &result.tool_name);
        if !result.blocked {
            let event = ToolLifecycleEvent::Completed {
                tool_id: tool_id.clone(),
                name: name.clone(),
                args: self.display_args(name, &result.args),
                duration_s: result.duration.as_secs_f64(),
                result: result.display_output.clone(),
                is_error: result.is_error,
                view: Box::default(),
            };
            self.ctx.events.emit(event).await;
        }
        if let Some(risk) = risk.filter(|risk| risk.risk != RiskLevel::Low) {
            let event = ToolLifecycleEvent::OutputRisk {
                tool_id: tool_id.clone(),
                name: name.clone(),
                risk,
            };
            self.ctx.events.emit(event).await;
        }
    }

    fn display_args(&self, name: &str, args: &Value) -> Value {
        args.as_object().map_or_else(
            || args.clone(),
            |args| Value::Object(redact_tool_args_for_display(name, args, self.ctx)),
        )
    }

    /// Moves the longest texts into the archive until all results of the answer fit into the budget of a turn
    /// (`_finalize_tool_batch`).
    async fn fit_into_budget(&mut self) {
        let rows = self.results.iter().map(|result| TurnToolResult {
            tool_call_id: result.tool_call_id.clone(),
            tool_name: result.tool_name.clone(),
            output: result.output.clone(),
        });
        let mut rows: Vec<_> = rows.collect();
        let executor = self.executor.clone();
        let archives = self.ctx.archives.clone();
        let rows = blocking(move || {
            enforce_turn_budget(&mut rows, &archives, &executor.config.budget);
            rows
        })
        .await;
        let mut changed = Vec::new();
        for (result, row) in self.results.iter_mut().zip(rows) {
            if result.output != row.output {
                result.output = row.output;
                changed.push((result.tool_call_id.as_str(), &result.output));
            }
        }
        // If a row keeps its full text, only this turn reads the short one.
        self.log.change_results(&changed).await;
    }
}

/// The text of a result with a picture, if the model takes no picture there (`_tool_result_content_for_active_model`).
fn readable_for(model: &ActiveModel, name: &str, output: ToolOutput) -> ToolOutput {
    let ToolOutput::Multimodal { content, .. } = &output else {
        return output;
    };
    let is_picture = |part: &Value| {
        let kind = part.get("type").and_then(Value::as_str);
        matches!(kind, Some("image_url" | "input_image"))
    };
    if !content.iter().any(is_picture) {
        return output;
    }
    let summary = output.text_summary();
    match model.pictures {
        PictureSupport::Everywhere => output,
        PictureSupport::NotInResults => ToolOutput::Text(summary),
        PictureSupport::Nowhere if name == "computer_use" => {
            let error = json!({
                "error": "computer_use returned screenshot/image content, but the active model/provider does not \
                    support image input. Switch to a vision-capable model for desktop computer use, or use browser \
                    tools for browser tasks.",
                "text_summary": summary,
            });
            ToolOutput::Text(Json::from(error).as_str().to_owned())
        }
        PictureSupport::Nowhere => {
            warn!(target: "run_agent",
                "Tool {name} returned image content for non-vision model {}/{}; falling back to text summary",
                model.provider, model.name
            );
            ToolOutput::Text(summary)
        }
    }
}

/// Waits for the only tool of `worker`. A panic becomes the text that Hermes gives for an exception.
async fn output_of(worker: &mut JoinSet<ToolOutput>, name: &str) -> ToolOutput {
    match worker.join_next().await {
        Some(ended) => finished_output(ended, name),
        None => std::future::pending().await,
    }
}

fn finished_output(ended: Result<ToolOutput, JoinError>, name: &str) -> ToolOutput {
    let error = match ended {
        Ok(output) => return output,
        Err(error) => error,
    };
    let message = match error.try_into_panic() {
        Ok(panic) => match panic.downcast::<String>() {
            Ok(message) => *message,
            Err(panic) => panic
                .downcast_ref::<&str>()
                .map_or("thread did not return a result", |message| message)
                .to_owned(),
        },
        Err(error) => error.to_string(),
    };
    error!(target: "agent.tool_executor", "_invoke_tool raised for {name}: {message}");
    ToolOutput::Text(format!("Error executing tool '{name}': {message}"))
}

/// Gives tools that must end a moment for it, and then drops them. Nobody reads their answers: the model already has
/// one for these calls.
fn let_go<T: Send + 'static>(mut workers: JoinSet<T>) {
    tokio::spawn(async move {
        let all_ended = async { while workers.join_next().await.is_some() {} };
        if timeout(STOP_GRACE, all_ended).await.is_err() {
            workers.abort_all();
        }
    });
}

/// The first archive that the output names.
fn archive_path(output: &ToolOutput) -> Option<String> {
    match output {
        ToolOutput::Text(text) => extract_persisted_path(text),
        ToolOutput::Multimodal {
            content,
            text_summary,
        } => {
            let texts = content.iter().filter_map(|part| part.get("text")?.as_str());
            std::iter::once(text_summary.as_str())
                .chain(texts)
                .find_map(extract_persisted_path)
        }
    }
}

/// `str(result)`.
fn shown_text(output: &ToolOutput) -> String {
    match output {
        ToolOutput::Text(text) => text.clone(),
        ToolOutput::Multimodal { .. } => python_str(&output.to_wire_value()),
    }
}

fn log_error(name: &str, duration: f64, shown: &str) {
    warn!(target: "agent.tool_executor", "Tool {name} returned error ({duration:.2}s): {shown}");
}

/// Runs work that waits for the disk. A panic in it goes on in the caller.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match spawn_blocking(work).await {
        Ok(value) => value,
        Err(error) => match error.try_into_panic() {
            Ok(panic) => resume_unwind(panic),
            // Only the end of the runtime cancels this work, and that drops the caller too.
            Err(_) => std::future::pending().await,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };

    use serde_json::{Value, json};

    use crate::{
        BoxFuture, ChatLog, IncomingToolCall, Interrupt, ToolCallGuardrailController, ToolContext,
        ToolError, ToolExecutor, ToolHandler, ToolOutput, ToolRegistration, ToolRegistry,
    };

    struct ClearedTokenHandler {
        turn_interrupt: Interrupt,
        cleared_slot: Arc<Mutex<Option<Interrupt>>>,
        observed_cancel: Arc<AtomicBool>,
    }

    impl ToolHandler for ClearedTokenHandler {
        fn execute<'a>(
            &'a self,
            _args: Value,
            ctx: &'a ToolContext,
        ) -> BoxFuture<'a, Result<ToolOutput, ToolError>> {
            Box::pin(async move {
                // Stop arrives while the tool is running; the tool then clears its interrupt
                // token (creating a detached child token that only `abandon_call` cancels).
                self.turn_interrupt.stop(Some("user stop"));
                assert!(
                    ctx.interrupt.is_stopped(),
                    "call interrupt must observe the turn stop before clearing"
                );
                let cleared = ctx.interrupt.cleared();
                assert!(
                    !cleared.is_stopped(),
                    "cleared token starts uncancelled after earlier stop"
                );
                *self
                    .cleared_slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(cleared.clone());
                cleared.stopped().await;
                self.observed_cancel.store(true, Ordering::SeqCst);
                Ok(ToolOutput::Text("cancelled via cleared token".to_owned()))
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn run_alone_cancels_cleared_interrupt_token_on_stop() {
        let ctx = ToolContext::new("/work".into(), "/home/hermes".into());
        let cleared_slot = Arc::new(Mutex::new(None));
        let observed_cancel = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(ClearedTokenHandler {
            turn_interrupt: ctx.interrupt.clone(),
            cleared_slot: Arc::clone(&cleared_slot),
            observed_cancel: Arc::clone(&observed_cancel),
        });
        let registry = Arc::new(ToolRegistry::new());
        let registered = registry.register(
            ToolRegistration::new("slow_write", "tests", json!({"type": "object"}), handler),
            false,
        );
        assert!(registered.is_ok());

        let executor = ToolExecutor::new(registry);
        let call = IncomingToolCall::new("call_1", "slow_write", "{}");
        let mut guardrails = ToolCallGuardrailController::default();
        let mut log = ChatLog::unsaved();
        let outcome = executor
            .execute_batch(&[call], &ctx, &mut guardrails, &mut log)
            .await;

        let cleared = cleared_slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .expect("tool created a cleared interrupt token");
        assert!(
            cleared.is_stopped(),
            "run_alone must cancel cleared child tokens via abandon_call when a stop arrives"
        );
        assert!(
            observed_cancel.load(Ordering::SeqCst),
            "tool waiting on its cleared interrupt token must wake up and exit"
        );
        assert_eq!(outcome.results.len(), 1);
    }
}
