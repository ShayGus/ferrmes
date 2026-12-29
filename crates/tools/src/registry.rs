//! Central tool registry with schema storage, `check_fn` TTL/grace/timeout caching, and dispatch.
//!
//! Ported from Hermes Agent v1.0.8 `tools/registry.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    any::Any,
    collections::{HashMap, HashSet},
    hash::{BuildHasher, Hash, Hasher},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, OnceLock, PoisonError, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use ferrmes_types::str_repr;
use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value};
use tracing::{debug, error, info, warn};

use crate::{
    arg_validation::{check_tool_args, flag_unknown_args},
    context::ToolContext,
    json_fmt::{json_loads, python_json, python_type_name},
    results::sanitize_tool_error,
    traits::{ToolError, ToolHandler, ToolOutput},
};

/// Cap on a tool error body destined for model context (matching `_MAX_TOOL_ERROR_CHARS`).
pub const MAX_TOOL_ERROR_CHARS: usize = 2048;
/// Suffix appended when a tool error body exceeds [`MAX_TOOL_ERROR_CHARS`].
pub const TOOL_ERROR_TRUNCATION_MARKER: &str = "… [truncated]";
/// Cap on logged error bodies.
pub const MAX_LOGGED_ERROR_CHARS: usize = 8192;

/// `check_fn` cache TTL (30 s, matching `_CHECK_FN_TTL_SECONDS`).
pub const CHECK_FN_TTL: Duration = Duration::from_secs(30);
/// Failure grace window after a previous success (60 s, matching `_CHECK_FN_FAILURE_GRACE_SECONDS`).
pub const CHECK_FN_FAILURE_GRACE: Duration = Duration::from_secs(60);
/// Reuse window for a grace-served `true` verdict (5 s, matching `_CHECK_FN_GRACE_REUSE_SECONDS`).
pub const CHECK_FN_GRACE_REUSE: Duration = Duration::from_secs(5);
/// Timeout for a single `check_fn` probe (10 s, matching `_CHECK_FN_PROBE_TIMEOUT_SECONDS`).
pub const CHECK_FN_PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const CHECK_FN_CACHE_MAX: usize = 512;

/// Bounds an error body destined for model context; logs a longer prefix at debug level.
#[must_use]
pub fn bound_error_text(text: &str) -> String {
    let char_count = text.chars().count();
    if char_count <= MAX_TOOL_ERROR_CHARS {
        return text.to_owned();
    }
    let logged: String = text.chars().take(MAX_LOGGED_ERROR_CHARS).collect();
    debug!(target: "tools.registry", "tool error body truncated for context ({char_count} chars): {logged}");
    let prefix: String = text.chars().take(MAX_TOOL_ERROR_CHARS).collect();
    format!("{prefix}{TOOL_ERROR_TRUNCATION_MARKER}")
}

/// Trims an oversized `"error"` field inside a JSON string result at the dispatch boundary.
#[must_use]
pub fn bound_json_error_result(result: &str) -> String {
    if result.chars().count() <= MAX_TOOL_ERROR_CHARS || !result.contains("\"error\"") {
        return result.to_owned();
    }
    let Ok(Value::Object(mut payload)) = json_loads(result) else {
        return result.to_owned();
    };
    let Some(error_str) = payload.get("error").and_then(Value::as_str) else {
        return result.to_owned();
    };
    if error_str.chars().count() <= MAX_TOOL_ERROR_CHARS {
        return result.to_owned();
    }
    let bounded = bound_error_text(error_str);
    payload.insert("error".to_owned(), Value::String(bounded));
    python_json(&Value::Object(payload))
}

/// Returns `'{"error": "<message>"}'` with bounded error body (Python JSON formatting).
#[must_use]
pub fn tool_error(message: &str) -> String {
    let mut map = Map::new();
    map.insert("error".to_owned(), Value::String(bound_error_text(message)));
    python_json(&Value::Object(map))
}

/// Returns `'{"error": "<message>", ...}'` with bounded error body and extra fields.
#[must_use]
pub fn tool_error_with_extra(message: &str, extra: Map<String, Value>) -> String {
    let mut map = Map::with_capacity(extra.len() + 1);
    map.insert("error".to_owned(), Value::String(bound_error_text(message)));
    for (k, v) in extra {
        map.insert(k, v);
    }
    python_json(&Value::Object(map))
}

/// Encodes a JSON value as a Python-compatible JSON tool result string.
#[must_use]
pub fn tool_result(data: &Value) -> String {
    python_json(data)
}

/// Dynamic schema override callback (zero-arg callable returning fields shallow-merged onto `schema`).
pub type DynamicSchemaOverridesFn =
    Arc<dyn Fn() -> Result<Map<String, Value>, String> + Send + Sync>;

/// Per-call deadline floor callback (`args -> Option<seconds>`).
pub type DeadlineFloorFn = Arc<dyn Fn(&Value) -> Option<f64> + Send + Sync>;

