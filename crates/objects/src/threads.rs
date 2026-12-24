//! `threading` and `concurrent.futures`.
//!
//! A thread of Hermes is a task on a thread of the system, one of those that tokio has for work that blocks.

use std::{
    collections::{HashMap, VecDeque},
    future, mem,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures_util::future::BoxFuture;
use tokio::{
    runtime::Handle,
    sync::{Notify, Semaphore},
    time::{sleep, timeout},
};

use crate::{
    Args, Context, Dict, Error, Names, Native, Object, Result, Val, World,
    asyncio::seconds,
    builtins::{class, work},
    classes::Instance,
    steps::Items,
    task::{self, Here, Task},
    value::lock,
};

/// The threads that live, by their number. The event loop is on number 1.
static THREADS: LazyLock<Mutex<HashMap<u64, Arc<Thread>>>> = LazyLock::new(Mutex::default);

/// The number of a thread, free again at its end. A new thread takes the lowest one.
pub struct Place {
    number: u64,
    world: World,
}

impl Place {
    pub const fn number(&self) -> u64 {
        self.number
    }

    /// The place of a thread that the Python program started.
    pub(crate) fn outside(world: &World) -> Self {
        Self::take(world, |number| {
            let thread = Thread::new(Some(format!("Python-{number}")), None, true);
            *lock(&thread.number) = Some(number);
            Arc::new(thread)
        })
    }

    fn take(world: &World, thread: impl FnOnce(u64) -> Arc<Thread>) -> Self {
        let mut threads = lock(&THREADS);
        let number = (2..u64::MAX)
            .find(|number| !threads.contains_key(number))
            .unwrap_or_default();
        threads.insert(number, thread(number));
        Self {
            number,
            world: world.clone(),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // The next thread with this number must come later.
        self.world.end_thread(self.number);
        lock(&THREADS).remove(&self.number);
    }
}

/// `threading.Thread`.
pub(crate) struct Thread {
    name: Mutex<String>,
    is_daemon: AtomicBool,
    function: Mutex<Option<(Val, Args)>>,
    /// The object of a class of Hermes that comes from `Thread`. Its `run` counts.
    owner: Mutex<Option<Val>>,
    number: Mutex<Option<u64>>,
    done: Mutex<Option<Arc<Task>>>,
    /// The values of context variables that it starts with. A thread of Python has none by itself.
    context: Mutex<Arc<Context>>,
}

impl Thread {
    fn new(name: Option<String>, function: Option<(Val, Args)>, is_daemon: bool) -> Self {
        let name = name.unwrap_or_else(|| format!("Thread-{}", crate::builtins::next_number()));
        Self {
            name: Mutex::new(name),
            is_daemon: AtomicBool::new(is_daemon),
            function: Mutex::new(function),
            owner: Mutex::default(),
            number: Mutex::default(),
            done: Mutex::default(),
            context: Mutex::default(),
        }
    }

    fn of(args: &Args) -> Self {
        let function = args.named("target").or_else(|| args.items.get(1)).cloned();
        let items = match args.named("args") {
            Some(Val::Tuple(items)) => items.to_vec(),
            Some(Val::List(items)) => items.items().clone(),
            _ => Vec::new(),
        };
        let named = match args.named("kwargs") {
            Some(Val::Dict(named)) => named
                .items()
                .iter()
                .map(|(name, value)| (name.0.to_text(), value.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let name = args.named("name").map(Val::to_text);
        let is_daemon = args.named("daemon").is_some_and(Val::is_true);
        Self::new(
            name,
            function.map(|function| (function, Args { items, named })),
            is_daemon,
        )
    }

    fn is_alive(&self) -> bool {
        lock(&self.done)
            .as_ref()
            .is_some_and(|task| task.result().is_none())
    }
}

/// Runs work on a thread of its own. The task is the one of `concurrent.futures`.
pub(crate) fn start(
    world: &World,
    thread: Arc<Thread>,
    done: Option<Arc<Task>>,
    work: impl FnOnce(World) -> BoxFuture<'static, Result> + Send + 'static,
) -> Arc<Task> {
    let task = done.unwrap_or_else(Task::of_thread);
    *lock(&thread.done) = Some(Arc::clone(&task));
    let place = Place::take(world, |number| {
        *lock(&thread.number) = Some(number);
        Arc::clone(&thread)
    });
    let here = Here {
        thread: place.number,
        ..Here::default()
    };
    let (owner, own) = (world.clone(), Arc::clone(&task));
    let context = mem::take(&mut *lock(&thread.context));
    on_a_thread(context.scope(task::within(here, async move {
        let result = work(owner.clone()).await;
        drop(place);
        own.finish(result, &owner);
    })));
    task
}

/// Does work on a thread of the system that does nothing else meanwhile. A function of Hermes can wait there for a file
/// or for another program. On a thread that has other tasks too, this can stop the clock and the network of all.
pub fn on_a_thread(work: impl Future<Output = ()> + Send + 'static) {
    let runtime = Handle::current();
    // The runtime waits at its end for such a thread. It drops this task before, so the thread ends too.
    let life = tokio::spawn(future::pending::<()>());
    tokio::task::spawn_blocking(move || {
        let end = life.abort_handle();
        runtime.block_on(async {
            tokio::select! {
                () = work => {}
                _ = life => {}
            }
        });
        end.abort();
    });
}

/// Runs a function on a thread of the event loop, with these values of context variables.
pub(crate) fn run(function: Val, args: Args, context: Arc<Context>, world: &World) -> Arc<Task> {
    let thread = Thread::new(Some("asyncio_0".to_owned()), None, true);
    *lock(&thread.context) = context;
    start(world, Arc::new(thread), None, move |world| {
        Box::pin(async move { world.call(&function, "__call__", args).await })
    })
}

/// `asyncio.run_coroutine_threadsafe(...)`: a future of a thread for work on the event loop.
pub(crate) fn from_loop(value: Val, world: &World) -> Arc<Task> {
    let future = Task::of_thread();
    let (own, owner) = (Arc::clone(&future), world.clone());
    let work = Task::start_on_loop(world, async move { owner.wait(value).await });
    let owner = world.clone();
    future.follow(&work);
    tokio::spawn(async move { own.finish(work.wait().await, &owner) });
    future
}

impl Object for Thread {
    fn class(&self) -> &'static str {
        "threading:Thread"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(lock(&self.name).as_str().into()),
            "daemon" => Some(self.is_daemon.load(Ordering::Acquire).into()),
            "ident" | "native_id" => Some((*lock(&self.number)).into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "name" => *lock(&self.name) = value.to_text(),
            "daemon" => self.is_daemon.store(value.is_true(), Ordering::Release),
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        ["start", "join", "is_alive", "run", "getName", "setDaemon"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "start" => {
                    if lock(&self.done).is_some() {
                        return Err(Error::new(
                            "builtins:RuntimeError",
                            "threads can only be started once",
                        ));
                    }
                    let owner = lock(&self.owner)
                        .take()
                        .unwrap_or_else(|| Val::Object(Arc::clone(&self) as _));
                    start(world, self, None, move |world| {
                        Box::pin(async move {
                            let result = world.call(&owner, "run", Args::default()).await;
                            if let Err(error) = &result {
                                world.log(
                                    "threading",
                                    "error",
                                    &format!("Exception in thread: {error}"),
                                );
                            }
                            result
                        })
                    });
                    Val::None
                }
                "run" => {
                    let function = lock(&self.function).take();
                    match function {
                        Some((function, args)) => world.call(&function, "__call__", args).await?,
                        None => Val::None,
                    }
                }
                "join" => {
                    let task = lock(&self.done).clone();
                    let task = task.ok_or_else(|| {
                        Error::new(
                            "builtins:RuntimeError",
                            "cannot join thread before it is started",
                        )
                    })?;
                    within(seconds(args.get(0, "timeout")), task.wait()).await;
                    Val::None
                }
                "is_alive" => self.is_alive().into(),
                "getName" => lock(&self.name).as_str().into(),
                "setDaemon" => Val::None,
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        let state = if self.is_alive() {
            "started"
        } else {
            "stopped"
        };
        Some(format!("<Thread({}, {state})>", lock(&self.name)))
    }
}

/// Waits until the work ends or the time is over. `None` means that the time was over.
async fn within<T>(limit: Option<Duration>, work: impl Future<Output = T>) -> Option<T> {
    match limit {
        Some(limit) => timeout(limit, work).await.ok(),
        None => Some(work.await),
    }
}

/// `threading.Lock` and `threading.Semaphore`.
struct Gate {
    class: &'static str,
    places: Semaphore,
    limit: usize,
}

impl Gate {
    fn of(class: &'static str, count: usize) -> Val {
        Val::object(Self {
            class,
            places: Semaphore::new(count),
            limit: count,
        })
    }
}

/// The arguments of `acquire(blocking=True, timeout=-1)`. The value is `None` for a wait without an end.
fn patience(args: &Args) -> Option<Duration> {
    if args
        .get(0, "blocking")
        .is_some_and(|value| !value.is_true())
    {
        return Some(Duration::ZERO);
    }
    let limit = args
        .get(1, "timeout")
        .filter(|limit| limit.number().is_some_and(|limit| limit >= 0.0));
    seconds(limit)
}

impl Object for Gate {
    fn class(&self) -> &'static str {
        self.class
    }

    fn has(&self, name: &str) -> bool {
        [
            "acquire",
            "release",
            "locked",
            "__enter__",
            "__exit__",
            "acquire_lock",
            "release_lock",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "acquire" | "__enter__" => {
                    let limit = if name == "acquire" {
                        patience(&args)
                    } else {
                        None
                    };
                    let place = match limit {
                        Some(limit) if limit.is_zero() => self.places.try_acquire().ok(),
                        limit => within(limit, self.places.acquire())
                            .await
                            .and_then(std::result::Result::ok),
                    };
                    let is_in = place.is_some();
                    if let Some(place) = place {
                        place.forget();
                    }
                    is_in.into()
                }
                "release" | "__exit__" => {
                    let is_full = self.places.available_permits() >= self.limit;
                    if is_full && self.class == "threading:Lock" {
                        return Err(Error::new("builtins:RuntimeError", "release unlocked lock"));
                    }
                    if is_full && self.class == "threading:BoundedSemaphore" {
                        return Err(Error::new(
                            "builtins:ValueError",
                            "Semaphore released too many times",
                        ));
                    }
                    let count = args
                        .get(0, "n")
                        .and_then(Val::int)
                        .and_then(|count| usize::try_from(count).ok());
                    self.places.add_permits(if name == "release" {
                        count.unwrap_or(1)
                    } else {
                        1
                    });
                    Val::None
                }
                "locked" => (self.places.available_permits() == 0).into(),
                _ => return Err(Error::no_field(self.class, name)),
            })
        })
    }
}

const NAMED_LOCK: &str = "persistence.core.io_guard:MemoryLock";

/// `persistence.core.io_guard.MemoryLock`: a lock with a name, around another lock. The one of Hermes also writes down
/// who has it, for a test that looks for slow work under a lock.
struct NamedLock {
    name: String,
    inner: Val,
}

impl Object for NamedLock {
    fn class(&self) -> &'static str {
        NAMED_LOCK
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "_inner" => Some(self.inner.clone()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["__enter__", "__exit__", "acquire", "locked", "release"].contains(&name)
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<MemoryLock {} {}>", self.name, self.inner.repr()))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__enter__" => world.call(&self.inner, "acquire", args).await,
                "__exit__" => world.call(&self.inner, "release", Args::default()).await,
                "acquire" | "locked" | "release" => world.call(&self.inner, name, args).await,
                _ => world.common(&Val::Object(self), name, args).await,
            }
        })
    }
}

