//! The store itself: all names of Hermes, and what a call does.

use std::{
    cell::Cell,
    cmp::Ordering,
    collections::{HashMap, HashSet},
    env,
    future::poll_fn,
    pin::pin,
    sync::{Arc, LazyLock, Mutex, OnceLock},
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread},
    time::{SystemTime, UNIX_EPOCH},
};

use ferrmes_base::rules::Rule;
use futures_util::{FutureExt, future::BoxFuture};
use rand::random;
use serde_json::Value;
use tokio::{
    runtime::{Handle, Runtime},
    sync::mpsc::{UnboundedSender, unbounded_channel},
    task::{LocalSet, coop::unconstrained, spawn_local},
};

use crate::{
    Args, Body, Error, Key, Names, Native, Object, Path, Result, Val, builtins, calls,
    classes::{Class, ClassObject, Instance},
    error::ErrorObject,
    function::{self, Bound, Function, Method, Remembered},
    hermes::{self, FunctionText, Kind},
    modules::{Library, Module, ModuleObject},
    steps::{Items, Steps},
    task::{self, Here, LOOP_THREAD, Task},
    threads::Place,
    types,
    value::{Set, lock},
};

/// All live objects of one gateway. A clone is the same store.
#[derive(Clone)]
pub struct World(Arc<Inner>);

struct Inner {
    natives: HashMap<&'static str, &'static Native>,
    rules: HashMap<&'static str, &'static Rule>,
    /// The functions of Hermes whose code works on the values of the store.
    code: HashMap<&'static str, Body>,
    /// Reads a variable of the environment.
    variable: fn(&str) -> Option<String>,
    /// The names of modules and functions of Hermes that stay in the Python program.
    is_left_out: fn(&str) -> bool,
    /// The values and functions that the store made already, by their name.
    values: Mutex<HashMap<String, Val>>,
    classes: Mutex<HashMap<String, Option<Arc<Class>>>>,
    modules: Mutex<HashMap<String, Arc<Module>>>,
    functions: Mutex<HashMap<String, Option<Arc<FunctionText>>>>,
    /// The objects that the modules had after their import, by the number in the list.
    objects: Mutex<HashMap<usize, Val>>,
    remembered: Remembered,
    outside: OnceLock<Arc<dyn Outside>>,
    /// The modules of libraries that are in Rust.
    libraries: OnceLock<HashSet<&'static str>>,
    /// The folder of the installed Hermes.
    root: OnceLock<String>,
    /// The way to the thread with the event loop.
    main: OnceLock<UnboundedSender<BoxFuture<'static, ()>>>,
}

thread_local! {
    /// Whether this is the thread with the event loop.
    static HAS_LOOP: Cell<bool> = const { Cell::new(false) };
}

/// The methods that each object has.
const COMMON: &[&str] = &[
    "__str__",
    "__repr__",
    "__bool__",
    "__eq__",
    "__ne__",
    "__hash__",
    "__getattribute__",
    "__setattr__",
    "__delattr__",
];

/// How a caller wants the answer of the Python program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// Plain data by its value, and other things as an object. The work of an `async` function is done.
    #[default]
    Value,
    /// Always an object, also for a list or a dictionary. The work of an `async` function is done.
    Object,
    /// Plain data by its value, and the work of an `async` function as an object.
    Later,
}

/// The Python program with the agent. It has all names that are not of the gateway and not in Rust.
pub trait Outside: Send + Sync {
    /// Reads `path` of an object, or calls it when there are arguments. Without `on`, the path begins with a module,
    /// such as `run_agent:AIAgent`.
    fn ask<'a>(
        &'a self,
        on: Option<&'a Val>,
        path: &'a str,
        args: Option<Args>,
        form: Form,
        world: &'a World,
    ) -> BoxFuture<'a, Result>;

    /// The classes that a class of Python comes from.
    fn bases(&self, class: &str) -> Vec<String>;

    /// A thread of the store has ended. A new one can have the same number.
    fn end_thread(&self, number: u64);
}

fn module_of(name: &str) -> &str {
    name.split_once(':').map_or("", |(module, _)| module)
}

/// The kinds of plain data with fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    /// A dataclass.
    Data,
    /// A named tuple.
    Tuple,
    /// A member of an enumeration. Its fields are `_name_` and `_value_`.
    Member,
}

/// Plain data with fields.
#[derive(Clone, Debug)]
pub struct Record {
    pub kind: RecordKind,
    pub class: String,
    /// Whether nobody can change it.
    pub is_frozen: bool,
    pub fields: Vec<(String, Val)>,
}

/// A value that is another one in each start of the program. `place` is where `test-kit/snapshot.py` found it.
fn at_the_start(place: &str) -> Val {
    static NONCE: LazyLock<String> = LazyLock::new(|| base16(&random::<[u8; 4]>()));
    match place.rsplit('/').next().unwrap_or_default() {
        "_PROCESS_LOG_HASH_SALT" => random::<[u8; 32]>().to_vec().into(),
        "_REPLAY_EPOCH" | "_PROCESS_ID" => base16(&random::<[u8; 16]>()).into(),
        "_FFMPEG_PATH" => program("ffmpeg"),
        "_BACKEND_NONCE" => NONCE.as_str().into(),
        "_RELEASE_FUNCTION" => format!("_hermes_release_{}", base16(&random::<[u8; 8]>())).into(),
        "_start_time" => {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            now.unwrap_or_default().as_secs_f64().into()
        }
        _ if place.contains("/_draft_id_counter/") => (random::<u64>() >> 15).into(),
        // The name of a context variable.
        _ => place.into(),
    }
}

/// `shutil.which`.
fn program(name: &str) -> Val {
    which::which(name).map_or(Val::None, |path| path.to_string_lossy().into_owned().into())
}

pub(crate) fn base16(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(half.into(), 16);
    bytes
        .iter()
        .flat_map(|byte| [digit(byte >> 4), digit(byte & 15)])
        .flatten()
        .collect()
}

/// The methods with such a name that Hermes takes from a class of a library, such as `dict.__setitem__(self, ...)`.
const OF_A_CLASS: &[&str] = &[
    "__contains__",
    "__delitem__",
    "__getitem__",
    "__init__",
    "__iter__",
    "__len__",
    "__setitem__",
];

/// A member of an enumeration of a library, such as `signal.SIGTERM`.
fn member_of_library(value: &Val) -> Option<Record> {
    let Val::Object(object) = value else {
        return None;
    };
    let field = |name: &str| Some((name.to_owned(), object.get(name)?));
    Some(Record {
        kind: RecordKind::Member,
        class: object.class().to_owned(),
        is_frozen: true,
        fields: vec![field("_name_")?, field("_value_")?],
    })
}

impl World {
    /// A store with the names of these packages, and without the functions of Hermes.
    pub fn new(names: impl IntoIterator<Item = Names>) -> Self {
        Self::with_rules(names, [], |name| env::var(name).ok())
    }

    /// The store of a gateway. `variable` reads the environment.
    pub fn with_rules(
        names: impl IntoIterator<Item = Names>,
        rules: impl IntoIterator<Item = &'static Rule>,
        variable: fn(&str) -> Option<String>,
    ) -> Self {
        Self::without(|_| false, names.into_iter().flatten(), rules, variable)
    }