/// Availability probe callback (`() -> bool`).
pub type CheckFn = Arc<dyn Fn() -> bool + Send + Sync>;

/// The monotonic clock of a registry, which the `check_fn` verdicts age by.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

/// Errors returned when registering a tool.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("Tool {}: schema must be a dict, got {got}", str_repr(.name.as_str()))]
    SchemaNotObject { name: String, got: &'static str },
    #[error("Tool {}: schema['parameters'] must be an object (JSON Schema dict), got {got}", str_repr(.name.as_str()))]
    ParametersNotObject { name: String, got: &'static str },
}

/// Input specification for [`ToolRegistry::register`].
#[derive(Clone)]
pub struct ToolRegistration {
    pub name: String,
    pub toolset: String,
    pub schema: Value,
    pub handler: Arc<dyn ToolHandler>,
    /// True for tools shipped by ferrmes/Hermes (outside `mcp-*`); controls argument validation rules.
    pub is_builtin: bool,
    pub check_fn: Option<CheckFn>,
    /// When true, `check_fn` bypasses the TTL/grace cache (`no_cache_check_fn`).
    pub no_cache_check: bool,
    pub requires_env: Vec<String>,
    pub description: String,
    pub emoji: String,
    pub max_result_size_chars: Option<f64>,
    pub dynamic_schema_overrides: Option<DynamicSchemaOverridesFn>,
    pub execution_timeout: Option<f64>,
    pub compat_args: HashSet<String>,
    pub self_checked_args: HashSet<String>,
    pub deadline_floor: Option<DeadlineFloorFn>,
    pub default_platforms: HashSet<String>,
    pub search_hint: String,
}

impl ToolRegistration {
    /// Creates a built-in tool registration with sensible defaults matching Hermes `registry.register`.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        toolset: impl Into<String>,
        schema: Value,
        handler: Arc<dyn ToolHandler>,
    ) -> Self {
        let name = name.into();
        let toolset = toolset.into();
        let is_builtin = !toolset.starts_with("mcp-");
        let description = schema
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        Self {
            name,
            toolset,
            schema,
            handler,
            is_builtin,
            check_fn: None,
            no_cache_check: false,
            requires_env: Vec::new(),
            description,
            emoji: String::new(),
            max_result_size_chars: None,
            dynamic_schema_overrides: None,
            execution_timeout: None,
            compat_args: HashSet::new(),
            self_checked_args: HashSet::new(),
            deadline_floor: None,
            default_platforms: HashSet::new(),
            search_hint: String::new(),
        }
    }
}

/// Stored metadata for one registered tool.
#[derive(Clone)]
pub struct ToolEntry {
    pub name: String,
    pub toolset: String,
    pub schema: Value,
    pub handler: Arc<dyn ToolHandler>,
    pub is_builtin: bool,
    pub check_fn: Option<CheckFn>,
    pub no_cache_check: bool,
    pub requires_env: Vec<String>,
    pub description: String,
    pub emoji: String,
    pub max_result_size_chars: Option<f64>,
    pub dynamic_schema_overrides: Option<DynamicSchemaOverridesFn>,
    pub execution_timeout: Option<f64>,
    pub compat_args: HashSet<String>,
    pub self_checked_args: HashSet<String>,
    pub deadline_floor: Option<DeadlineFloorFn>,
    pub default_platforms: HashSet<String>,
    pub search_hint: String,
}

impl std::fmt::Debug for ToolEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolEntry")
            .field("name", &self.name)
            .field("toolset", &self.toolset)
            .field("is_builtin", &self.is_builtin)
            .field("requires_env", &self.requires_env)
            .field("emoji", &self.emoji)
            .field("max_result_size_chars", &self.max_result_size_chars)
            .field("execution_timeout", &self.execution_timeout)
            .finish_non_exhaustive()
    }
}

impl ToolEntry {
    /// True when this entry represents a built-in Hermes tool (not `mcp-*` and marked built-in).
    #[must_use]
    pub fn is_builtin_tool(&self) -> bool {
        self.is_builtin && !self.toolset.starts_with("mcp-")
    }
}

/// Toolset availability metadata returned by [`ToolRegistry::get_available_toolsets`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsetAvailability {
    pub available: bool,
    pub tools: Vec<String>,
    pub description: String,
    pub requirements: Vec<String>,
}

/// Unavailable toolset info returned by [`ToolRegistry::check_tool_availability`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnavailableToolsetInfo {
    pub name: String,
    pub env_vars: Vec<String>,
    pub tools: Vec<String>,
}

/// Setup facts of one toolset returned by [`ToolRegistry::get_toolset_requirements`].
#[derive(Clone)]
pub struct ToolsetRequirements {
    pub name: String,
    pub env_vars: Vec<String>,
    /// The check of the last tool in the toolset that has one.
    pub check_fn: Option<CheckFn>,
    pub tools: Vec<String>,
}

