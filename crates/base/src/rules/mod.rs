//! The functions of Hermes that Rust has.
//!
//! The gateway of Hermes has many rules: who may write, what a command does, how an answer gets to a chat app. The
//! port replaces them function by function, and the whole works all the time. `rules.py` gives each function of
//! the pieces a new body that asks Rust, in the running gateway and in the original tests of Hermes.
//!
//! An entry of the list only changes the format of the values. The work is in a normal Rust function next to it, so
//! that other Rust code can call it too.

pub mod channel;
mod halves;
pub mod live;
pub mod log;
pub mod macros;
mod objects;
pub mod often;
pub mod values;

use std::{
    any::Any,
    collections::HashMap,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use futures_util::{FutureExt, future::BoxFuture};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json, value::RawValue};
use tokio::{sync::oneshot, task::AbortHandle};
use tokio_util::sync::CancellationToken;

use super::python::{repr, str_of};
use often::OFTEN;
use values::Object;

/// The Python code that asks Rust: the names of the modules and their text. The second one needs the first one.
pub const PYTHON: [(&str, &str); 2] = [
    ("ferrmes_wire", include_str!("wire.py")),
    ("ferrmes_rules", include_str!("rules.py")),
];

/// A function of Hermes that Rust has.
#[derive(Clone, Copy)]
pub struct Rule {
    /// The module and the function, such as `gateway.pairing:PairingStore.list_pending`.
    pub name: &'static str,
    /// What the function reads besides its parameters: `config.extra` is `self.config.extra`, `.event.internal` is a
    /// field of the parameter `event`, `:LIMIT` is a name of its module, `time:time` is a name of another module, and
    /// `time:time()` is the value of that call. `$env:PORT` is a variable of the environment.
    /// `.message.entities[type,user.id]` is a list with these fields of each entity. So a test of Hermes can still
    /// replace these things.
    needs: &'static [&'static str],
    work: Work,
    /// Whether the function does something more when Python cancels it, see [`Rule::with_end`].
    has_end: bool,
    /// Whether nothing else runs in Python between two calls of the function, see [`Rule::in_step`].
    in_step: bool,
    /// Whether the function does the work of all functions that the original calls, see [`Rule::alone`].
    is_alone: bool,
    /// The parameters that stay in Python, see [`Rule::keeps`].
    kept: &'static [&'static str],
}

/// `None` means that Rust cannot do it for these arguments. Then Python does it.
#[derive(Clone, Copy)]
enum Work {
    Plain(fn(&Call) -> Option<Answer>),
    Flow(fn(Call) -> BoxFuture<'static, Option<Answer>>),
}

/// These functions under other names, in the same order. A class that a function makes has two names: the one of its
/// module, and the one with the function in it.
pub const fn called<const N: usize>(rules: &[Rule], names: [&'static str; N]) -> [Rule; N] {
    assert!(rules.len() == N, "each function needs a name");
    let mut all = [rules[0]; N];
    let mut place = 0;
    while place < N {
        all[place] = rules[place];
        all[place].name = names[place];
        place += 1;
    }
    all
}

impl Rule {
    /// A function that needs nothing from Python while it works. It can read and write files.
    pub const fn plain(
        name: &'static str,
        needs: &'static [&'static str],
        work: fn(&Call) -> Option<Answer>,
    ) -> Self {
        Self {
            name,
            needs,
            work: Work::Plain(work),
            has_end: false,
            in_step: false,
            is_alone: false,
            kept: &[],
        }
    }

    /// A function that waits for something, or that calls Python with [`Call::python`].
    pub const fn flow(
        name: &'static str,
        needs: &'static [&'static str],
        work: fn(Call) -> BoxFuture<'static, Option<Answer>>,
    ) -> Self {
        Self {
            name,
            needs,
            work: Work::Flow(work),
            has_end: false,
            in_step: false,
            is_alone: false,
            kept: &[],
        }
    }

    /// The function goes on when Python cancels it, for example to send a last edit. It must wait for
    /// [`Call::cancelled`] at the same time as for its work. A second cancel ends it at once.
    pub const fn with_end(mut self) -> Self {
        self.has_end = true;
        self
    }

    /// An `async` function that works in step with the event loop of Python. Other code runs there only while the
    /// function waits for an `async` function, as it does in the Python code. So a change that takes more than one
    /// call stays whole. It must not wait for anything outside of Python, and it calls one function at a time.
    ///
    /// A cancel is an error of the call that waits, see [`HermesError::is_cancel`].
    pub const fn in_step(mut self) -> Self {
        self.in_step = true;
        self
    }