/// `threading.RLock`: the thread that has it can take it again.
#[derive(Default)]
struct OwnGate {
    /// The thread and how many times it took the lock.
    owner: Mutex<Option<(u64, usize)>>,
    free: Notify,
}

impl OwnGate {
    fn try_acquire(&self) -> bool {
        let me = task::here().thread;
        let mut owner = lock(&self.owner);
        match &mut *owner {
            Some((thread, count)) if *thread == me => *count += 1,
            Some(_) => return false,
            None => *owner = Some((me, 1)),
        }
        true
    }

    async fn acquire(&self, limit: Option<Duration>) -> bool {
        let work = async {
            loop {
                let free = self.free.notified();
                if self.try_acquire() {
                    return;
                }
                free.await;
            }
        };
        if limit.is_some_and(|limit| limit.is_zero()) {
            return self.try_acquire();
        }
        within(limit, work).await.is_some()
    }

    fn release(&self) -> Result<()> {
        let me = task::here().thread;
        let mut owner = lock(&self.owner);
        match &mut *owner {
            Some((thread, 1)) if *thread == me => *owner = None,
            Some((thread, count)) if *thread == me => {
                *count -= 1;
                return Ok(());
            }
            _ => {
                return Err(Error::new(
                    "builtins:RuntimeError",
                    "cannot release un-acquired lock",
                ));
            }
        }
        drop(owner);
        self.free.notify_waiters();
        Ok(())
    }
}