/// The identity of a `check_fn`. It keeps the closure alive: the address of a dropped one could return with another
/// check, which would then answer with the old verdict.
#[derive(Clone)]
struct CheckFnKey(CheckFn);

impl CheckFnKey {
    fn address(&self) -> *const () {
        Arc::as_ptr(&self.0).cast()
    }
}

impl PartialEq for CheckFnKey {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}

impl Eq for CheckFnKey {}

impl Hash for CheckFnKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.address().hash(state);
    }
}

/// Why a `check_fn` gave no answer. The text continues the log line after the name of the check.
#[derive(Clone, Debug)]
enum ProbeFailure {
    TimedOut(String),
    /// With the text of the panic, or of the thread that did not start.
    Raised(String),
}

/// One run of a `check_fn`, shared by every caller that asks for the same check meanwhile.
#[derive(Default)]
struct Probe {
    outcome: OnceLock<Result<bool, ProbeFailure>>,
    /// Changes only under the lock of [`Probes::running`].
    timed_out: AtomicBool,
}

/// The probes that have not answered. A probe that timed out stays here until its thread ends, so that later calls
/// answer at once instead of starting one more thread that hangs.
#[derive(Default)]
struct Probes {
    running: Mutex<HashMap<CheckFnKey, Arc<Probe>>>,
    settled: Condvar,
}

impl Probes {
    /// Runs `check` on its own thread and waits at most `timeout`, as `_call_check_fn`. Shared callers join the
    /// running probe. An unshared one answers only for its own caller, and is recorded once it times out.
    fn call(
        self: &Arc<Self>,
        check: &CheckFnKey,
        shared: bool,
        timeout: Duration,
    ) -> Result<bool, ProbeFailure> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let current = running.get(check).cloned();
        if current
            .as_ref()
            .is_some_and(|probe| probe.timed_out.load(Ordering::Relaxed))
        {
            return Err(ProbeFailure::TimedOut("is still not answering".to_owned()));
        }
        let probe = match current {
            Some(probe) if shared => probe,
            _ => {
                let probe = Arc::new(Probe::default());
                if shared {
                    running.insert(check.clone(), Arc::clone(&probe));
                }
                drop(running);
                self.start(check, &probe);
                running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
                probe
            }
        };
        let (mut running, _) = self
            .settled
            .wait_timeout_while(running, timeout, |_| probe.outcome.get().is_none())
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = probe.outcome.get() {
            return outcome.clone();
        }
        probe.timed_out.store(true, Ordering::Relaxed);
        running.entry(check.clone()).or_insert(probe);
        Err(ProbeFailure::TimedOut(format!(
            "did not answer within {:.0}s",
            timeout.as_secs_f64()
        )))
    }

    fn start(self: &Arc<Self>, check: &CheckFnKey, probe: &Arc<Probe>) {
        let (probes, key, answered) = (Arc::clone(self), check.clone(), Arc::clone(probe));
        let started = thread::Builder::new()
            .name("check-fn-probe".to_owned())
            .spawn(move || {
                let outcome = catch_unwind(AssertUnwindSafe(|| (key.0)()))
                    .map_err(|panic| ProbeFailure::Raised(panic_text(panic.as_ref())));
                probes.settle(&key, &answered, outcome);
            });
        if let Err(error) = started {
            self.settle(check, probe, Err(ProbeFailure::Raised(error.to_string())));
        }
    }

    /// The outcome appears under the lock, so that a caller whose time is over cannot park a probe that has answered.
    fn settle(&self, check: &CheckFnKey, probe: &Arc<Probe>, outcome: Result<bool, ProbeFailure>) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running
            .get(check)
            .is_some_and(|current| Arc::ptr_eq(current, probe))
        {
            running.remove(check);
        }
        probe.outcome.get_or_init(|| outcome);
        drop(running);
        self.settled.notify_all();
    }
}