    /// These arguments stay in Python as [`values::Object`], also a list or a dictionary. So a long conversation does
    /// not travel to a function that reads only a part of it with [`live::Live`].
    pub const fn keeps(mut self, kept: &'static [&'static str]) -> Self {
        self.kept = kept;
        self
    }

    /// The function does not call the Python functions that the original calls, because Rust has its own ones. When a
    /// test of Hermes puts another function in the place of one of them, the test kit runs the original code.
    pub const fn alone(mut self) -> Self {
        self.is_alone = true;
        self
    }
}

/// What a function returns or raises, and what it changes.
#[derive(Debug)]
pub struct Answer {
    result: Result<Value, HermesError>,
    changes: Map<String, Value>,
}

impl Answer {
    pub fn result(result: Result<impl Into<Value>, HermesError>) -> Self {
        Self {
            result: result.map(Into::into),
            changes: Map::new(),
        }
    }

    pub fn raises(error: HermesError) -> Self {
        Self::result(Err::<Value, _>(error))
    }

    /// Gives an object of Python a new value. `self.count` is a field, and `event` is the content of the
    /// dictionary or of the list with this name.
    pub fn changes(mut self, what: &str, value: impl Into<Value>) -> Self {
        self.changes.insert(what.to_owned(), value.into());
        self
    }

    /// What the function returns or raises, for a caller in Rust.
    pub fn into_result(self) -> Result<Value, HermesError> {
        self.result
    }

    /// Returns a value from `values.rs`. `Object::argument` is the same object that the function got.
    pub fn of(value: &impl Serialize) -> Option<Self> {
        serde_json::to_value(value).ok().map(Self::from)
    }
}

impl<T: Into<Value>> From<T> for Answer {
    fn from(value: T) -> Self {
        Self::result(Ok(value))
    }
}

/// The errors of Python and of Hermes that are a `BaseException` and no `Exception`.
const BASE_EXCEPTIONS: [&str; 11] = [
    "CancelledError",
    "GeneratorExit",
    "KeyboardInterrupt",
    "SystemExit",
    "AuxiliaryExplicitCancellation",
    "ConfigBackendUnavailable",
    "DashboardAuthRefusal",
    "ManagedWorkerHandedOff",
    "RelaunchExit",
    "_BatchAbandoned",
    "_SetupControlFlow",
];

/// An error of Python.
#[derive(Clone, Debug, Deserialize, Serialize, thiserror::Error)]
#[error("{}: {:?}", .0.class, .0.args)]
#[serde(transparent)]
pub struct HermesError(Box<ErrorParts>);

#[derive(Clone, Debug, Deserialize, Serialize)]
struct ErrorParts {
    /// The module and the class, such as `builtins:OSError`.
    #[serde(rename = "$")]
    class: String,
    args: Vec<Value>,
    #[serde(default)]
    attrs: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cause: Option<Value>,
    /// `str(error)`, when the class has its own way to make it.
    #[serde(default, skip_serializing)]
    text: Option<String>,
    /// The error object of Python. An error that Rust makes has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    object: Option<Value>,
}

impl HermesError {
    pub fn new(class: &str, text: impl Into<Value>) -> Self {
        Self(Box::new(ErrorParts {
            class: class.to_owned(),
            args: vec![text.into()],
            attrs: Map::new(),
            cause: None,
            text: None,
            object: None,
        }))
    }

    /// An error object that Python made.
    pub fn made(class: &str, object: &live::Live<'_>) -> Self {
        let mut error = Self::new(class, Value::Null);
        error.0.object = serde_json::to_value(object).ok();
        error
    }