impl Object for OwnGate {
    fn class(&self) -> &'static str {
        "threading:RLock"
    }

    fn has(&self, name: &str) -> bool {
        [
            "acquire",
            "release",
            "locked",
            "__enter__",
            "__exit__",
            "_is_owned",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "acquire" => self.acquire(patience(&args)).await.into(),
                "__enter__" => self.acquire(None).await.into(),
                "release" | "__exit__" => {
                    self.release()?;
                    Val::None
                }
                "locked" => lock(&self.owner).is_some().into(),
                "_is_owned" => lock(&self.owner)
                    .is_some_and(|(thread, _)| thread == task::here().thread)
                    .into(),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

/// `threading.Event`.
#[derive(Default)]
struct Event {
    is_set: AtomicBool,
    changed: Notify,
}

impl Object for Event {
    fn class(&self) -> &'static str {
        "threading:Event"
    }

    fn has(&self, name: &str) -> bool {
        ["set", "clear", "is_set", "wait"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "set" => {
                    self.is_set.store(true, Ordering::Release);
                    self.changed.notify_waiters();
                    Val::None
                }
                "clear" => {
                    self.is_set.store(false, Ordering::Release);
                    Val::None
                }
                "is_set" => self.is_set.load(Ordering::Acquire).into(),
                "wait" => {
                    let changed = self.changed.notified();
                    let is_set = self.is_set.load(Ordering::Acquire)
                        || within(seconds(args.get(0, "timeout")), changed)
                            .await
                            .is_some();
                    is_set.into()
                }
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

/// `threading.Condition`.
struct Condition {
    gate: Val,
    waiting: Mutex<VecDeque<Arc<Notify>>>,
}

impl Condition {
    async fn wait(&self, limit: Option<Duration>, world: &World) -> Result<bool> {
        let woken = Arc::new(Notify::new());
        lock(&self.waiting).push_back(Arc::clone(&woken));
        world.call(&self.gate, "release", Args::default()).await?;
        let is_woken = within(limit, woken.notified()).await.is_some();
        lock(&self.waiting).retain(|other| !Arc::ptr_eq(other, &woken));
        world.call(&self.gate, "acquire", Args::default()).await?;
        Ok(is_woken)
    }
}

impl Object for Condition {
    fn class(&self) -> &'static str {
        "threading:Condition"
    }

    fn has(&self, name: &str) -> bool {
        [
            "acquire",
            "release",
            "__enter__",
            "__exit__",
            "wait",
            "wait_for",
            "notify",
            "notify_all",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "wait" => self
                    .wait(seconds(args.get(0, "timeout")), world)
                    .await?
                    .into(),
                "wait_for" => {
                    let test = args.need(0, "predicate")?;
                    let end = seconds(args.get(1, "timeout"))
                        .map(|limit| tokio::time::Instant::now() + limit);
                    loop {
                        let value = world.call(test, "__call__", Args::default()).await?;
                        let left = end
                            .map(|end| end.saturating_duration_since(tokio::time::Instant::now()));
                        if world.is_true(&value).await? || left.is_some_and(|left| left.is_zero()) {
                            return Ok(value);
                        }
                        self.wait(left, world).await?;
                    }
                }
                "notify" | "notify_all" => {
                    let count = args
                        .get(0, "n")
                        .and_then(Val::int)
                        .and_then(|count| usize::try_from(count).ok())
                        .unwrap_or(1);
                    let mut waiting = lock(&self.waiting);
                    let count = if name == "notify" {
                        count.min(waiting.len())
                    } else {
                        waiting.len()
                    };
                    waiting.drain(..count).for_each(|one| one.notify_one());
                    Val::None
                }
                _ => return world.call(&self.gate, name, args).await,
            })
        })
    }
}