fn panic_text(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

/// One verdict per distinct check for the length of one pass, on top of the TTL cache.
type PassMemo = HashMap<CheckFnKey, (bool, Option<Instant>)>;

struct CheckFnCacheState {
    epoch: u64,
    ttl: Duration,
    failure_grace: Duration,
    grace_reuse: Duration,
    probe_timeout: Duration,
    cache: IndexMap<CheckFnKey, (Instant, bool)>,
    last_good: IndexMap<CheckFnKey, Instant>,
    ever_good: HashSet<CheckFnKey>,
    core_drop_warned: HashSet<CheckFnKey>,
}

impl CheckFnCacheState {
    fn new() -> Self {
        Self {
            epoch: 0,
            ttl: CHECK_FN_TTL,
            failure_grace: CHECK_FN_FAILURE_GRACE,
            grace_reuse: CHECK_FN_GRACE_REUSE,
            probe_timeout: CHECK_FN_PROBE_TIMEOUT,
            cache: IndexMap::new(),
            last_good: IndexMap::new(),
            ever_good: HashSet::new(),
            core_drop_warned: HashSet::new(),
        }
    }

    fn prune(&mut self, now: Instant) {
        let ttl = self.ttl;
        self.cache
            .retain(|_, (stamp, _)| now.saturating_duration_since(*stamp) < ttl);
        while self.cache.len() >= CHECK_FN_CACHE_MAX {
            self.cache.shift_remove_index(0);
        }
        let grace = self.failure_grace;
        self.last_good
            .retain(|_, stamp| now.saturating_duration_since(*stamp) < grace);
        while self.last_good.len() >= CHECK_FN_CACHE_MAX {
            self.last_good.shift_remove_index(0);
        }
    }
}

struct RegistryInner {
    tools: IndexMap<String, ToolEntry>,
    /// In the order of registration: the first alias of a toolset is the one that lists show.
    toolset_aliases: IndexMap<String, String>,
    /// The chat platforms that plugins brought, as in `gateway/platform_registry.py`.
    platforms: IndexSet<String>,
    generation: u64,
    core_tool_names: HashSet<String>,
}

/// Thread-safe tool registry matching Hermes `tools/registry.py::ToolRegistry`.
pub struct ToolRegistry {
    inner: RwLock<RegistryInner>,
    check_cache: Mutex<CheckFnCacheState>,
    probes: Arc<Probes>,
    clock: Clock,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ToolRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        f.debug_struct("ToolRegistry")
            .field("tool_count", &guard.tools.len())
            .field("generation", &guard.generation)
            .finish_non_exhaustive()
    }
}

impl ToolRegistry {
    /// Creates an empty tool registry seeded with Hermes's core tool names.
    #[must_use]
    pub fn new() -> Self {
        Self::with_clock(Arc::new(Instant::now))
    }

    /// As [`Self::new`], but the verdicts of the checks age by `clock`. The limit of one probe stays real time.
    #[must_use]
    pub fn with_clock(clock: Clock) -> Self {
        Self {
            inner: RwLock::new(RegistryInner {
                tools: IndexMap::new(),
                toolset_aliases: IndexMap::new(),
                platforms: IndexSet::new(),
                generation: 0,
                core_tool_names: crate::toolsets::HERMES_CORE_TOOLS
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            }),
            check_cache: Mutex::new(CheckFnCacheState::new()),
            probes: Arc::default(),
            clock,
        }
    }

    /// The time on the clock that the verdicts of the checks age by.
    pub(crate) fn now(&self) -> Instant {
        (self.clock)()
    }

    /// Configures custom `check_fn` cache durations (primarily for deterministic testing).
    pub fn set_check_fn_timing(
        &self,
        ttl: Duration,
        failure_grace: Duration,
        grace_reuse: Duration,
        probe_timeout: Duration,
    ) {
        let mut cache = self
            .check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        cache.ttl = ttl;
        cache.failure_grace = failure_grace;
        cache.grace_reuse = grace_reuse;
        cache.probe_timeout = probe_timeout;
    }