    /// Gives the error object a field.
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.0.object = None;
        self.0.attrs.insert(name.to_owned(), value.into());
        self
    }

    /// Whether it is this class, such as `builtins:TypeError`. A class that comes from it is another one.
    pub fn is(&self, class: &str) -> bool {
        self.0.class == class
    }

    /// Whether it ends the work of Python, so that `except Exception` does not take it.
    pub fn is_cancel(&self) -> bool {
        BASE_EXCEPTIONS.contains(&self.class_name())
    }

    /// The error that this one comes from, as with `raise ... from error`.
    pub fn because(mut self, error: &Self) -> Self {
        self.0.cause = serde_json::to_value(error).ok();
        self
    }

    /// The module and the class, such as `builtins:TypeError`.
    pub fn class(&self) -> &str {
        &self.0.class
    }

    /// The name of the class without its module.
    pub fn class_name(&self) -> &str {
        let (_, name) = self.0.class.rsplit_once([':', '.']).unwrap_or_default();
        name
    }

    /// A field of the error object.
    pub fn field(&self, name: &str) -> &Value {
        self.0.attrs.get(name).unwrap_or(&Value::Null)
    }

    /// Whether the error object has this field.
    pub fn has(&self, field: &str) -> bool {
        self.0.attrs.contains_key(field)
    }

    /// One of the values that the error was made with.
    pub fn arg(&self, index: usize) -> Option<&Value> {
        self.0.args.get(index)
    }

    /// `str(error)` of Python.
    pub fn text(&self) -> String {
        if let Some(text) = &self.0.text {
            return text.clone();
        }
        let (number, text) = (self.field("errno"), self.field("strerror"));
        if self.0.class.starts_with("builtins:") && !number.is_null() && !text.is_null() {
            let file = self.0.attrs.get("filename").map(|file| match file {
                Value::Object(path) => repr(&path.get("$path").cloned().unwrap_or_default()),
                file => repr(file),
            });
            let file = file.map_or_default(|file| format!(": {file}"));
            return format!("[Errno {}] {}{file}", str_of(number), str_of(text));
        }
        match self.0.args.as_slice() {
            [] => String::new(),
            [value] => str_of(value),
            args => {
                let args: Vec<_> = args.iter().map(repr).collect();
                format!("({})", args.join(", "))
            }
        }
    }

    /// The error of Python for a file or a connection, with its number.
    pub fn os(error: &io::Error) -> Self {
        let class = match error.kind() {
            io::ErrorKind::NotFound => "builtins:FileNotFoundError",
            io::ErrorKind::PermissionDenied => "builtins:PermissionError",
            io::ErrorKind::AlreadyExists => "builtins:FileExistsError",
            io::ErrorKind::IsADirectory => "builtins:IsADirectoryError",
            io::ErrorKind::NotADirectory => "builtins:NotADirectoryError",
            io::ErrorKind::TimedOut => "builtins:TimeoutError",
            _ => "builtins:OSError",
        };
        let text = error.to_string();
        let Some(number) = error.raw_os_error() else {
            return Self::new(class, text);
        };
        let text = text.split(" (os error").next().unwrap_or_default();
        let mut parts = Self::new(class, number).0;
        parts.args.push(text.into());
        parts.attrs = Map::from_iter([
            ("errno".to_owned(), number.into()),
            ("strerror".to_owned(), text.into()),
        ]);
        Self(parts)
    }
}

/// The things of [`Rule::needs`], as JSON.
pub type Needs = HashMap<String, Box<RawValue>>;

/// What a function gets for one of its calls, and the needs that changed.
pub type Reply = (Result<Box<RawValue>, HermesError>, Needs);

/// Answers the calls of one function in place of the Python program: the store of `ferrmes-objects`.
pub trait Host: Send + Sync {
    /// `message` has the form that `rules.py` describes, with `call`, `on`, `do`, `args` and so on.
    fn ask(self: Arc<Self>, message: Value) -> BoxFuture<'static, Reply>;
}

/// One call of a function.
pub struct Call {
    id: u64,
    args: HashMap<String, Box<RawValue>>,
    needs: Needs,
    /// The names in [`Rule::needs`].
    known: &'static [&'static str],
    rules: Arc<Rules>,
    cancelled: CancellationToken,
    /// What does the work of Python, when no Python program does it.
    host: Option<Arc<dyn Host>>,
    /// Whether the function asked for a parameter that only Python can hold, see [`halves`].
    is_for_python: AtomicBool,
}