/// `threading.local`: each thread has its own `__dict__`.
#[derive(Default)]
struct Local(Mutex<HashMap<u64, Arc<Dict>>>);

impl Local {
    /// The fields that this thread sees.
    fn own(&self) -> Arc<Dict> {
        Arc::clone(lock(&self.0).entry(task::here().thread).or_default())
    }
}

impl Object for Local {
    fn class(&self) -> &'static str {
        "threading:local"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let own = self.own();
        if name == "__dict__" {
            return Some(Val::Dict(own));
        }
        own.get(name)
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.own().put(name, value);
        true
    }

    fn remove(&self, name: &str) -> bool {
        let own = self.own();
        let is_gone = own.items().shift_remove(&crate::Key::from(name)).is_some();
        is_gone
    }
}

/// `threading.Timer`.
struct Timer {
    delay: Duration,
    function: Val,
    args: Args,
    thread: Arc<Thread>,
    stop: Notify,
    is_stopped: AtomicBool,
}

impl Object for Timer {
    fn class(&self) -> &'static str {
        "threading:Timer"
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.thread.get(name)
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.thread.set(name, value)
    }

    fn has(&self, name: &str) -> bool {
        ["start", "cancel", "join", "is_alive"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "start" => {
                    let thread = Arc::clone(&self.thread);
                    start(world, thread, None, move |world| {
                        Box::pin(async move {
                            let stop = self.stop.notified();
                            tokio::select! {
                                () = sleep(self.delay) => {}
                                () = stop => {}
                            }
                            if self.is_stopped.load(Ordering::Acquire) {
                                return Ok(Val::None);
                            }
                            world
                                .call(&self.function, "__call__", self.args.clone())
                                .await
                        })
                    });
                    Ok(Val::None)
                }
                "cancel" => {
                    self.is_stopped.store(true, Ordering::Release);
                    self.stop.notify_waiters();
                    Ok(Val::None)
                }
                _ => Arc::clone(&self.thread).call(name, args, world).await,
            }
        })
    }
}

