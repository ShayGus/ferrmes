//! The functions of Hermes that Rust has.
//!
//! The gateway of Hermes has many rules: who may write, what a command does, how an answer gets to a chat app. The
//! port replaces them function by function, and the whole works all the time. `rules.py` gives each function of
//! [`PIECES`] a new body that asks Rust, in the running gateway and in the original tests of Hermes.
//!
//! An entry of the list only changes the format of the values. The work is in a normal Rust function next to it, so
//! that other Rust code can call it too. When only Rust calls a function, the running gateway does not need its entry
//! any more. Then it goes to the list in `bridge.rs`, which only the tests use.

pub(super) mod live;
pub(super) mod values;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json, value::RawValue};
use tokio::{sync::oneshot, task::AbortHandle};

use super::{access, apps, automation, busy, commands, delivery, profiles};
use values::Object;

/// The functions of each part of the gateway. A part has one list for each of its files.
pub(super) const PIECES: &[&[&[Rule]]] = &[
    access::RULES,
    apps::RULES,
    automation::RULES,
    busy::RULES,
    commands::RULES,
    delivery::RULES,
    profiles::RULES,
];

/// The Python code that asks Rust: the names of the modules and their text. The second one needs the first one.
pub(super) const PYTHON: [(&str, &str); 2] = [
    ("ferrmes_wire", include_str!("wire.py")),
    ("ferrmes_rules", include_str!("rules.py")),
];

/// A function of Hermes that Rust has.
pub(super) struct Rule {
    /// The module and the function, such as `gateway.pairing:PairingStore.list_pending`.
    pub(super) name: &'static str,
    /// What the function reads besides its parameters: `config.extra` is `self.config.extra`, `:LIMIT` is a name of
    /// its module, `time:time` is a name of another module, and `time:time()` is the value of that call. So a test
    /// of Hermes can still replace these things.
    needs: &'static [&'static str],
    work: Work,
}

/// `None` means that Rust cannot do it for these arguments. Then Python does it.
enum Work {
    Plain(fn(&Call) -> Option<Answer>),
    Flow(fn(Call) -> BoxFuture<'static, Option<Answer>>),
}

impl Rule {
    /// A function that needs nothing from Python while it works. It can read and write files.
    pub(super) const fn plain(
        name: &'static str,
        needs: &'static [&'static str],
        work: fn(&Call) -> Option<Answer>,
    ) -> Self {
        let work = Work::Plain(work);
        Self { name, needs, work }
    }

    /// A function that waits for something, or that calls Python with [`Call::python`].
    pub(super) const fn flow(
        name: &'static str,
        needs: &'static [&'static str],
        work: fn(Call) -> BoxFuture<'static, Option<Answer>>,
    ) -> Self {
        let work = Work::Flow(work);
        Self { name, needs, work }
    }
}

/// What a function returns or raises, and what it changes.
#[derive(Debug)]
pub(super) struct Answer {
    result: Result<Value, HermesError>,
    changes: Map<String, Value>,
}

impl Answer {
    pub(super) fn result(result: Result<impl Into<Value>, HermesError>) -> Self {
        Self {
            result: result.map(Into::into),
            changes: Map::new(),
        }
    }

    pub(super) fn raises(error: HermesError) -> Self {
        Self::result(Err::<Value, _>(error))
    }

    /// Gives an object of Python a new value. `self.count` is a field, and `event` is the content of the
    /// dictionary or of the list with this name.
    #[expect(dead_code, reason = "the functions with a state need it soon")]
    pub(super) fn changes(mut self, what: &str, value: impl Into<Value>) -> Self {
        self.changes.insert(what.to_owned(), value.into());
        self
    }

    /// Returns a value from `values.rs`. `Object::argument` is the same object that the function got.
    pub(super) fn of(value: &impl Serialize) -> Option<Self> {
        serde_json::to_value(value).ok().map(Self::from)
    }
}

impl<T: Into<Value>> From<T> for Answer {
    fn from(value: T) -> Self {
        Self::result(Ok(value))
    }
}

/// An error of Python.
#[derive(Clone, Debug, Deserialize, Serialize, thiserror::Error)]
#[error("{}: {:?}", .0.class, .0.args)]
#[serde(transparent)]
pub(super) struct HermesError(Box<ErrorParts>);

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
}

impl HermesError {
    pub(super) fn new(class: &str, text: impl Into<Value>) -> Self {
        Self(Box::new(ErrorParts {
            class: class.to_owned(),
            args: vec![text.into()],
            attrs: Map::new(),
            cause: None,
        }))
    }

    /// Whether the error has exactly this class, such as `builtins:ValueError`.
    pub(super) fn is(&self, class: &str) -> bool {
        self.0.class == class
    }
}

/// One call of a function.
pub(super) struct Call {
    id: u64,
    args: HashMap<String, Box<RawValue>>,
    needs: HashMap<String, Box<RawValue>>,
    rules: Arc<Rules>,
}