impl Call {
    /// A parameter. `None` means that it has another type.
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let value = self.args.get(name)?;
        let read = serde_json::from_str(value.get()).ok();
        if read.is_none() {
            tracing::debug!(name, "this argument has another type");
            if halves::has_one(value) {
                self.is_for_python.store(true, Ordering::Relaxed);
            }
        }
        read
    }

    /// The number of the call. A call that starts later has a larger number.
    pub const fn number(&self) -> u64 {
        self.id
    }

    /// Does the work of a [`Rule::plain`]. It changes nothing in Python, so Python can still do all of it.
    fn answer(&self, work: fn(&Self) -> Option<Answer>) -> Option<Answer> {
        work(self).filter(|_| !self.is_for_python.load(Ordering::Relaxed))
    }

    /// For a function that `Live::callback` made: what Python gave it besides these names, as with `**values`. In a
    /// function of Hermes, `get("values")` has all of them.
    pub fn others(&self, names: &[&str]) -> Map<String, Value> {
        let others = self.args.iter();
        others
            .filter(|(name, _)| !name.starts_with('$') && !names.contains(&name.as_str()))
            .filter_map(|(name, value)| {
                Some((name.clone(), serde_json::from_str(value.get()).ok()?))
            })
            .collect()
    }

    /// Something that the function reads besides its parameters. `None` means that it has another type, or that
    /// Python does not have it.
    pub fn need<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.check(name);
        let Some(value) = self.needs.get(name) else {
            tracing::debug!(name, "Python does not have this");
            return None;
        };
        let read = serde_json::from_str(value.get());
        read.inspect_err(|error| tracing::debug!(name, %error, "this has another type"))
            .ok()
    }

    /// A need that the rule does not list looks like one that Python does not have, so a test must find it.
    fn check(&self, name: &str) {
        let is_known = self.known.contains(&name);
        debug_assert!(is_known, "the rule does not list {name}");
    }

    /// The same for something that Python does not always have. Then it is `None`, as in `getattr(object, name, None)`.
    /// An error means that it has another type.
    pub fn maybe<T: DeserializeOwned>(&self, name: &str) -> serde_json::Result<Option<T>> {
        self.check(name);
        let value = self.needs.get(name);
        value
            .map(|value| serde_json::from_str(value.get()))
            .transpose()
    }

    /// A field of an object, or a field of a field such as `config.extra`. `None` means that there is no such field.
    pub async fn field<T: DeserializeOwned>(
        &self,
        of: &Object,
        name: &str,
    ) -> Result<Option<T>, HermesError> {
        match self.ask(name, json!({"on": of, "do": name})).await.0 {
            Err(error) if error.is("builtins:AttributeError") => Ok(None),
            value => value,
        }
    }

    /// Calls a method of an object, or with an empty name the object itself. It waits for an `async` function.
    /// `args` is a list, and `named` is an object with the arguments that have a name.
    pub async fn python<T: DeserializeOwned>(
        &self,
        on: &Object,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T, HermesError> {
        let message = json!({"on": on, "do": method, "args": args, "named": named});
        self.ask(method, message).await.0
    }

    /// Calls a function of the needs, such as `:_sync_allowlist_add`.
    pub async fn function<T: DeserializeOwned>(
        &self,
        need: &str,
        args: Value,
    ) -> Result<T, HermesError> {
        self.python(&Object::need(need), "", args, json!({})).await
    }

    /// The same as [`Self::python`]. Before the call, Python gets the new values of `set`, as with
    /// [`Answer::changes`]. After it, Rust gets each thing of the needs that changed.
    pub async fn python_with<T: DeserializeOwned>(
        &self,
        set: Map<String, Value>,
        on: &Object,
        method: &str,
        args: Value,
        named: Value,
    ) -> (Result<T, HermesError>, Needs) {
        let message = json!({"on": on, "do": method, "args": args, "named": named, "set": set});
        self.ask(method, message).await
    }

    /// Gives a value to the caller, as `yield value` does, and waits until the caller goes on. The function is a
    /// generator of Python, or a scope that `contextlib.contextmanager` makes. An error is one that the caller throws
    /// into it, such as the error that ends a scope, or `GeneratorExit` when the caller stops early. The result is what
    /// the caller sends, mostly `None`.
    pub async fn give<T: DeserializeOwned>(&self, value: impl Serialize) -> Result<T, HermesError> {
        let value = serde_json::to_value(value)
            .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
        self.ask("yield", json!({"yield": value})).await.0
    }

    /// Gives each of the values to the caller, one after the other.
    pub async fn give_all(
        &self,
        values: impl IntoIterator<Item = impl Serialize>,
    ) -> Result<(), HermesError> {
        for value in values {
            self.give::<Value>(value).await?;
        }
        Ok(())
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        message: Value,
    ) -> (Result<T, HermesError>, Needs) {
        self.ask_as(next_number(), method, message).await
    }

    async fn ask_as<T: DeserializeOwned>(
        &self,
        number: u64,
        method: &str,
        message: Value,
    ) -> (Result<T, HermesError>, Needs) {
        let (answer, needs) = self.asked(number, message).await;
        (answer.and_then(|answer| read(method, &answer)), needs)
    }

    async fn asked(&self, number: u64, mut message: Value) -> Reply {
        if let Some(host) = &self.host {
            message["call"] = number.into();
            log::add(&mut message, &log::take());
            return Arc::clone(host).ask(message).await;
        }
        let (reply, answer) = oneshot::channel();
        lock(&self.rules.waiting).insert(number, reply);
        message["id"] = self.id.into();
        message["call"] = number.into();
        log::add(&mut message, &log::take());
        let waiting = Waiting { call: self, number };
        (self.rules.send)(&message);
        let answer = answer.await;
        drop(waiting);
        if let Ok(PythonAnswer { result, needs }) = answer {
            return (result, needs);
        }
        let error = HermesError::new("builtins:RuntimeError", "the program of the agent ended");
        (Err(error), Needs::new())
    }

    /// Waits until Python cancels the call. Only a [`Rule::with_end`] can use it.
    pub async fn cancelled(&self) {
        self.cancelled.cancelled().await;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.is_cancelled()
    }
}