/// `concurrent.futures.ThreadPoolExecutor`.
struct Pool {
    places: Arc<Semaphore>,
    prefix: String,
    is_closed: AtomicBool,
    jobs: Mutex<Vec<Weak<Task>>>,
}

impl Pool {
    fn submit(&self, function: Val, args: Args, world: &World) -> Result<Arc<Task>> {
        if self.is_closed.load(Ordering::Acquire) {
            return Err(Error::new(
                "builtins:RuntimeError",
                "cannot schedule new futures after shutdown",
            ));
        }
        let future = Task::of_thread();
        let mut jobs = lock(&self.jobs);
        jobs.retain(|job| job.strong_count() > 0);
        jobs.push(Arc::downgrade(&future));
        drop(jobs);
        let (own, places) = (Arc::clone(&future), Arc::clone(&self.places));
        let thread = Arc::new(Thread::new(Some(format!("{}_0", self.prefix)), None, true));
        start(world, thread, Some(Arc::clone(&future)), move |world| {
            Box::pin(async move {
                let _place = places.acquire_owned().await;
                // Somebody can end it before its turn.
                if !own.begin() {
                    return Err(task::cancelled());
                }
                world.call(&function, "__call__", args).await
            })
        });
        Ok(future)
    }
}

impl Object for Pool {
    fn class(&self) -> &'static str {
        "concurrent.futures.thread:ThreadPoolExecutor"
    }

    fn has(&self, name: &str) -> bool {
        ["submit", "map", "shutdown", "__enter__", "__exit__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "submit" => {
                    let function = args.items.remove(0);
                    Val::Object(self.submit(function, args, world)?)
                }
                "map" => {
                    let function = args.items.remove(0);
                    let mut jobs = Vec::new();
                    let pairs =
                        crate::types::Lazy::of("zip", Val::None, &args.items, 0, world).await?;
                    for pair in world.items(&pairs).await? {
                        jobs.push(self.submit(
                            function.clone(),
                            Args::new(world.items(&pair).await?),
                            world,
                        )?);
                    }
                    let mut results = Vec::with_capacity(jobs.len());
                    for job in jobs {
                        results.push(job.wait().await?);
                    }
                    Items::of(results)
                }
                "__enter__" => Val::Object(self),
                // "shutdown" and "__exit__"
                _ => {
                    self.is_closed.store(true, Ordering::Release);
                    let jobs: Vec<_> = lock(&self.jobs).iter().filter_map(Weak::upgrade).collect();
                    if args.named("cancel_futures").is_some_and(Val::is_true) {
                        for job in &jobs {
                            job.cancel(world);
                        }
                    }
                    if name == "__exit__" || args.get(0, "wait").is_none_or(Val::is_true) {
                        for job in jobs {
                            job.wait().await.ok();
                        }
                    }
                    Val::None
                }
            })
        })
    }
}