    /// Current mutation generation counter (bumped on register/deregister/alias).
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .generation
    }

    /// Current `check_fn` cache invalidation epoch.
    #[must_use]
    pub fn check_fn_cache_epoch(&self) -> u64 {
        self.check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .epoch
    }

    /// Drops all cached `check_fn` verdicts and bumps the cache epoch. A probe that hangs stays known.
    pub fn invalidate_check_fn_cache(&self) {
        let mut cache = self
            .check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        cache.epoch += 1;
        cache.cache.clear();
        cache.last_good.clear();
        cache.ever_good.clear();
        cache.core_drop_warned.clear();
    }

    /// Registers a tool (rejects cross-toolset shadowing unless `override_existing` is true).
    ///
    /// Returns `Ok(true)` if registered, `Ok(false)` if rejected due to cross-toolset shadowing.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] if `schema` or `schema["parameters"]` is not a JSON object.
    pub fn register(
        &self,
        reg: ToolRegistration,
        override_existing: bool,
    ) -> Result<bool, RegistryError> {
        if !reg.schema.is_object() {
            return Err(RegistryError::SchemaNotObject {
                name: reg.name,
                got: python_type_name(&reg.schema),
            });
        }
        if let Some(params) = reg.schema.get("parameters")
            && !params.is_null()
            && !params.is_object()
        {
            return Err(RegistryError::ParametersNotObject {
                name: reg.name,
                got: python_type_name(params),
            });
        }

        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = inner.tools.get(&reg.name)
            && existing.toolset != reg.toolset
        {
            if override_existing {
                info!(
                    target: "tools.registry",
                    "Tool '{}': toolset '{}' overriding existing toolset '{}' (override=True opt-in)",
                    reg.name, reg.toolset, existing.toolset
                );
            } else {
                error!(
                    target: "tools.registry",
                    "Tool registration REJECTED: '{}' (toolset '{}') would shadow existing tool \
                     from toolset '{}'. Pass override=True to register() if the replacement is \
                     intentional, or deregister the existing tool first.",
                    reg.name, reg.toolset, existing.toolset
                );
                return Ok(false);
            }
        }

        let description = if reg.description.is_empty() {
            reg.schema
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        } else {
            reg.description
        };

        let entry = ToolEntry {
            name: reg.name.clone(),
            toolset: reg.toolset,
            schema: reg.schema,
            handler: reg.handler,
            is_builtin: reg.is_builtin,
            check_fn: reg.check_fn,
            no_cache_check: reg.no_cache_check,
            requires_env: reg.requires_env,
            description,
            emoji: reg.emoji,
            max_result_size_chars: reg.max_result_size_chars,
            dynamic_schema_overrides: reg.dynamic_schema_overrides,
            execution_timeout: reg.execution_timeout,
            compat_args: reg.compat_args,
            self_checked_args: reg.self_checked_args,
            deadline_floor: reg.deadline_floor,
            default_platforms: reg.default_platforms,
            search_hint: reg.search_hint,
        };
        inner.tools.insert(reg.name, entry);
        inner.generation += 1;
        Ok(true)
    }

    /// Removes a tool by name; drops aliases pointing at its toolset if it was the last tool in it.
    pub fn deregister(&self, name: &str) -> bool {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        let Some(removed) = inner.tools.shift_remove(name) else {
            return false;
        };
        let toolset = removed.toolset;
        let still_present = inner.tools.values().any(|e| e.toolset == toolset);
        if !still_present {
            inner.toolset_aliases.retain(|_, target| target != &toolset);
        }
        inner.generation += 1;
        debug!(target: "tools.registry", "Deregistered tool: {name}");
        true
    }

    /// Registers an alias pointing to a canonical toolset name.
    pub fn register_toolset_alias(&self, alias: impl Into<String>, toolset: impl Into<String>) {
        let alias = alias.into();
        let toolset = toolset.into();
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = inner.toolset_aliases.get(&alias)
            && existing != &toolset
        {
            warn!(
                target: "tools.registry",
                "Toolset alias collision: '{alias}' ({existing}) overwritten by {toolset}"
            );
        }
        inner.toolset_aliases.insert(alias, toolset);
        inner.generation += 1;
    }

    /// Records a chat platform that a plugin brought. Its bundle `hermes-<name>` then resolves.
    pub fn register_platform(&self, name: impl Into<String>) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .platforms
            .insert(name.into());
    }

    /// True when a plugin brought the chat platform `name`.
    #[must_use]
    pub fn is_platform_registered(&self, name: &str) -> bool {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .platforms
            .contains(name)
    }

    /// Returns a snapshot of all registered toolset aliases, in the order of registration.
    #[must_use]
    pub fn get_registered_toolset_aliases(&self) -> IndexMap<String, String> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .toolset_aliases
            .clone()
    }

    /// Resolves a toolset alias to its canonical target name, if registered.
    #[must_use]
    pub fn get_toolset_alias_target(&self, alias: &str) -> Option<String> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .toolset_aliases
            .get(alias)
            .cloned()
    }

    /// Returns a cloned [`ToolEntry`] by name.
    #[must_use]
    pub fn get_entry(&self, name: &str) -> Option<ToolEntry> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .get(name)
            .cloned()
    }

    /// Returns all registered entries in insertion order.
    #[must_use]
    pub fn get_all_entries(&self) -> Vec<ToolEntry> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .values()
            .cloned()
            .collect()
    }

    /// Returns sorted names of all registered tools.
    #[must_use]
    pub fn get_all_tool_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    /// Returns sorted names of all toolsets with registered tools.
    #[must_use]
    pub fn get_registered_toolset_names(&self) -> Vec<String> {
        let mut names: HashSet<String> = self
            .inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .values()
            .map(|e| e.toolset.clone())
            .collect();
        let mut out: Vec<String> = names.drain().collect();
        out.sort();
        out
    }

    /// Returns sorted tool names registered under `toolset`.
    #[must_use]
    pub fn get_tool_names_for_toolset(&self, toolset: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .values()
            .filter(|e| e.toolset == toolset)
            .map(|e| e.name.clone())
            .collect();
        out.sort();
        out
    }

    /// Returns `{tool_name: toolset}` for all registered tools.
    #[must_use]
    pub fn get_tool_to_toolset_map(&self) -> HashMap<String, String> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .values()
            .map(|e| (e.name.clone(), e.toolset.clone()))
            .collect()
    }

    /// Raw schema JSON for `name`, bypassing `check_fn` filtering.
    #[must_use]
    pub fn get_schema(&self, name: &str) -> Option<Value> {
        self.get_entry(name).map(|e| e.schema)
    }

    /// Toolset name for `name`, if registered.
    #[must_use]
    pub fn get_toolset_for_tool(&self, name: &str) -> Option<String> {
        self.get_entry(name).map(|e| e.toolset)
    }

    /// Emoji for `name`, or `default` (`"⚡"` in Hermes) when unset.
    #[must_use]
    pub fn get_emoji(&self, name: &str, default: &str) -> String {
        self.get_entry(name)
            .filter(|e| !e.emoji.is_empty())
            .map_or_else(|| default.to_owned(), |e| e.emoji)
    }

    /// Per-tool max result size in chars, or `default` when undeclared.
    #[must_use]
    pub fn get_max_result_size(&self, name: &str, default: f64) -> f64 {
        self.get_entry(name)
            .and_then(|e| e.max_result_size_chars)
            .unwrap_or(default)
    }

    /// Per-call deadline floor declared by `name` for `args`, in seconds, or `None`.
    #[must_use]
    pub fn get_deadline_floor(&self, name: &str, args: &Value) -> Option<f64> {
        let declare = self.get_entry(name)?.deadline_floor?;
        let empty = Value::Object(Map::new());
        let val = declare(if args.is_object() { args } else { &empty })?;
        if val > 0.0 && val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    /// Evaluates `entry.check_fn` with TTL, grace window, and bounded probe timeout.
    /// Returns `(available, Option<earliest_expiry>)`.
    fn eval_check_fn(&self, entry: &ToolEntry, memo: &mut PassMemo) -> (bool, Option<Instant>) {
        let Some(check_fn) = &entry.check_fn else {
            return (true, None);
        };
        let key = CheckFnKey(Arc::clone(check_fn));
        if let Some(verdict) = memo.get(&key) {
            return *verdict;
        }
        let verdict = if entry.no_cache_check {
            (self.eval_check_fn_uncached(&entry.name, &key), None)
        } else {
            self.eval_check_fn_cached(&entry.name, &key)
        };
        memo.insert(key, verdict);
        verdict
    }

    fn call_check_fn(&self, key: &CheckFnKey, shared: bool) -> Result<bool, ProbeFailure> {
        let timeout = self
            .check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .probe_timeout;
        self.probes.call(key, shared, timeout)
    }

    /// `label` names the check in the log. Hermes logs the name of the function. A closure has none, so it is the tool
    /// whose check ran.
    fn eval_check_fn_uncached(&self, label: &str, key: &CheckFnKey) -> bool {
        match self.call_check_fn(key, false) {
            Ok(value) => value,
            Err(ProbeFailure::TimedOut(outcome)) => {
                warn!(
                    target: "tools.registry",
                    "check_fn {label} {outcome}; dependent tools will be unavailable this turn"
                );
                false
            }
            Err(ProbeFailure::Raised(error)) => {
                warn!(
                    target: "tools.registry",
                    "check_fn {label} raised; dependent tools will be unavailable this turn\n{error}"
                );
                false
            }
        }
    }

    fn eval_check_fn_cached(&self, label: &str, key: &CheckFnKey) -> (bool, Option<Instant>) {
        let now = self.now();
        {
            let mut state = self
                .check_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            state.prune(now);
            if let Some(&(stamp, value)) = state.cache.get(key) {
                return (value, Some(stamp + state.ttl));
            }
        }

        // The outcome, the lines after it, and whether the check itself is at fault. A plain False is the usual state
        // of an optional tool that is not set up.
        let failure = match self.call_check_fn(key, true) {
            Ok(true) => None,
            Ok(false) => Some(("returned False".to_owned(), String::new(), false)),
            Err(ProbeFailure::TimedOut(outcome)) => Some((outcome, String::new(), true)),
            Err(ProbeFailure::Raised(error)) => {
                Some(("raised".to_owned(), format!("\n{error}"), true))
            }
        };
        let core_dropped = if failure.is_some() {
            self.core_tools_gated_by(key)
        } else {
            Vec::new()
        };
        // At the end of the probe: one that timed out has used its time, and a window from its start would be over
        // when it returns, so every read would probe again.
        let now = self.now();

        let mut state = self
            .check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.prune(now);
        let Some((outcome, trace, is_at_fault)) = failure else {
            state.last_good.insert(key.clone(), now);
            state.ever_good.insert(key.clone());
            state.cache.insert(key.clone(), (now, true));
            return (true, Some(now + state.ttl));
        };

        if let Some(&last_good) = state.last_good.get(key)
            && now.saturating_duration_since(last_good) < state.failure_grace
        {
            warn!(
                target: "tools.registry",
                "check_fn {label} failed ({outcome}) within {:.0}s of last success; treating as transient and \
                 keeping tool(s) available",
                state.failure_grace.as_secs_f64()
            );
            let expiry = (now + state.grace_reuse).min(last_good + state.failure_grace);
            return (true, Some(expiry));
        }

        if !core_dropped.is_empty()
            && state.ever_good.contains(key)
            && state.core_drop_warned.insert(key.clone())
        {
            warn!(
                target: "tools.registry",
                "check_fn {label} {outcome}; previously available core tool(s) {} dropped (non-deferrable, so not \
                 searchable either); dependent tools will be unavailable this turn{trace}",
                core_dropped.join(", ")
            );
        } else if is_at_fault {
            warn!(
                target: "tools.registry",
                "check_fn {label} {outcome}; dependent tools will be unavailable this turn{trace}"
            );
        } else {
            info!(
                target: "tools.registry",
                "check_fn {label} {outcome}; dependent tools will be unavailable this turn"
            );
        }
        state.cache.insert(key.clone(), (now, false));
        (false, Some(now + state.ttl))
    }

    /// The cached verdict of `check_fn` while it is valid. It never runs the check, for displays that must not wait.
    #[must_use]
    pub fn get_cached_check_fn_result(&self, check_fn: &CheckFn) -> Option<bool> {
        let now = self.now();
        let state = self
            .check_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let &(stamp, value) = state.cache.get(&CheckFnKey(Arc::clone(check_fn)))?;
        (now.saturating_duration_since(stamp) < state.ttl).then_some(value)
    }

    fn core_tools_gated_by(&self, key: &CheckFnKey) -> Vec<String> {
        let inner = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        let mut names: Vec<String> = inner
            .tools
            .values()
            .filter(|entry| {
                inner.core_tool_names.contains(&entry.name)
                    && entry
                        .check_fn
                        .as_ref()
                        .is_some_and(|check| CheckFnKey(Arc::clone(check)) == *key)
            })
            .map(|entry| entry.name.clone())
            .collect();
        names.sort();
        names
    }

    /// Returns `OpenAI` chat-completions tool definitions for requested `tool_names` passing `check_fn`.
    /// Also returns the earliest verdict expiry instant across consulted cached probes.
    #[must_use]
    pub fn get_definitions_with_expiry<S: BuildHasher>(
        &self,
        tool_names: &HashSet<String, S>,
        quiet: bool,
    ) -> (Vec<Value>, Option<Instant>) {
        let entries: HashMap<String, ToolEntry> = self
            .get_all_entries()
            .into_iter()
            .map(|e| (e.name.clone(), e))
            .collect();
        let mut sorted_names: Vec<&String> = tool_names.iter().collect();
        sorted_names.sort();

        let mut pass_memo = PassMemo::new();
        let mut earliest_expiry: Option<Instant> = None;
        let mut result = Vec::new();
        for name in sorted_names {
            let Some(entry) = entries.get(name) else {
                continue;
            };
            let (ok, expiry) = self.eval_check_fn(entry, &mut pass_memo);
            if let Some(exp) = expiry {
                earliest_expiry = Some(earliest_expiry.map_or(exp, |cur| cur.min(exp)));
            }
            if !ok {
                if !quiet {
                    debug!(target: "tools.registry", "Tool {name} unavailable (check failed)");
                }
                continue;
            }
            result.push(Self::build_definition(entry));
        }
        (result, earliest_expiry)
    }

    /// Returns `OpenAI` chat-completions format tool definitions for requested `tool_names`
    /// whose `check_fn` passes (sorted by tool name).
    #[must_use]
    pub fn get_definitions<S: BuildHasher>(
        &self,
        tool_names: &HashSet<String, S>,
        quiet: bool,
    ) -> Vec<Value> {
        self.get_definitions_with_expiry(tool_names, quiet).0
    }

    /// Returns the `OpenAI` definition for `name` (with dynamic overrides applied), bypassing `check_fn`.
    #[must_use]
    pub fn definition_for(&self, name: &str) -> Option<Value> {
        self.get_entry(name).map(|e| Self::build_definition(&e))
    }

    fn build_definition(entry: &ToolEntry) -> Value {
        let mut schema_with_name = entry.schema.as_object().cloned().unwrap_or_default();
        schema_with_name.insert("name".to_owned(), Value::String(entry.name.clone()));
        if let Some(ref overrides_fn) = entry.dynamic_schema_overrides {
            match (overrides_fn)() {
                Ok(overrides) => {
                    for (k, v) in overrides {
                        schema_with_name.insert(k, v);
                    }
                }
                Err(err) => {
                    warn!(
                        target: "tools.registry",
                        "dynamic_schema_overrides for tool {} raised {err}; using static schema",
                        entry.name
                    );
                }
            }
        }
        let mut def = Map::new();
        def.insert("type".to_owned(), Value::String("function".to_owned()));
        def.insert("function".to_owned(), Value::Object(schema_with_name));
        Value::Object(def)
    }

    /// True when at least one tool in `toolset` passes its `check_fn`.
    #[must_use]
    pub fn is_toolset_available(&self, toolset: &str) -> bool {
        let entries = self.get_all_entries();
        let members: Vec<&ToolEntry> = entries.iter().filter(|e| e.toolset == toolset).collect();
        self.has_exposable_tool(&members)
    }

    /// Asks as [`Self::get_definitions`] does, so that a toolset counts as available when the model gets one of its
    /// tools. The first check of a mixed toolset does not decide for the others.
    fn has_exposable_tool(&self, members: &[&ToolEntry]) -> bool {
        let mut memo = PassMemo::new();
        members
            .iter()
            .any(|entry| self.eval_check_fn(entry, &mut memo).0)
    }

    /// Returns `{toolset: available}` sorted by toolset name.
    #[must_use]
    pub fn check_toolset_requirements(&self) -> IndexMap<String, bool> {
        let entries = self.get_all_entries();
        let mut groups = by_toolset(&entries);
        groups.sort_keys();
        groups
            .into_iter()
            .map(|(toolset, members)| (toolset.to_owned(), self.has_exposable_tool(&members)))
            .collect()
    }

    /// Returns toolset availability metadata for UI/CLI display.
    #[must_use]
    pub fn get_available_toolsets(&self) -> IndexMap<String, ToolsetAvailability> {
        by_toolset(&self.get_all_entries())
            .into_iter()
            .map(|(toolset, members)| {
                let availability = ToolsetAvailability {
                    available: self.has_exposable_tool(&members),
                    tools: names_of(&members),
                    description: String::new(),
                    requirements: unique_env(&members),
                };
                (toolset.to_owned(), availability)
            })
            .collect()
    }

    /// Returns what each toolset needs before it can work, without a check of whether it does.
    #[must_use]
    pub fn get_toolset_requirements(&self) -> IndexMap<String, ToolsetRequirements> {
        by_toolset(&self.get_all_entries())
            .into_iter()
            .map(|(toolset, members)| {
                let requirements = ToolsetRequirements {
                    name: toolset.to_owned(),
                    env_vars: unique_env(&members),
                    check_fn: members.iter().rev().find_map(|e| e.check_fn.clone()),
                    tools: names_of(&members),
                };
                (toolset.to_owned(), requirements)
            })
            .collect()
    }

    /// Returns `(available_toolsets, unavailable_info)`.
    #[must_use]
    pub fn check_tool_availability(&self) -> (Vec<String>, Vec<UnavailableToolsetInfo>) {
        let entries = self.get_all_entries();
        let mut groups = by_toolset(&entries);
        groups.sort_keys();
        let mut available = Vec::new();
        let mut unavailable = Vec::new();
        for (toolset, members) in groups {
            if self.has_exposable_tool(&members) {
                available.push(toolset.to_owned());
            } else {
                unavailable.push(UnavailableToolsetInfo {
                    name: toolset.to_owned(),
                    env_vars: members.first().map_or_default(|e| e.requires_env.clone()),
                    tools: names_of(&members),
                });
            }
        }
        (available, unavailable)
    }

    /// Dispatches a tool call by name with argument checks, handler invocation, error bounding,
    /// error sanitization, and unknown-argument warning annotation.
    pub async fn dispatch(&self, name: &str, args: Value, ctx: &ToolContext) -> ToolOutput {
        let Some(entry) = self.get_entry(name) else {
            return ToolOutput::Text(tool_error(&format!("Unknown tool: {name}")));
        };
        let check = check_tool_args(Some(&entry), &args);
        if let Some(refusal) = check.refusal {
            return ToolOutput::Text(refusal);
        }
        let answer = entry.handler.execute(args, ctx).await;
        let failed = answer.is_err();
        let answer = answer_of_handler(name, answer);
        if failed || check.unknown.is_empty() {
            answer
        } else {
            flag_unknown_args(answer, &entry.name, &check.unknown, &check.valid)
        }
    }
}