/// Reads the answer of Python to a call of `method`.
fn read<T: DeserializeOwned>(method: &str, answer: &RawValue) -> Result<T, HermesError> {
    // A step that wants no value takes each one. A test double gives an object where Hermes gives nothing.
    let answer = if size_of::<T>() == 0 {
        "null"
    } else {
        answer.get()
    };
    halves::read(answer).map_err(|error| {
        let text = format!("{method} gave another kind of value: {error}");
        HermesError::new("builtins:RuntimeError", text)
    })
}

fn next_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A call of a Python function that has no answer yet. Python cancels it when Rust does not wait any more.
struct Waiting<'a> {
    call: &'a Call,
    number: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let Self { call, number } = self;
        if lock(&call.rules.waiting).remove(number).is_some() {
            (call.rules.send)(&json!({"id": call.id, "stop": number}));
        }
    }
}

struct PythonAnswer {
    result: Result<Box<RawValue>, HermesError>,
    needs: Needs,
}

/// The rules for one Python program.
pub struct Rules {
    table: Arc<HashMap<&'static str, &'static Rule>>,
    pub send: Box<dyn Fn(&Value) + Send + Sync>,
    waiting: Mutex<HashMap<u64, oneshot::Sender<PythonAnswer>>>,
    running: Mutex<HashMap<u64, Running>>,
    /// Whether the thread that receives the messages has no other work, see [`channel`].
    has_a_thread: bool,
}

/// Which functions Python gives to Rust.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Which {
    All,
    /// Without the ones that would make the gateway slower, see [`often`].
    Useful,
}

struct Running {
    work: AbortHandle,
    cancelled: CancellationToken,
}

/// A message from Python. `name` starts a call, `cancel` ends one, and `result` is the answer of a Python function.
#[derive(Deserialize)]
struct Message {
    id: u64,
    name: Option<String>,
    #[serde(default)]
    args: HashMap<String, Box<RawValue>>,
    #[serde(default)]
    needs: Needs,
    #[serde(default)]
    cancel: bool,
    result: Option<u64>,
    ok: Option<Box<RawValue>>,
    error: Option<HermesError>,
}

/// What a function of Rust did, for the store.
pub struct Done {
    /// The value or the error. `None` means that Rust does not have the function for these arguments.
    pub answer: Option<Result<Value, HermesError>>,
    /// The new values of [`Answer::changes`].
    pub changes: Map<String, Value>,
    /// The lines for the log: the method of the logger, and the text.
    pub log: Vec<(&'static str, String)>,
}

impl Rule {
    pub const fn needs(&self) -> &'static [&'static str] {
        self.needs
    }