/// `concurrent.futures.wait` and `as_completed` need the futures in the order of their end.
async fn as_completed(tasks: Vec<Arc<Task>>, limit: Option<Duration>) -> Vec<Arc<Task>> {
    let mut waits = futures_util::stream::FuturesUnordered::new();
    for task in tasks {
        waits.push(async move {
            task.wait().await.ok();
            task
        });
    }
    let mut done = Vec::new();
    within(limit, async {
        while let Some(task) = futures_util::StreamExt::next(&mut waits).await {
            done.push(task);
        }
    })
    .await;
    done
}

fn count(args: &Args, usual: usize) -> usize {
    args.get(0, "value")
        .and_then(Val::int)
        .map_or(usual, |count| usize::try_from(count).unwrap_or_default())
}

/// The thread that the function runs on, also the one of the event loop.
fn current() -> Val {
    let number = task::here().thread;
    let mut threads = lock(&THREADS);
    let thread = threads.entry(number).or_insert_with(|| {
        let thread = Thread::new(Some("MainThread".to_owned()), None, false);
        *lock(&thread.number) = Some(number);
        Arc::new(thread)
    });
    Val::Object(Arc::clone(thread) as _)
}

fn main_thread() -> Val {
    let mut threads = lock(&THREADS);
    let thread = threads.entry(task::LOOP_THREAD).or_insert_with(|| {
        let thread = Thread::new(Some("MainThread".to_owned()), None, false);
        *lock(&thread.number) = Some(task::LOOP_THREAD);
        Arc::new(thread)
    });
    Val::Object(Arc::clone(thread) as _)
}