impl Call {
    /// A parameter. `None` means that it has another type.
    pub(super) fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.args.get(name)?.get()).ok()
    }

    /// Something that the function reads besides its parameters. `None` means that it has another type, or that
    /// Python does not have it.
    pub(super) fn need<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.needs.get(name)?.get()).ok()
    }

    /// Calls a method of an object, or with an empty name the object itself. It waits for an `async` function.
    /// `args` is a list, and `named` is an object with the arguments that have a name.
    pub(super) async fn python<T: DeserializeOwned>(
        &self,
        on: &Object,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T, HermesError> {
        self.ask(json!({"on": on, "do": method, "args": args, "named": named}))
            .await
    }

    /// Sends a request to Python, and waits for its answer.
    async fn ask<T: DeserializeOwned>(&self, mut request: Value) -> Result<T, HermesError> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        lock(&self.rules.waiting).insert(number, reply);
        request["id"] = self.id.into();
        request["call"] = number.into();
        (self.rules.send)(&request);
        let problem = |text: String| HermesError::new("builtins:RuntimeError", text);
        let answer = answer
            .await
            .map_err(|_| problem("the program of the agent ended".to_owned()))??;
        serde_json::from_str(answer.get()).map_err(|error| {
            let what = &request["do"];
            problem(format!("{what} gave another kind of value: {error}"))
        })
    }
}

type PythonAnswer = Result<Box<RawValue>, HermesError>;

/// The rules for one Python program.
pub(super) struct Rules {
    table: HashMap<&'static str, &'static Rule>,
    pub(super) send: Box<dyn Fn(&Value) + Send + Sync>,
    waiting: Mutex<HashMap<u64, oneshot::Sender<PythonAnswer>>>,
    running: Mutex<HashMap<u64, AbortHandle>>,
}

/// A message from Python. `name` starts a call, `cancel` ends one, and `result` is the answer of a Python function.
#[derive(Deserialize)]
struct Message {
    id: u64,
    name: Option<String>,
    #[serde(default)]
    args: HashMap<String, Box<RawValue>>,
    #[serde(default)]
    needs: HashMap<String, Box<RawValue>>,
    #[serde(default)]
    cancel: bool,
    result: Option<u64>,
    ok: Option<Box<RawValue>>,
    error: Option<HermesError>,
}

impl Rules {
    /// `send` takes the messages for Python.
    pub(super) fn new(
        pieces: &[&[&'static [Rule]]],
        send: impl Fn(&Value) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            table: pieces
                .iter()
                .copied()
                .flatten()
                .copied()
                .flatten()
                .map(|rule| (rule.name, rule))
                .collect(),
            send: Box::new(send),
            waiting: Mutex::default(),
            running: Mutex::default(),
        })
    }

    /// The functions of Hermes that Python must give to Rust, with what each one needs.
    pub(super) fn table(&self) -> Value {
        self.table
            .iter()
            .map(|(name, rule)| ((*name).to_owned(), rule.needs.into()))
            .collect::<Map<_, _>>()
            .into()
    }

    /// Takes a message from Python. The caller must be in a Tokio runtime.
    pub(super) fn receive(self: &Arc<Self>, message: &RawValue) {
        match serde_json::from_str(message.get()) {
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
                waiting.send(message.error.map_or(Ok(value), Err)).ok();
            }
        } else if message.cancel {
            if let Some(work) = lock(&self.running).remove(&id) {
                work.abort();
            }
        } else if let Some(name) = message.name {
            let call = Call {
                id,
                args: message.args,
                needs: message.needs,
                rules: Arc::clone(self),
            };
            let rules = Arc::clone(self);
            // The work cannot end before its handle is in the list, because the end needs the lock too.
            let mut running = lock(&self.running);
            let work = tokio::spawn(async move {
                let answer = rules.answer(&name, call).await;
                lock(&rules.running).remove(&id);
                (rules.send)(&answer);
            });
            running.insert(id, work.abort_handle());
        }
    }

    /// The Python program ended, so nobody waits for an answer.
    pub(super) fn end(&self) {
        for (_, work) in lock(&self.running).drain() {
            work.abort();
        }
    }

    /// The message with the answer to a call.
    async fn answer(&self, name: &str, call: Call) -> Value {
        let id = call.id;
        let answer = match self.table.get(name).map(|rule| &rule.work) {
            Some(Work::Plain(work)) => tokio::task::spawn_blocking(move || Ok(work(&call)))
                .await
                .unwrap_or_else(|error| {
                    tracing::error!(name, %error, "a function broke");
                    Err(HermesError::new("builtins:RuntimeError", error.to_string()))
                }),
            Some(Work::Flow(work)) => Ok(work(call).await),
            None => Ok(None),
        };
        let Answer { result, changes } = match answer {
            Ok(Some(answer)) => answer,
            Ok(None) => return json!({"id": id, "python": true}),
            Err(error) => Answer::raises(error),
        };
        match result {
            Ok(value) => json!({"id": id, "ok": value, "set": changes}),
            Err(error) => json!({"id": id, "error": error, "set": changes}),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