    pub const fn kept(&self) -> &'static [&'static str] {
        self.kept
    }

    pub const fn is_in_step(&self) -> bool {
        self.in_step
    }

    pub const fn has_end(&self) -> bool {
        self.has_end
    }

    /// Runs the function without a Python program. `host` answers its calls.
    pub async fn run(
        &'static self,
        args: HashMap<String, Box<RawValue>>,
        needs: Needs,
        host: Arc<dyn Host>,
        cancelled: CancellationToken,
    ) -> Done {
        static NOBODY: LazyLock<Arc<Rules>> = LazyLock::new(|| Rules::new([], |_| {}));
        let call = Call {
            id: next_number(),
            args,
            needs,
            known: self.needs,
            rules: Arc::clone(&NOBODY),
            cancelled,
            host: Some(host),
            is_for_python: AtomicBool::new(false),
        };
        let (answer, log) = match &self.work {
            Work::Plain(work) => log::collect(|| caught(|| call.answer(*work))),
            Work::Flow(work) => {
                let work = AssertUnwindSafe(work(call)).catch_unwind();
                let (answer, log) = log::collect_async(work).await;
                (answer.map_err(broken), log)
            }
        };
        let answer = answer.unwrap_or_else(|error| Some(Answer::raises(error)));
        let Some(Answer { result, changes }) = answer else {
            return Done {
                answer: None,
                changes: Map::new(),
                log,
            };
        };
        Done {
            answer: Some(result),
            changes,
            log,
        }
    }
}

impl Rules {
    /// `send` takes the messages for Python.
    pub fn new(
        rules: impl IntoIterator<Item = &'static Rule>,
        send: impl Fn(&Value) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            table: rules
                .into_iter()
                .map(|rule| (rule.name, rule))
                .collect::<HashMap<_, _>>()
                .into(),
            send: Box::new(send),
            waiting: Mutex::default(),
            running: Mutex::default(),
            has_a_thread: false,
        })
    }

    /// The same functions for a connection with a thread of its own.
    fn with_a_thread(&self, send: impl Fn(&Value) + Send + Sync + 'static) -> Self {
        Self {
            table: Arc::clone(&self.table),
            send: Box::new(send),
            waiting: Mutex::default(),
            running: Mutex::default(),
            has_a_thread: true,
        }
    }

    /// The functions of Hermes that Python must give to Rust, with what `rules.py` must know about each one.
    pub fn table(&self, which: Which) -> Value {
        self.table
            .iter()
            .filter(|(name, _)| which == Which::All || !OFTEN.contains(name))
            .map(|(name, rule)| {
                let rule = json!({
                    "needs": rule.needs, "in_step": rule.in_step, "alone": rule.is_alone, "kept": rule.kept,
                });
                ((*name).to_owned(), rule)
            })
            .collect::<Map<_, _>>()
            .into()
    }

    /// Takes a message from Python. The caller must be in a Tokio runtime.
    pub fn receive(self: &Arc<Self>, message: &str) {
        match serde_json::from_str(message) {
            Ok(message) => self.handle(message),
            Err(error) => {
                tracing::error!(%error, "Python sent a call that is not known");
            }
        }
    }

    fn handle(self: &Arc<Self>, message: Message) {
        let id = message.id;
        if let Some(number) = message.result {
            if let Some(waiting) = lock(&self.waiting).remove(&number) {
                let value = message.ok.unwrap_or_else(|| RawValue::NULL.to_owned());
                let result = message.error.map_or(Ok(value), Err);
                let needs = message.needs;
                waiting.send(PythonAnswer { result, needs }).ok();
            }
        } else if message.cancel {
            if let Some(Running { work, cancelled }) = lock(&self.running).get(&id) {
                if cancelled.is_cancelled() {
                    work.abort();
                }
                cancelled.cancel();
            }
        } else if let Some(name) = message.name {
            let cancelled = CancellationToken::new();
            let mut args = message.args;
            if name.contains("<locals>") {
                // Python has no such function, so Rust takes these texts too.
                args.values_mut().for_each(halves::wrap);
            }
            let call = Call {
                id,
                known: self.table.get(name.as_str()).map_or(&[], |rule| rule.needs),
                args,
                needs: message.needs,
                rules: Arc::clone(self),
                cancelled: cancelled.clone(),
                host: None,
                is_for_python: AtomicBool::new(false),
            };
            if self.has_a_thread
                && let Some(Work::Plain(work)) =
                    self.table.get(name.as_str()).map(|rule| &rule.work)
            {
                let (answer, log) = log::collect(|| caught(|| call.answer(*work)));
                (self.send)(&answer_message(id, &name, answer, &log));
                return;
            }
            let rules = Arc::clone(self);
            // The work cannot end before its handle is in the list, because the end needs the lock too.
            let mut running = lock(&self.running);
            let work = tokio::spawn(async move {
                let answer = rules.answer(&name, call).await;
                lock(&rules.running).remove(&id);
                (rules.send)(&answer);
            });
            let work = work.abort_handle();
            running.insert(id, Running { work, cancelled });
        }
    }

    /// The message with the answer to a call.
    async fn answer(&self, name: &str, call: Call) -> Value {
        let id = call.id;
        let rule = self.table.get(name);
        let cancelled = call.cancelled.clone();
        if rule.is_some_and(|rule| rule.has_end) {
            let mut message = self.finish(name, call).await;
            if cancelled.is_cancelled() {
                // The function knew it. Without this, a cancel came too late for the function.
                message["told"] = json!(true);
            }
            return message;
        }
        tokio::select! {
            answer = self.finish(name, call) => answer,
            () = cancelled.cancelled() => json!({"id": id, "cancelled": true}),
        }
    }

    async fn finish(&self, name: &str, call: Call) -> Value {
        let id = call.id;
        let (answer, log) = match self.table.get(name).map(|rule| &rule.work) {
            Some(Work::Plain(work)) => {
                log::collect_async(log::blocking(move || call.answer(*work))).await
            }
            Some(Work::Flow(_)) if call.args.values().any(|arg| halves::has_one(arg)) => {
                (Ok(None), log::Lines::new())
            }
            Some(Work::Flow(work)) => {
                let work = AssertUnwindSafe(work(call)).catch_unwind();
                let (answer, log) = log::collect_async(work).await;
                (answer.map_err(broken), log)
            }
            None => (Ok(None), log::Lines::new()),
        };
        answer_message(id, name, answer, &log)
    }
}