pub(crate) const NAMES: Names = &[
    (
        NAMED_LOCK,
        class!([], |args, _| {
            let name = args.text(0, "name")?.to_owned();
            let inner = args.get(1, "inner").cloned();
            let inner = inner.unwrap_or_else(|| Gate::of("threading:Lock", 1));
            Ok(Val::object(NamedLock { name, inner }))
        }),
    ),
    (
        "threading:Lock",
        class!([], |_, _| Ok(Gate::of("threading:Lock", 1))),
    ),
    (
        "threading:Semaphore",
        class!([], |args, _| Ok(Gate::of(
            "threading:Semaphore",
            count(&args, 1)
        ))),
    ),
    (
        "threading:BoundedSemaphore",
        class!(["threading:Semaphore"], |args, _| Ok(Gate::of(
            "threading:BoundedSemaphore",
            count(&args, 1)
        ))),
    ),
    // The class of `threading.Lock` says this name of itself.
    ("_thread:lock", Native::Same("threading:Lock")),
    (
        "threading:RLock",
        class!([], |_, _| Ok(Val::object(OwnGate::default()))),
    ),
    (
        "threading:Event",
        class!([], |_, _| Ok(Val::object(Event::default()))),
    ),
    (
        "threading:Condition",
        class!([], |args, _| {
            let gate = args
                .get(0, "lock")
                .cloned()
                .unwrap_or_else(|| Val::object(OwnGate::default()));
            Ok(Val::object(Condition {
                gate,
                waiting: Mutex::default(),
            }))
        }),
    ),
    (
        "threading:local",
        class!([], |_, _| Ok(Val::object(Local::default()))),
    ),
    // A function of the agent that only the gateway needs here. The thread works for the gateway, so it is one of Rust.
    (
        "agent.memory_provider:spawn_context_thread",
        work!(|args, _| {
            let target = args.need(0, "target")?.clone();
            let args = args.with("target", target);
            let thread = Thread::of(&args);
            *lock(&thread.context) = Context::copy();
            Ok(Val::object(thread))
        }),
    ),
    (
        "threading:Thread",
        class!([], |args, _| Ok(Val::object(Thread::of(&args)))),
    ),
    (
        "threading:Thread.__init__",
        work!(|mut args, _| {
            let object = args.items.remove(0);
            let thread = Thread::of(&args);
            *lock(&thread.owner) = Some(object.clone());
            if let Some(object) = object.as_object::<Instance>() {
                *lock(&object.content) = Some(Val::object(thread));
            }
            Ok(Val::None)
        }),
    ),
    (
        "threading:Timer",
        class!(["threading:Thread"], |args, _| {
            let thread = Arc::new(Thread::new(None, None, false));
            let items = match args.get(2, "args") {
                Some(Val::List(items)) => items.items().clone(),
                Some(Val::Tuple(items)) => items.to_vec(),
                _ => Vec::new(),
            };
            let delay = seconds(args.get(0, "interval")).unwrap_or_default();
            let function = args.need(1, "function")?.clone();
            Ok(Val::object(Timer {
                delay,
                function,
                args: Args::new(items),
                thread,
                stop: Notify::new(),
                is_stopped: AtomicBool::new(false),
            }))
        }),
    ),
    ("threading:current_thread", work!(|_, _| Ok(current()))),
    ("threading:main_thread", work!(|_, _| Ok(main_thread()))),
    (
        "threading:get_ident",
        work!(|_, _| Ok(task::here().thread.into())),
    ),
    (
        "threading:get_native_id",
        work!(|_, _| Ok(task::here().thread.into())),
    ),
    (
        "threading:enumerate",
        work!(|_, _| {
            main_thread();
            Ok(lock(&THREADS)
                .values()
                .map(|thread| Val::Object(Arc::clone(thread) as _))
                .collect())
        }),
    ),
    (
        "threading:active_count",
        work!(|_, _| {
            main_thread();
            Ok(lock(&THREADS).len().into())
        }),
    ),
    (
        "concurrent.futures:Future",
        class!([], |_, _| Ok(Val::Object(Task::of_thread()))),
    ),
    (
        "concurrent.futures._base:Future",
        Native::Same("concurrent.futures:Future"),
    ),
    (
        "concurrent.futures._base:Executor",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::None) }),
        },
    ),
    (
        "concurrent.futures.thread:ThreadPoolExecutor",
        class!(["concurrent.futures._base:Executor"], |args, _| {
            let count = args
                .get(0, "max_workers")
                .and_then(Val::int)
                .and_then(|count| usize::try_from(count).ok())
                .unwrap_or(32);
            let prefix = args
                .get(1, "thread_name_prefix")
                .map_or_else(|| "ThreadPoolExecutor-0".to_owned(), Val::to_text);
            Ok(Val::object(Pool {
                places: Arc::new(Semaphore::new(count)),
                prefix,
                is_closed: AtomicBool::new(false),
                jobs: Mutex::default(),
            }))
        }),
    ),
    (
        "concurrent.futures:ThreadPoolExecutor",
        Native::Same("concurrent.futures.thread:ThreadPoolExecutor"),
    ),
    (
        "concurrent.futures._base:as_completed",
        Native::Same("concurrent.futures:as_completed"),
    ),
    (
        "concurrent.futures:as_completed",
        work!(|args, world| {
            let tasks: Vec<_> = world
                .items(args.need(0, "fs")?)
                .await?
                .iter()
                .filter_map(Val::as_object::<Task>)
                .collect();
            let count = tasks.len();
            let done = as_completed(tasks, seconds(args.get(1, "timeout"))).await;
            if done.len() < count {
                return Err(Error::new(
                    "builtins:TimeoutError",
                    format!("{} (of {count}) futures unfinished", count - done.len()),
                ));
            }
            Ok(Items::of(
                done.into_iter().map(|task| Val::Object(task)).collect(),
            ))
        }),
    ),
];