    /// The same, but the modules and functions that are left out stay in the Python program. The store still makes the
    /// plain data and the errors of such a module itself, so their methods must not be left out, see
    /// [`is_method_of_data`](crate::is_method_of_data).
    pub fn without(
        is_left_out: fn(&str) -> bool,
        names: impl IntoIterator<Item = &'static (&'static str, Native)>,
        rules: impl IntoIterator<Item = &'static Rule>,
        variable: fn(&str) -> Option<String>,
    ) -> Self {
        let all = builtins::NAMES.iter().copied().flatten();
        let (mut natives, mut code) = (HashMap::new(), HashMap::new());
        for (name, native) in all.chain(names) {
            if let Native::Code(body) = native {
                code.insert(*name, *body);
            } else {
                natives.insert(*name, native);
            }
        }
        Self(Arc::new(Inner {
            natives,
            rules: rules.into_iter().map(|rule| (rule.name, rule)).collect(),
            code,
            variable,
            is_left_out,
            values: Mutex::default(),
            classes: Mutex::default(),
            modules: Mutex::default(),
            functions: Mutex::default(),
            objects: Mutex::default(),
            remembered: Mutex::default(),
            outside: OnceLock::new(),
            libraries: OnceLock::new(),
            root: OnceLock::new(),
            main: OnceLock::new(),
        }))
    }

    /// Gives the store the program with the agent. Only the first one counts.
    pub fn connect(&self, outside: Arc<dyn Outside>) {
        self.0.outside.set(outside).ok();
    }

    // Work.

    /// Makes this thread the one with the event loop, and does the work on it. All tasks of the store run here, one at
    /// a time, as in Python. `runtime` has the threads and the network.
    pub fn block_on(
        &self,
        runtime: &Runtime,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Result {
        let (sender, mut given) = unbounded_channel();
        self.0.main.set(sender).ok();
        HAS_LOOP.set(true);
        let result = LocalSet::new().block_on(runtime, async move {
            spawn_local(async move {
                while let Some(work) = given.recv().await {
                    spawn_local(work);
                }
            });
            let task = Task::start_on_loop(self, work);
            task.wait().await
        });
        HAS_LOOP.set(false);
        result
    }

    /// Starts work on a thread: the event loop has the number 1.
    pub(crate) fn spawn(&self, thread: u64, work: BoxFuture<'static, ()>) {
        match self.0.main.get() {
            Some(_) if thread == LOOP_THREAD && HAS_LOOP.get() => drop(spawn_local(work)),
            Some(main) if thread == LOOP_THREAD => drop(main.send(work)),
            _ => drop(tokio::spawn(work)),
        }
    }

    /// Calls functions from a thread of a library that cannot wait, such as `SQLite`, for the task that runs here.
    pub fn caller(&self) -> Caller {
        Caller {
            world: self.clone(),
            here: task::here(),
            runtime: Handle::current(),
        }
    }

    /// Does the work of a function without `async`. On the event loop nothing else runs meanwhile, as in Python.
    pub(crate) async fn at_once<T>(&self, work: impl Future<Output = T>) -> T {
        if !HAS_LOOP.get() {
            return work.await;
        }
        // Nobody can end a function without `async`.
        let place = Here {
            cancel: Arc::default(),
            is_in_step: true,
            ..task::here()
        };
        let mut work = pin!(unconstrained(task::within(place, work)));
        let waker = Waker::from(Arc::new(Unpark(thread::current())));
        poll_fn(|_| {
            loop {
                match work.as_mut().poll(&mut Context::from_waker(&waker)) {
                    Poll::Ready(value) => return Poll::Ready(value),
                    Poll::Pending => thread::park(),
                }
            }
        })
        .await
    }

    /// What an `async` function gives before somebody waits for it: work that did not start yet. When somebody ends
    /// the task, the work stops where it waits.
    pub fn later(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        task::Coroutine::of(task::at_the_end_of_a_task_stop(work))
    }

    /// The same for work that looks itself at [`World::asked_to_end`] and says what happens then.
    pub fn later_to_its_end(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        task::Coroutine::of(work)
    }

    /// Waits until somebody ends the task that runs here.
    pub async fn asked_to_end(&self) {
        task::here().cancel.asked().await;
    }

    /// Starts work in the background, as `asyncio.create_task` does. The value is the task.
    pub fn start(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        Val::Object(Task::start(self, work))
    }

    /// `await value`. A value that is no work of an `async` function comes back as it is.
    pub async fn wait(&self, value: Val) -> Result {
        task::wait(value, self).await
    }

    /// Calls a function that Hermes gave, for example the one for a new message, and waits for its work.
    /// The event loop does it when the caller is a task of a library of Rust, which the store does not know.
    pub async fn run(&self, function: &Val, args: Args) -> Result {
        if !task::is_known() {
            let (own, function) = (self.clone(), function.clone());
            return self
                .on_loop(
                    async move { own.wait(own.call(&function, "__call__", args).await?).await },
                )
                .await;
        }
        self.wait(self.call(function, "__call__", args).await?)
            .await
    }

    /// `object.name(...)`. The value of an `async` function is its work, see [`World::later`].
    pub fn call<'a>(
        &'a self,
        object: &'a Val,
        name: &'a str,
        mut args: Args,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let Val::Object(target) = object else {
                return types::call(object, name, args, self).await;
            };
            if name == "__call__"
                && let Some(work) = self.outside_call(target.as_ref())
            {
                args.items.insert(0, object.clone());
                return work(args, self).await;
            }
            if name == "__call__" || target.is_outside() || target.has(name) {
                return Arc::clone(target).call(name, args, self).await;
            }
            if let Some((_, native)) = self.of_class(target.class(), name)
                && let Native::Function(work) = native
            {
                args.items.insert(0, object.clone());
                return work(args, self).await;
            }
            // An object or an error of a class of Hermes can have its own `__str__`.
            let has_own = object.as_object::<Instance>().is_some()
                || object.as_object::<ErrorObject>().is_some();
            if COMMON.contains(&name) && !has_own {
                return self.common(object, name, args).await;
            }
            Arc::clone(target).call(name, args, self).await
        })
    }

    pub(crate) async fn call_function(&self, function: &Arc<Function>, mut args: Args) -> Result {
        let name = function.name.as_str();
        if function.is_made() {
            let text = FunctionText::default();
            let work = function::run(function, &text, args, self);
            return calls::run(function, work).await;
        }
        match self.0.natives.get(name) {
            Some(Native::Function(work) | Native::Class { make: work, .. }) => {
                return work(args, self).await;
            }
            Some(Native::Error(_)) => return Ok(Error::with_args(name, args.items).into()),
            Some(Native::Same(other)) => {
                return self.call(&self.name(other)?, "__call__", args).await;
            }
            _ => {}
        }
        if let Some(text) = self.function_text(name)
            && self.outside_function(function).is_none()
        {
            // A decorator of Hermes: Rust has the function around, with the function in it as the first argument.
            let mut around = text
                .kinds
                .iter()
                .filter_map(|kind| kind.strip_prefix("in "));
            if let Some(around) = around.nth(function.depth) {
                args.items.insert(0, Val::object(function.inside()));
                let around = Arc::new(Function::new(around));
                return Box::pin(self.call_function(&around, args)).await;
            }
            return calls::run(function, function::run(function, &text, args, self)).await;
        }
        let (module, path) = name.split_once(':').unwrap_or(("", name));
        if let Some((class, method)) = path.rsplit_once('.')
            && let Some(Native::Class { make, .. } | Native::Function(make)) =
                self.0.natives.get(format!("{module}:{class}").as_str())
            && !args.items.is_empty()
        {
            // A method of a class of a library, such as `str.strip`. The first argument is the object.
            let object = args.items.remove(0);
            if method != "__init__" {
                // `__str__ = str.__str__` in a class that comes from `str` is about the text in the object.
                let content = object
                    .as_object::<Instance>()
                    .filter(|_| class != "object")
                    .and_then(|instance| instance.content());
                let object = content.unwrap_or(object);
                return self.call(&object, method, args).await;
            }
            if let Some(instance) = object.as_object::<Instance>() {
                let content = make(args, self).await?;
                *lock(&instance.content) = Some(content);
            }
            return Ok(Val::None);
        }
        if let (Some(ErrorArgs(error)), true) = (
            args.items.first().and_then(ErrorArgs::of),
            path.ends_with(".__init__"),
        ) {
            error.start(args.items.split_off(1));
            return Ok(Val::None);
        }
        if let Some(outside) = self.outside_function(function) {
            let is_of_class = path.rsplit_once('.').is_some_and(|(class, method)| {
                let class = self.class(&format!("{module}:{class}"));
                class.is_some_and(|class| {
                    matches!(class.method(method, self), Some((Kind::Class, _)))
                })
            });
            // Python would add the class to the arguments, and it is there already.
            let whole = format!("{name}.__func__");
            let path = if is_of_class { &whole } else { name };
            return outside.ask(None, path, Some(args), Form::Later, self).await;
        }
        tracing::error!(name, "this function is not in Rust yet");
        Err(Error::new(
            "builtins:NotImplementedError",
            format!("{name} is not in Rust yet"),
        ))
    }

    /// The functions of Hermes whose module starts with `start` and that are not in Rust.
    pub fn missing(&self, start: &str) -> Vec<&'static str> {
        let functions = hermes::functions().filter(|name| name.starts_with(start));
        let mut missing: Vec<_> = functions
            .filter(|name| !self.has_code(&Val::object(Function::new(name))))
            .collect();
        missing.sort_unstable();
        missing
    }

    /// Whether the store can run this function, for a constructor that only some classes have.
    pub(crate) fn has_code(&self, function: &Val) -> bool {
        let function = function.as_object::<Function>();
        function.is_some_and(|function| {
            self.0.rules.contains_key(function.name.as_str())
                || function.body(self).is_some()
                || self.0.natives.contains_key(function.name.as_str())
        })
    }

    /// Whether the store runs this function or has this object itself, and not only the Python program.
    pub fn is_owner_of(&self, name: &str) -> bool {
        let module = module_of(name);
        let is_function = || hermes::function(name).is_some();
        self.has_module(module)
            && (hermes::is_gateway(module)
                || !is_function()
                || self.has_code(&Val::object(Function::new(name))))
    }

    pub(crate) fn rule(&self, name: &str) -> Option<&'static Rule> {
        self.0.rules.get(name).copied()
    }

    pub(crate) fn code(&self, name: &str) -> Option<Body> {
        self.0.code.get(name).copied()
    }

    pub(crate) fn remembered(&self, name: &str, key: &Key) -> Option<Val> {
        lock(&self.0.remembered).get(name)?.get(key).cloned()
    }

    pub(crate) fn remember(&self, name: &str, key: Key, value: Val) {
        lock(&self.0.remembered)
            .entry(name.to_owned())
            .or_default()
            .insert(key, value);
    }

    /// Forgets the values of a function with `functools.cache`.
    pub(crate) fn forget(&self, name: &str) {
        lock(&self.0.remembered).remove(name);
    }

    /// The names of the parameters of a function, also of a bound method and of a function that Rust made.
    pub fn parameters(&self, function: &Val) -> Option<Vec<String>> {
        if let Some(bound) = function.as_object::<Bound>() {
            let mut names = self.parameters(&bound.function)?;
            names.remove(0);
            return Some(names);
        }
        if let Some(function) = function.as_object::<Function>() {
            return function::parameters(&function, self);
        }
        // A function of another place, such as a plugin of the user, gives the names itself.
        let Val::Object(function) = function else {
            return None;
        };
        let Val::Tuple(names) = function.get("__parameters__")? else {
            return None;
        };
        let names = names.iter().map(|name| Some(name.text()?.to_owned()));
        names.collect()
    }

    pub(crate) fn function_text(&self, name: &str) -> Option<Arc<FunctionText>> {
        let mut functions = lock(&self.0.functions);
        functions
            .entry(name.to_owned())
            .or_insert_with(|| {
                let text = hermes::function(name).filter(|_| !self.is_left_out(name));
                text.map(Arc::new)
            })
            .clone()
    }

    /// Writes a line into the log, with the logger of a module, or with the one that has this name.
    pub(crate) async fn log(&self, home: &str, level: &str, text: &str) {
        let line = async {
            let logger = if let Ok(logger) = self.look_up(&format!("{home}:logger")).await {
                logger
            } else {
                let get = self.look_up("logging:getLogger").await?;
                let args = Args::new([home.into()]);
                self.call(&get, "__call__", args).await?
            };
            let args = Args::new(["%s".into(), text.into()]);
            self.call(&logger, level, args).await
        };
        if let Err(error) = line.await {
            // The target of the calls: a line from here must not come back.
            tracing::debug!(target: "ferrmes_objects::frame", home, level, text, %error, "this line is not in the log");
        }
    }

    pub(crate) fn variable(&self, name: &str) -> Option<String> {
        (self.0.variable)(name)
    }

    // Names.

    /// The value of a name of a module, such as `gateway.config:Platform`.
    pub fn name(&self, name: &str) -> Result {
        if let Some(value) = lock(&self.0.values).get(name) {
            return Ok(value.clone());
        }
        let missing = || Error::new("builtins:AttributeError", format!("there is no {name}"));
        let value = match self.0.natives.get(name) {
            Some(Native::Value(make)) => make(),
            Some(Native::Changing(read)) => return Ok(read()),
            Some(Native::Function(_)) => Val::object(Function::new(name)),
            Some(Native::Class { .. } | Native::Error(_)) => Val::object(Function::of_class(name)),
            Some(Native::Same(other)) => self.name(other)?,
            Some(Native::Field(_) | Native::Code(_)) => return Err(missing()),
            None => {
                let (module, path) = name.split_once(':').unwrap_or((name, ""));
                if let Some(module) = self.module(module) {
                    if path.is_empty() {
                        return Ok(Val::object(ModuleObject(module)));
                    }
                    let (first, rest) = path.split_once('.').unwrap_or((path, ""));
                    let value = module.get(first, self).ok_or_else(missing)?;
                    // A name with more parts can lead to a property, which is work. So `look_up` does all others.
                    return if rest.is_empty() {
                        Ok(value)
                    } else {
                        self.get(&value, rest).now_or_never().ok_or_else(missing)?
                    };
                }
                if path.is_empty() {
                    let module = Val::object(Library(module.to_owned()));
                    lock(&self.0.values).insert(name.to_owned(), module.clone());
                    return Ok(module);
                }
                if let Some((owner, field)) = path.rsplit_once('.')
                    && let Ok(owner) = self.name(&format!("{module}:{owner}"))
                    && owner.as_object::<Function>().is_none()
                {
                    return self.get(&owner, field).now_or_never().ok_or_else(missing)?;
                }
                if let Some((class, method)) = path.rsplit_once('.')
                    && let Some(Native::Class { .. } | Native::Error(_)) =
                        self.0.natives.get(format!("{module}:{class}").as_str())
                    && (!method.starts_with("__") || OF_A_CLASS.contains(&method))
                {
                    return Ok(Val::object(Function::new(name)));
                }
                return Err(missing());
            }
        };
        lock(&self.0.values).insert(name.to_owned(), value.clone());
        Ok(value)
    }

    /// The same as [`World::name`], also for a property of an object.
    pub async fn look_up(&self, name: &str) -> Result {
        let (module, path) = name.split_once(':').unwrap_or((name, ""));
        if self.0.natives.contains_key(name) || path.is_empty() {
            return self.name(name);
        }
        let Some(module) = self.module(module) else {
            return match (self.name(name), self.0.outside.get()) {
                (Err(_), Some(outside)) => outside.ask(None, name, None, Form::Value, self).await,
                // A field or a method of a value, such as `sys.version.split`.
                (Err(error), None) => match path.rsplit_once('.') {
                    Some((value, field)) => {
                        let value = self.name(&format!("{module}:{value}")).map_err(|_| error)?;
                        self.get(&value, field).await
                    }
                    None => Err(error),
                },
                (found, _) => found,
            };
        };
        let (first, rest) = path.split_once('.').unwrap_or((path, ""));
        let value = match module.get(first, self) {
            Some(value) => value,
            None => self.get(&Val::object(ModuleObject(module)), first).await?,
        };
        self.get(&value, rest).await
    }

    fn module(&self, name: &str) -> Option<Arc<Module>> {
        if !self.has_module(name) {
            return None;
        }
        let mut modules = lock(&self.0.modules);
        if let Some(module) = modules.get(name) {
            return Some(Arc::clone(module));
        }
        let module = Arc::new(Module {
            name: name.to_owned(),
            text: hermes::module(name)?,
            names: Mutex::default(),
        });
        modules.insert(name.to_owned(), Arc::clone(&module));
        Some(module)
    }

    /// The class of Hermes with this name.
    pub(crate) fn class(&self, name: &str) -> Option<Arc<Class>> {
        lock(&self.0.classes)
            .entry(name.to_owned())
            .or_insert_with(|| {
                let is_here = |class: &Arc<Class>| class.is_data() || !self.is_left_out(name);
                Class::read(name).filter(is_here)
            })
            .clone()
    }

    /// Whether this module of a library is in Rust, or a part of it.
    pub(crate) fn has_library(&self, module: &str) -> bool {
        let libraries = self.0.libraries.get_or_init(|| {
            let names = self.0.natives.keys();
            names.map(|name| module_of(name)).collect()
        });
        libraries.contains(module)
    }

    pub(crate) fn natives(&self) -> impl Iterator<Item = &&'static str> {
        self.0.natives.keys()
    }

    /// Says where the installed Hermes is. Some values of its modules are paths in there.
    pub fn set_root(&self, folder: &str) {
        self.0.root.set(folder.to_owned()).ok();
    }

    /// The file of a module of Hermes, when it is known where Hermes is.
    pub(crate) fn file_of(&self, module: &str) -> Option<String> {
        let place = format!("{}/{}", self.0.root.get()?, module.replace('.', "/"));
        let is_folder = std::path::Path::new(&place).is_dir();
        Some(place + if is_folder { "/__init__.py" } else { ".py" })
    }

    pub(crate) fn python(&self) -> Option<&dyn Outside> {
        self.0.outside.get().map(AsRef::as_ref)
    }

    pub(crate) fn is_native(&self, name: &str) -> bool {
        self.0.natives.contains_key(name)
    }

    /// Whether the store has this module of Hermes.
    pub(crate) fn has_module(&self, name: &str) -> bool {
        hermes::has_module(name) && !self.is_left_out(name)
    }

    fn is_left_out(&self, name: &str) -> bool {
        (self.0.is_left_out)(name)
    }

    /// The Python program, for a function that the gateway shares with the agent.
    pub(crate) fn outside_of_helper(&self, name: &str) -> Option<&Arc<dyn Outside>> {
        let module = module_of(name);
        let is_helper = self.has_module(module) && !hermes::is_gateway(module);
        self.0.outside.get().filter(|_| is_helper)
    }

    /// How a class of a library reads this field, which depends on the class or on the object.
    pub(crate) fn field_of_class(&self, name: &str) -> Option<fn(&Val, &Self) -> Result> {
        match self.0.natives.get(name)? {
            Native::Field(read) => Some(*read),
            _ => None,
        }
    }

    /// An object of a class of Hermes before its `__init__`, as `Class.__new__(Class)` makes it.
    pub fn new_object(&self, class: &str) -> Result {
        let found = self.class(class);
        let found = found.ok_or_else(|| {
            Error::new("builtins:NameError", format!("there is no class {class}"))
        })?;
        Ok(Val::Object(Instance::empty(&found)))
    }

    /// The function with this name. The store does not look whether there is one.
    pub fn function(&self, name: &str) -> Val {
        if self.0.natives.contains_key(name)
            || !self.has_module(name.split(':').next().unwrap_or_default())
        {
            return self
                .name(name)
                .unwrap_or_else(|_| Val::object(Function::new(name)));
        }
        let mut values = lock(&self.0.values);
        let key = format!("function {name}");
        values
            .entry(key)
            .or_insert_with(|| Val::object(Function::new(name)))
            .clone()
    }

    /// A class as a value, also one of the Python program.
    pub fn class_value(&self, name: &str) -> Val {
        match self.class(name).filter(|_| !self.is_native(name)) {
            Some(class) => {
                let key = format!("class {name}");
                lock(&self.0.values)
                    .entry(key)
                    .or_insert_with(|| Val::object(ClassObject(class)))
                    .clone()
            }
            None => self
                .name(name)
                .unwrap_or_else(|_| Val::object(Function::of_class(name))),
        }
    }

    /// A value of the list of `test-kit/snapshot.py`.
    pub(crate) fn read(&self, text: &Value) -> Val {
        let fields = match text {
            Value::Object(fields) => fields,
            Value::Array(items) => return items.iter().map(|item| self.read(item)).collect(),
            Value::String(text) => return self.in_home(text).into(),
            plain => return Val::from_json(plain.clone()),
        };
        let Some((tag, value)) = fields.iter().next() else {
            return Val::None;
        };
        let name = value.as_str().unwrap_or_default();
        let items = || {
            value
                .as_array()
                .into_iter()
                .flatten()
                .map(|item| self.read(item))
        };
        match tag.as_str() {
            "$obj" => value.as_u64().map_or(Val::None, |number| {
                self.object(usize::try_from(number).unwrap_or_default())
            }),
            "$fn" => match fields.get("cells").and_then(Value::as_object) {
                Some(cells) => {
                    let cells = cells.iter();
                    let cells = cells.map(|(name, value)| (name.clone(), self.read(value)));
                    Val::object(Function::with_cells(name, cells.collect()))
                }
                None => self.function(name),
            },
            "$class" => self.class_value(name),
            "$module" | "$name" => self.name(name).unwrap_or_default(),
            "$method" => Val::object(Method {
                of: self.read(&fields["of"]),
                name: name.to_owned(),
            }),
            "$enum" => {
                let own = self.read(&fields["v"]);
                let Some(class) = self.class(name) else {
                    return own;
                };
                let members = class.members(self);
                members
                    .of_value(&own)
                    .unwrap_or_else(|| members.add(&class, &own.to_text(), own.clone()))
            }
            "$tuple" => Val::tuple(items()),
            "$path" => Path::of(self.in_home(name)),
            "$float" => name.parse::<f64>().map_or(Val::None, Val::from),
            "$int" => name.parse::<i128>().map_or(Val::None, Val::from),
            "$hex" => from_hex(name).into(),
            "$re" => {
                let pattern = self.read(value);
                self.made(
                    "re:compile",
                    Args::new([pattern, self.read(&fields["flags"])]),
                )
            }
            "$type" => Val::object(TypeName {
                text: name.to_owned(),
                args: fields.get("args").map(|args| {
                    let args = args.as_array().into_iter().flatten();
                    Val::tuple(args.map(|item| self.read(item)))
                }),
            }),
            "$changes" => at_the_start(name),
            _ => {
                tracing::error!(tag, "a value of Hermes is not known");
                Val::None
            }
        }
    }

    /// A path of the list begins with the name of a variable.
    fn in_home(&self, text: &str) -> String {
        for name in ["HERMES_HOME", "HERMES", "HOME"] {
            if let Some(rest) = text
                .strip_prefix('$')
                .and_then(|text| text.strip_prefix(name))
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
            {
                if name == "HERMES" {
                    return self.0.root.get().cloned().unwrap_or_default() + rest;
                }
                let home = self.variable("HOME").unwrap_or_default();
                let usual = if name == "HOME" {
                    home
                } else {
                    format!("{home}/.hermes")
                };
                return self
                    .variable(name)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(usual)
                    + rest;
            }
        }
        text.to_owned()
    }

    /// The result of a call that never waits, such as the constructor of a lock.
    fn made(&self, name: &str, args: Args) -> Val {
        let made = self.name(name).and_then(|function| {
            let early = || Error::new("builtins:RuntimeError", "it waits");
            self.call(&function, "__call__", args)
                .now_or_never()
                .ok_or_else(early)?
        });
        made.unwrap_or_else(|error| {
            tracing::error!(name, %error, "a value of a module of Hermes could not start");
            Val::None
        })
    }

    fn object(&self, number: usize) -> Val {
        if let Some(value) = lock(&self.0.objects).get(&number) {
            return value.clone();
        }
        let Some(Value::Object(text)) = hermes::object(number) else {
            return Val::None;
        };
        let none = Value::Null;
        let list = |name: &str| {
            text.get(name)
                .unwrap_or(&none)
                .as_array()
                .into_iter()
                .flatten()
        };
        let made = if let Some(name) = text.get("make").and_then(Value::as_str) {
            // The name of a context variable can have the place of its owner in the memory.
            let mut args = Args::new(list("args").map(|item| match item.get("$changes") {
                Some(_) => format!("{name} {number}").into(),
                None => self.read(item),
            }));
            for (name, value) in text
                .get("named")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                args.named.push((name.clone(), self.read(value)));
            }
            self.made(name, args)
        } else if let Some(name) = text.get("class").and_then(Value::as_str) {
            match self.class(name) {
                Some(class) => {
                    let object = Instance::empty(&class);
                    let content = if text.contains_key("dict") {
                        Some(Val::Dict(Arc::default()))
                    } else {
                        text.contains_key("list").then(|| Val::List(Arc::default()))
                    };
                    *lock(&object.content) = content;
                    Val::Object(object)
                }
                None => self.name(name).unwrap_or_default(),
            }
        } else if text.contains_key("dict") {
            Val::Dict(Arc::default())
        } else if text.contains_key("set") {
            let items = list("set")
                .map(|item| (self.read(item).into(), Val::None))
                .collect();
            Val::Set(Arc::new(Set::new(
                items,
                text["frozen"].as_bool().unwrap_or_default(),
            )))
        } else {
            Val::List(Arc::default())
        };
        // Another value of the same object can lead back to it, so the store knows it before it has its content.
        lock(&self.0.objects).insert(number, made.clone());
        for (name, value) in text
            .get("fields")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Val::Object(object) = &made {
                object.set(name, self.read(value));
            }
        }
        let content = made
            .as_object::<Instance>()
            .and_then(|object| object.content());
        match content.as_ref().unwrap_or(&made) {
            Val::Dict(dict) => {
                for pair in list("dict") {
                    let (key, value) = (self.read(&pair[0]), self.read(&pair[1]));
                    dict.items().insert(key.into(), value);
                }
            }
            Val::List(all) => {
                for item in list("list") {
                    let item = self.read(item);
                    all.items().push(item);
                }
            }
            _ => {}
        }
        made
    }

    // What works on each value.

    /// The class of a value, such as `builtins:str`.
    pub fn class_of(&self, value: &Val) -> String {
        match value {
            Val::Object(object) => object.class().to_owned(),
            other => types::class(other).to_owned(),
        }
    }

    /// The class of a value as a value.
    pub(crate) fn type_of(&self, value: &Val) -> Val {
        self.class_value(&self.class_of(value))
    }

    /// `isinstance(value, class)`, for a class such as `discord:Thread`.
    pub fn is_a(&self, value: &Val, class: &str) -> bool {
        self.comes_from(&self.class_of(value), class)
    }

    /// `isinstance(value, class)`, also for a tuple of classes.
    pub async fn is_instance(&self, value: &Val, class: &Val) -> Result<bool> {
        builtins::is_instance(value, class, self).await
    }

    /// `issubclass(class, base)`.
    pub fn comes_from(&self, class: &str, base: &str) -> bool {
        if let Some(Native::Same(other)) = self.0.natives.get(base) {
            return self.comes_from(class, other);
        }
        class == base
            || base == "builtins:object"
            || self
                .bases(class)
                .iter()
                .any(|other| self.comes_from(other, base))
    }

    /// All classes that a class comes from, the nearest first.
    pub fn all_bases(&self, class: &str) -> Vec<String> {
        let mut all = self.bases(class);
        let mut place = 0;
        while let Some(class) = all.get(place) {
            for base in self.bases(class) {
                if !all.contains(&base) {
                    all.push(base);
                }
            }
            place += 1;
        }
        all
    }

    fn bases(&self, class: &str) -> Vec<String> {
        match self.0.natives.get(class) {
            Some(Native::Class { bases, .. } | Native::Error(bases)) => {
                return bases.iter().map(|&base| base.to_owned()).collect();
            }
            Some(Native::Same(other)) => return vec![(*other).to_owned()],
            _ => {}
        }
        if let Some(class) = self.class(class) {
            return class.bases().to_vec();
        }
        if class.starts_with("builtins:") || class.starts_with("collections.abc:") {
            return builtins::abstract_bases(class)
                .iter()
                .map(|&base| base.to_owned())
                .collect();
        }
        self.0
            .outside
            .get()
            .map_or_default(|outside| outside.bases(class))
    }

    /// Reads `path` of an object, or calls it when there are arguments. The answer has the form that the caller wants.
    /// `false` with it means that the value can be the work of an `async` function, and nobody waited for it.
    pub(crate) async fn ask(
        &self,
        on: &Val,
        path: &str,
        args: Option<Args>,
        form: Form,
    ) -> Result<(Val, bool)> {
        let ready = |value| (value, true);
        let Some(args) = args else {
            let value = match self.outside(on) {
                Some(outside) => outside.ask(Some(on), path, None, form, self).await,
                None => self.get(on, path).await,
            };
            return value.map(ready);
        };
        let (owner, method) = path.rsplit_once('.').unwrap_or(("", path));
        let owner = self.get(on, owner).await?;
        let method = if method.is_empty() {
            "__call__"
        } else {
            method
        };
        let is_native = method == "__call__"
            && matches!(&owner, Val::Object(owner) if self.outside_call(owner.as_ref()).is_some());
        if let Some(outside) = self.outside(&owner).filter(|_| !is_native) {
            return outside
                .ask(Some(&owner), method, Some(args), form, self)
                .await
                .map(ready);
        }
        if method == "__call__"
            && let Some(function) = owner.as_object::<Function>()
            && !self.is_method_of(&function, args.items.first())
            && let Some(outside) = self.outside_function(&function)
        {
            return outside
                .ask(None, &function.name, Some(args), form, self)
                .await
                .map(ready);
        }
        let value = self.call(&owner, method, args).await?;
        Ok((value, form == Form::Later))
    }

    /// The Python program, when the object is there.
    pub(crate) fn outside(&self, value: &Val) -> Option<&Arc<dyn Outside>> {
        matches!(value, Val::Object(object) if object.is_outside()).then(|| self.0.outside.get())?
    }

    /// What Rust does for a call of an object of the Python program. The names have it as `<class>.__call__`.
    fn outside_call(&self, object: &dyn Object) -> Option<crate::object::Function> {
        if !object.is_outside() {
            return None;
        }
        let name = format!("{}.__call__", object.class());
        match self.0.natives.get(name.as_str())? {
            Native::Function(work) => Some(*work),
            _ => None,
        }
    }

    /// Whether the function is a method of a class of a library, such as `list.append`, and the first argument
    /// is an object of this class in the store.
    fn is_method_of(&self, function: &Function, first: Option<&Val>) -> bool {
        function.name.rsplit_once('.').is_some_and(|(class, _)| {
            matches!(
                self.0.natives.get(class),
                Some(Native::Class { .. } | Native::Error(_))
            ) && first.is_some_and(|first| self.outside(first).is_none() && self.is_a(first, class))
        })
    }

    /// The Python program, when it has this function.
    fn outside_function(&self, function: &Function) -> Option<&Arc<dyn Outside>> {
        let name = function.name.as_str();
        // A module without a text has rules only for some of its functions, and its values are in Python.
        let is_here = function.parameters.is_some()
            || self.0.natives.contains_key(name)
            || self.0.code.contains_key(name)
            || self.is_method_of_native(name)
            || (self.0.rules.contains_key(name) && self.function_text(name).is_some())
            || hermes::is_gateway(module_of(name));
        if is_here { None } else { self.0.outside.get() }
    }

    /// Whether it is a method of a class that the store has itself, such as `dict.__init__`.
    fn is_method_of_native(&self, name: &str) -> bool {
        let class = name.rsplit_once('.').map(|(class, _)| class);
        class.is_some_and(|class| matches!(self.0.natives.get(class), Some(Native::Class { .. })))
    }

    /// The class and the fields of a value that Hermes treats as plain data.
    pub fn record(&self, value: &Val) -> Option<Record> {
        let Some(object) = value.as_object::<Instance>() else {
            return member_of_library(value);
        };
        let class = &object.class;
        let (kind, fields) = if class.is_enumeration() {
            let field = |name: &str| Some((name.to_owned(), object.field(name)?));
            (
                RecordKind::Member,
                ["_name_", "_value_"]
                    .into_iter()
                    .filter_map(field)
                    .collect(),
            )
        } else if class.is_named_tuple() {
            (RecordKind::Tuple, object.record())
        } else if class.is_record() {
            (RecordKind::Data, object.record())
        } else {
            return None;
        };
        let is_frozen = class.is_frozen();
        let class = class.name.clone();
        Some(Record {
            kind,
            class,
            is_frozen,
            fields,
        })
    }

    /// Makes such a value, also for a class outside of the gateway.
    pub fn make_record(&self, record: Record) -> Val {
        let Record {
            kind,
            class: name,
            is_frozen,
            fields,
        } = record;
        let class = self.class(&name).unwrap_or_else(|| {
            let names = fields.iter().map(|(name, _)| name.clone());
            let outside = self.0.outside.get();
            let bases = outside.map_or_default(|outside| outside.bases(&name));
            let made = Class::outside(&name, kind, is_frozen, names.collect(), bases);
            let made = Arc::new(made);
            lock(&self.0.classes).insert(name, Some(Arc::clone(&made)));
            made
        });
        if kind == RecordKind::Member
            && let [(_, name), (_, value)] = fields.as_slice()
        {
            let members = class.members(self);
            let known = members.of_name(&name.to_text());
            return known.unwrap_or_else(|| members.add(&class, &name.to_text(), value.clone()));
        }
        let object = Instance::empty(&class);
        for (name, value) in fields {
            object.set(&name, value);
        }
        Val::Object(object)
    }

    /// The name `module:path` of a class or of a function of a module.
    pub fn name_of(&self, value: &Val) -> Option<String> {
        if let Some(class) = value.as_object::<ClassObject>() {
            return Some(class.0.name.clone());
        }
        let function = value.as_object::<Function>()?;
        function.is_plain().then(|| function.name.clone())
    }

    /// Runs work as this thread, for a question of the Python program: the thread itself waits for the answer of Python
    /// at this time. The caller polls the work in another place.
    pub fn on_thread<F: Future>(
        &self,
        number: u64,
        work: F,
    ) -> impl Future<Output = F::Output> + use<F> {
        let here = Here {
            has_loop: number == LOOP_THREAD,
            thread: number,
            ..Here::default()
        };
        task::within(here, work)
    }

    /// Whether the code runs in a function without `async` on the event loop. Then nothing else can run there, and
    /// a question of the Python program needs [`World::on_thread`] with the number 1.
    pub fn is_in_step(&self) -> bool {
        task::here().is_in_step
    }

    /// Does work on the event loop, between the other work there, and waits for its result.
    pub async fn on_loop(&self, work: impl Future<Output = Result> + Send + 'static) -> Result {
        Task::start_on_loop(self, work).wait().await
    }

    /// Starts work on the event loop, also from another thread. The value is the task.
    pub fn start_on_loop(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        Val::Object(Task::start_on_loop(self, work))
    }

    /// The same for the event loop that a thread has for itself, such as the one of the MCP servers.
    pub fn start_on_loop_of(
        &self,
        thread: u64,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Val {
        Val::Object(Task::start_on_loop_of(thread, self, work))
    }

    /// The place of a thread that only the Python program has. Its number is free again when the place goes away.
    pub fn new_thread(&self) -> Place {
        Place::outside(self)
    }

    /// Tells the Python program that a thread has ended.
    pub(crate) fn end_thread(&self, number: u64) {
        if let Some(outside) = self.0.outside.get() {
            outside.end_thread(number);
        }
    }

    /// The number of the thread that the code runs on. The one of the event loop is 1.
    pub fn thread(&self) -> u64 {
        task::here().thread
    }

    /// Gives an object of a class of Hermes the object of a library that has the rest of its fields and methods.
    pub fn fill(&self, object: &Val, content: Val) {
        if let Some(object) = object.as_object::<Instance>() {
            *lock(&object.content) = Some(content);
        }
    }

    /// The entry of the lists for a method or a field of a class, or of one that it comes from.
    fn of_class(&self, class: &str, name: &str) -> Option<(String, &'static Native)> {
        let own = format!("{class}.{name}");
        if let Some(native) = self.0.natives.get(own.as_str()) {
            return Some((own, native));
        }
        self.bases(class)
            .iter()
            .find_map(|base| self.of_class(base, name))
    }

    /// `value.name`, or `None` if there is no such field.
    pub(crate) fn look<'a>(
        &'a self,
        value: &'a Val,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if let Val::Object(object) = value
                && let Some(found) = Arc::clone(object).look(name, self).await?
            {
                return Ok(Some(found));
            }
            let method = || {
                Some(Val::object(Method {
                    of: value.clone(),
                    name: name.to_owned(),
                }))
            };
            Ok(match (self.of_class(&self.class_of(value), name), value) {
                (Some((_, Native::Field(read))), _) => Some(read(value, self)?),
                (Some((_, Native::Function(_))), _) => method(),
                (_, Val::Object(object)) if object.has(name) => method(),
                (_, Val::Object(_)) if name == "__class__" => Some(self.type_of(value)),
                (_, Val::Object(_)) if name == "__call__" && builtins::can_call(value, self) => {
                    method()
                }
                (_, Val::Object(_)) => None,
                (_, other) if name == "__class__" => Some(self.type_of(other)),
                (_, other) => {
                    if types::has(other, name) {
                        method()
                    } else {
                        None
                    }
                }
            })
        })
    }

    /// `value.a.b`. An empty path is the value itself.
    pub fn get<'a>(&'a self, value: &'a Val, path: &'a str) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut value = value.clone();
            for name in path.split('.').filter(|name| !name.is_empty()) {
                let found = self.look(&value, name).await?;
                value = found.ok_or_else(|| Error::no_field(&self.class_of(&value), name))?;
            }
            Ok(value)
        })
    }

    /// `hasattr(value, name)`.
    pub async fn has(&self, value: &Val, name: &str) -> bool {
        matches!(self.look(value, name).await, Ok(Some(_)))
    }

    /// `value.name = new`.
    pub async fn set(&self, value: &Val, name: &str, new: Val) -> Result<()> {
        if self.set_through_class(value, name, &new).await? {
            return Ok(());
        }
        if self.outside(value).is_some() {
            let args = Args::new([name.into(), new]);
            return self.call(value, "__setattr__", args).await.map(drop);
        }
        if let Some(module) = value.as_object::<Library>() {
            let whole = format!("{}:{name}", module.0);
            if self.0.natives.contains_key(whole.as_str()) || self.python().is_none() {
                lock(&self.0.values).insert(whole, new);
                return Ok(());
            }
            if let Some(outside) = self.python() {
                let args = Some(Args::new([value.clone(), name.into(), new]));
                let done = outside.ask(None, "builtins:setattr", args, Form::Value, self);
                return done.await.map(drop);
            }
        }
        match value {
            Val::Object(object) if object.set(name, new) => Ok(()),
            _ => Err(Error::no_field(&self.class_of(value), name)),
        }
    }

    /// Lets a property or a descriptor of the class take the new value. The answer is whether there is one.
    pub(crate) async fn set_through_class(
        &self,
        value: &Val,
        name: &str,
        new: &Val,
    ) -> Result<bool> {
        let Some(object) = value.as_object::<Instance>() else {
            return Ok(false);
        };
        let args = Args::new([value.clone(), new.clone()]);
        if let Some(function) = object.class.setter(name, self) {
            self.call(&function, "__call__", args).await?;
        } else if let Some(field) = object.class.descriptor(name, "__set__", self) {
            self.call(&field, "__set__", args).await?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// What `for` takes from a value, all at once.
    pub fn items<'a>(&'a self, value: &'a Val) -> BoxFuture<'a, Result<Vec<Val>>> {
        Box::pin(async move {
            if let Some(items) = types::items(value) {
                return Ok(items);
            }
            if let Some(items) = value.as_object::<Items>() {
                return Ok(items.rest());
            }
            if let Some(outside) = self.outside(value) {
                let args = Some(Args::new([value.clone()]));
                let all = outside.ask(None, "builtins:list", args, Form::Value, self);
                return Ok(types::items(&all.await?).unwrap_or_default());
            }
            if let Some(object) = value.as_object::<Instance>() {
                if object.class.is_named_tuple() {
                    return Ok(object
                        .record()
                        .into_iter()
                        .map(|(_, value)| value)
                        .collect());
                }
                if let Some(content) = object.content()
                    && !object.class.has("__iter__", self)
                {
                    return self.items(&content).await;
                }
            }
            if !self.has(value, "__iter__").await {
                let text = format!(
                    "'{}' object is not iterable",
                    crate::classes::short(&self.class_of(value))
                );
                return Err(Error::new("builtins:TypeError", text));
            }
            let steps = self.call(value, "__iter__", Args::default()).await?;
            if let Some(items) = steps.as_object::<Items>() {
                return Ok(items.rest());
            }
            let mut all = Vec::new();
            while let Some(item) = self.next(&steps).await? {
                all.push(item);
            }
            Ok(all)
        })
    }

    /// `next(steps, None)`, with `None` for the end.
    pub async fn next(&self, steps: &Val) -> Result<Option<Val>> {
        if let Some(steps) = steps.as_object::<Steps>() {
            return steps.next(Ok(Val::None)).await;
        }
        match self.call(steps, "__next__", Args::default()).await {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.class() == "builtins:StopIteration" => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `iter(value)`.
    pub async fn iterator(&self, value: &Val) -> Result {
        match types::items(value) {
            Some(items) => Ok(Items::of(items)),
            None if self.has(value, "__iter__").await => {
                self.call(value, "__iter__", Args::default()).await
            }
            None => Ok(Items::of(self.items(value).await?)),
        }
    }

    /// Compares two values, as `<` and `sorted` do.
    pub async fn compare(&self, a: &Val, b: &Val) -> Result<Ordering> {
        if let Some(order) = types::order(a, b) {
            return Ok(order);
        }
        let is_less = |a: Val, b: Val| async move {
            // A number does not know its order with an amount of money, but the amount does.
            let is_turned = matches!((&a, &b), (Val::Int(_) | Val::Float(_), Val::Object(_)))
                && self.has(&b, "__gt__").await;
            let answer = if is_turned {
                self.call(&b, "__gt__", Args::new([a])).await?
            } else {
                self.call(&a, "__lt__", Args::new([b])).await?
            };
            Ok::<_, Error>(answer.is_true())
        };
        if is_less(a.clone(), b.clone()).await? {
            return Ok(Ordering::Less);
        }
        Ok(if is_less(b.clone(), a.clone()).await? {
            Ordering::Greater
        } else {
            Ordering::Equal
        })
    }

    /// `bool(value)`.
    pub async fn is_true(&self, value: &Val) -> Result<bool> {
        if let Some(object) = value.as_object::<Instance>() {
            for name in ["__bool__", "__len__"] {
                if object.class.has(name, self) {
                    return Ok(self.call(value, name, Args::default()).await?.is_true());
                }
            }
        }
        if let (Val::Object(object), Some(outside)) = (value, self.outside(value)) {
            let can_be_false = object.has("__bool__") || object.has("__len__");
            let args = Some(Args::new([value.clone()]));
            return Ok(!can_be_false
                || outside
                    .ask(None, "builtins:bool", args, Form::Value, self)
                    .await?
                    .is_true());
        }
        Ok(value.is_true())
    }

    /// `str(value)`.
    pub async fn text(&self, value: &Val) -> Result<String> {
        if self.outside(value).is_some() {
            let text = self.call(value, "__str__", Args::default()).await?;
            return Ok(text.to_text());
        }
        if let Val::Object(object) = value
            && let Some(class) = self.class(object.class())
        {
            for name in ["__str__", "__repr__"] {
                if class.has(name, self) {
                    return Ok(self.call(value, name, Args::default()).await?.to_text());
                }
            }
        }
        Ok(value.to_text())
    }

    /// The methods that each object of Python has.
    pub(crate) async fn common(&self, value: &Val, name: &str, args: Args) -> Result {
        let first = || args.items.first().cloned().unwrap_or_default();
        Ok(match name {
            "__str__" => value.to_text().into(),
            "__repr__" => value.repr().into(),
            "__bool__" => value.is_true().into(),
            "__eq__" => value.is_equal(&first()).into(),
            "__ne__" => (!value.is_equal(&first())).into(),
            "__hash__" => builtins::hash(value).into(),
            "__getattribute__" => self.get(value, args.text(0, "name")?).await?,
            "__setattr__" => {
                self.set(
                    value,
                    args.text(0, "name")?,
                    args.items.get(1).cloned().unwrap_or_default(),
                )
                .await?;
                Val::None
            }
            "__delattr__" => {
                let field = args.text(0, "name")?;
                let is_gone = matches!(value, Val::Object(object) if object.remove(field));
                if !is_gone {
                    return Err(Error::no_field(&self.class_of(value), field));
                }
                Val::None
            }
            _ => return Err(Error::no_field(&self.class_of(value), name)),
        })
    }
}

/// See [`World::caller`].
#[derive(Clone)]
pub struct Caller {
    world: World,
    here: Here,
    runtime: Handle,
}

impl Caller {
    /// `function(*args)`. It must not run on a thread of the runtime, because it blocks.
    pub fn call(&self, function: &Val, args: Args) -> Result {
        let work = self.world.call(function, "__call__", args);
        self.runtime.block_on(task::within(self.here.clone(), work))
    }
}

/// An error as the first argument of `ValueError.__init__(self, ...)`.
struct ErrorArgs(Arc<ErrorObject>);

impl ErrorArgs {
    fn of(value: &Val) -> Option<Self> {
        value.as_object::<ErrorObject>().map(Self)
    }
}

/// Wakes the thread of the event loop while it waits for a function without `async`.
struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// A type that only a reader of the code needs, such as `typing.Any`.
struct TypeName {
    text: String,
    /// The types of `A | B`.
    args: Option<Val>,
}

impl Object for TypeName {
    fn class(&self) -> &'static str {
        "typing:Any"
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.args.clone().filter(|_| name == "__args__")
    }

    fn repr(&self) -> Option<String> {
        Some(self.text.clone())
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    /// `NewType("SessionId", str)` gives back what it gets.
    fn call<'a>(
        self: Arc<Self>,
        _name: &'a str,
        mut args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move { Ok(args.items.pop().unwrap_or_default()) })
    }
}

fn from_hex(text: &str) -> Vec<u8> {
    let digit = |sign: u8| {
        char::from(sign)
            .to_digit(16)
            .and_then(|digit| u8::try_from(digit).ok())
            .unwrap_or_default()
    };
    text.as_bytes()
        .chunks(2)
        .filter_map(|pair| Some(digit(*pair.first()?) << 4 | digit(*pair.get(1)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use tokio::runtime::Runtime;

    use super::*;

    fn world() -> World {
        World::with_rules([], [], |_| None)
    }

    #[test]
    fn the_store_runs_work_on_its_event_loop() {
        let world = world();
        let own = world.clone();
        let result = world.block_on(&Runtime::new().unwrap(), async move {
            let sleep = own.name("asyncio:sleep")?;
            let first = own
                .call(&sleep, "__call__", Args::new([0.02.into(), 1.into()]))
                .await?;
            let second = own
                .call(&sleep, "__call__", Args::new([0.into(), 2.into()]))
                .await?;
            let gather = own.name("asyncio:gather")?;
            own.run(&gather, Args::new([first, second])).await
        });
        assert_eq!(result.unwrap().repr(), "[1, 2]");
    }

    #[test]
    fn a_task_that_somebody_ends_raises_the_error() {
        let world = world();
        let own = world.clone();
        let result = world.block_on(&Runtime::new().unwrap(), async move {
            let sleep = own.name("asyncio:sleep")?;
            let work = own.call(&sleep, "__call__", Args::new([60.into()])).await?;
            let wait_for = own.name("asyncio:wait_for")?;
            own.run(&wait_for, Args::new([work, 0.01.into()])).await
        });
        assert_eq!(result.unwrap_err().class(), "builtins:TimeoutError");
    }

    #[tokio::test]
    async fn a_class_of_hermes_makes_objects() {
        let world = world();
        let platform = world.look_up("gateway.config:Platform").await.unwrap();
        let telegram = world
            .call(&platform, "__call__", Args::new(["telegram".into()]))
            .await
            .unwrap();
        assert_eq!(telegram.repr(), "<Platform.TELEGRAM: 'telegram'>");
        assert!(
            telegram.is_equal(
                &world
                    .look_up("gateway.config:Platform.TELEGRAM")
                    .await
                    .unwrap()
            )
        );
    }

    #[tokio::test]
    async fn the_basic_types_have_their_methods() {
        let world = world();
        let text = world
            .call(
                &"{:>5.1f}|{!r}".into(),
                "format",
                Args::new([2.25.into(), "a".into()]),
            )
            .await
            .unwrap();
        assert_eq!(text.to_text(), "  2.2|'a'");
        let words = world
            .call(&" a  b c ".into(), "split", Args::default())
            .await
            .unwrap();
        assert_eq!(words.repr(), "['a', 'b', 'c']");
        let sorted = world.look_up("builtins:sorted").await.unwrap();
        let args = Args::new([words])
            .with("reverse", true)
            .with("key", world.look_up("builtins:len").await.unwrap());
        assert_eq!(
            world.call(&sorted, "__call__", args).await.unwrap().repr(),
            "['a', 'b', 'c']"
        );
    }
}