fn caught<T>(work: impl FnOnce() -> T) -> Result<T, HermesError> {
    catch_unwind(AssertUnwindSafe(work)).map_err(broken)
}

fn broken(_: Box<dyn Any + Send>) -> HermesError {
    HermesError::new("builtins:RuntimeError", "a function of Rust broke")
}

fn answer_message(
    id: u64,
    name: &str,
    answer: Result<Option<Answer>, HermesError>,
    log: &log::Lines,
) -> Value {
    let Answer { result, changes } = match answer {
        Ok(Some(answer)) => answer,
        Ok(None) => return json!({"id": id, "python": true}),
        Err(error) => {
            tracing::error!(name, %error, "a function broke");
            Answer::raises(error)
        }
    };
    let mut message = match result {
        Ok(value) => json!({"id": id, "ok": value, "set": changes}),
        Err(error) => json!({"id": id, "error": error, "set": changes}),
    };
    log::add(&mut message, log);
    message
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;

    /// A function with a state, and one that Python can end only with a second cancel.
    const RULES: &[Rule] = &[
        Rule::flow("m:C.count", &["number"], |call| {
            Box::pin(async move {
                let old: u64 = call.need("number")?;
                let set = Map::from_iter([("self.number".to_owned(), (old + 1).into())]);
                let on = Object::argument("self");
                let (seen, needs) = call
                    .python_with::<String>(set, &on, "show", json!([]), json!({}))
                    .await;
                let new = needs["number"].get();
                Some(Answer::result(Ok(format!("{} {new}", seen.ok()?))).changes("self.number", 7))
            })
        }),
        Rule::flow("m:broken", &["number"], |call| {
            Box::pin(async move { Some(Answer::from(call.need::<bool>("other")?)) })
        }),
        Rule::plain("m:is_text", &[], |call| {
            Some(call.get::<String>("text").is_some().into())
        }),
        Rule::flow("m:wait", &[], |call| {
            Box::pin(async move {
                let on = Object::argument("other");
                let answer = call.python::<Value>(&on, "", json!([]), json!({})).await;
                Some(Answer::result(answer))
            })
        }),
        Rule::flow("m:C.last", &[], |call| {
            Box::pin(async move {
                let on = Object::argument("self");
                let work = call.python::<Value>(&on, "work", json!([]), json!({}));
                tokio::select! {
                    _ = work => None,
                    () = call.cancelled() => {
                        let last = call.python::<Value>(&on, "last", json!([]), json!({}));
                        Some(Answer::result(last.await))
                    }
                }
            })
        })
        .with_end(),
    ];

    struct Python {
        rules: Arc<Rules>,
        messages: UnboundedReceiver<Value>,
    }

    impl Python {
        fn new() -> Self {
            let (sender, messages) = unbounded_channel();
            let rules = Rules::new(RULES, move |message| {
                sender.send(message.clone()).unwrap();
            });
            Self { rules, messages }
        }

        fn send(&self, message: &Value) {
            self.rules.receive(&message.to_string());
        }

        async fn next(&mut self) -> Value {
            let next = self.messages.recv();
            tokio::time::timeout(Duration::from_secs(5), next)
                .await
                .unwrap()
                .unwrap()
        }
    }

    #[tokio::test]
    async fn python_gets_the_new_fields_before_a_call_and_rust_gets_them_after_it() {
        let mut python = Python::new();
        python.send(&json!({"id": 1, "name": "m:C.count", "needs": {"number": 2}}));
        let call = python.next().await;
        assert_eq!(call["set"], json!({"self.number": 3}));
        assert_eq!(call["do"], "show");
        python
            .send(&json!({"id": 1, "result": call["call"], "ok": "seen", "needs": {"number": 5}}));
        let answer = json!({"id": 1, "ok": "seen 5", "set": {"self.number": 7}});
        assert_eq!(python.next().await, answer);
    }

    /// Without an answer, the thread of Python would wait forever.
    #[tokio::test]
    async fn python_gets_an_answer_from_a_function_that_breaks() {
        let mut python = Python::new();
        python.send(&json!({"id": 1, "name": "m:broken", "args": {}, "needs": {}}));
        let answer = python.next().await;
        assert_eq!(answer["error"]["$"], "builtins:RuntimeError");
    }

    /// Rust cannot hold half of an emoji. The text must not get lost.
    #[tokio::test]
    async fn python_does_the_work_with_a_text_that_rust_cannot_hold() {
        let mut python = Python::new();
        for name in ["m:is_text", "m:wait"] {
            let call = format!(r#"{{"id": 1, "name": "{name}", "args": {{"text": "a\ud83d"}}}}"#);
            python.rules.receive(&call);
            let answer = json!({"id": 1, "python": true});
            assert_eq!(python.next().await, answer, "{name}");
        }
    }

    /// The fields of an error, such as the reason of a refusal, are only in the object of Python.
    #[test]
    fn an_error_keeps_the_object_of_python_when_it_gets_a_cause() {
        let object = json!({"$ref": 7});
        let error = json!({"$": "m:Refusal", "args": [], "object": object});
        let error: HermesError = serde_json::from_value(error).unwrap();
        let error = json!(error.because(&HermesError::new("builtins:OSError", "gone")));
        assert_eq!(error["object"], object);
        assert_eq!(error["cause"]["args"], json!(["gone"]));
    }

    #[tokio::test]
    async fn a_cancel_ends_the_work_and_the_call_of_python() {
        let mut python = Python::new();
        python.send(&json!({"id": 1, "name": "m:wait"}));
        let call = python.next().await;
        python.send(&json!({"id": 1, "cancel": true}));
        assert_eq!(python.next().await, json!({"id": 1, "stop": call["call"]}));
        assert_eq!(python.next().await, json!({"id": 1, "cancelled": true}));
    }

    #[tokio::test]
    async fn a_function_with_an_end_does_its_last_work_after_a_cancel() {
        let mut python = Python::new();
        python.send(&json!({"id": 1, "name": "m:C.last"}));
        let work = python.next().await;
        python.send(&json!({"id": 1, "cancel": true}));
        assert_eq!(python.next().await, json!({"id": 1, "stop": work["call"]}));
        let last = python.next().await;
        assert_eq!(last["do"], "last");
        python.send(&json!({"id": 1, "result": last["call"], "ok": "bye"}));
        let answer = json!({"id": 1, "ok": "bye", "set": {}, "told": true});
        assert_eq!(python.next().await, answer);
    }

    #[tokio::test]
    async fn a_second_cancel_ends_the_last_work_too() {
        let mut python = Python::new();
        python.send(&json!({"id": 1, "name": "m:C.last"}));
        python.next().await;
        python.send(&json!({"id": 1, "cancel": true}));
        python.next().await;
        let last = python.next().await;
        python.send(&json!({"id": 1, "cancel": true}));
        assert_eq!(python.next().await, json!({"id": 1, "stop": last["call"]}));
    }
}