/// What the model gets from a tool: its result with a limit for the error in it, or its failure as JSON.
pub(crate) fn answer_of_handler(name: &str, answer: Result<ToolOutput, ToolError>) -> ToolOutput {
    match answer {
        Ok(ToolOutput::Text(text)) => ToolOutput::Text(bound_json_error_result(&text)),
        Ok(output @ ToolOutput::Multimodal { .. }) => output,
        Err(ToolError::NotStarted(message)) => {
            info!(target: "tools.registry", "Tool {name} not started: {message}");
            ToolOutput::Text(tool_error(&message))
        }
        Err(ToolError::Execution {
            error_type,
            message,
        }) => {
            error!(target: "tools.registry", "Tool {name} dispatch error: {}", bound_error_text(&message));
            let raw = format!("Tool execution failed: {error_type}: {message}");
            ToolOutput::Text(tool_error(&sanitize_tool_error(&raw)))
        }
    }
}

/// The entries of each toolset, in the order in which the toolsets first appear.
fn by_toolset(entries: &[ToolEntry]) -> IndexMap<&str, Vec<&ToolEntry>> {
    let mut groups: IndexMap<&str, Vec<&ToolEntry>> = IndexMap::new();
    for entry in entries {
        groups
            .entry(entry.toolset.as_str())
            .or_default()
            .push(entry);
    }
    groups
}

fn names_of(members: &[&ToolEntry]) -> Vec<String> {
    members.iter().map(|entry| entry.name.clone()).collect()
}

fn unique_env(members: &[&ToolEntry]) -> Vec<String> {
    let names: IndexSet<&String> = members.iter().flat_map(|e| &e.requires_env).collect();
    names.into_iter().cloned().collect()
}
