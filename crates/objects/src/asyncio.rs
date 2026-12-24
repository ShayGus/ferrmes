//! `asyncio`: the event loop, its locks and its queues.

use std::{
    collections::VecDeque,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures_util::future::{BoxFuture, poll_fn, select_all};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::{Notify, Semaphore},
    time::{Instant as TokioInstant, sleep, sleep_until},
};

use crate::{
    Args, Error, Form, Names, Native, Object, Result, Val, World,
    builtins::{class, work},
    classes::Instance,
    task::{self, Cancel, Coroutine, Here, Task, at_the_end_of_a_task_stop, cancelled},
    threads,
    value::{Set, lock},
};

/// The start of the clock of the loop.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

pub(crate) fn clock() -> f64 {
    // A clock that starts at 0 would look like "never" in Hermes.
    START.elapsed().as_secs_f64() + 1000.0
}

/// About 30 years.
pub(crate) const FOREVER: Duration = Duration::from_hours(262_800);

pub(crate) fn seconds(value: Option<&Val>) -> Option<Duration> {
    Some(Duration::try_from_secs_f64(value?.number()?.max(0.0)).unwrap_or(FOREVER))
}

fn first(args: &Args) -> Val {
    args.items.first().cloned().unwrap_or_default()
}

fn timed_out() -> Error {
    Error::with_args("builtins:TimeoutError", Vec::new())
}

/// Lets all others work that wait for their turn.
async fn give_way() {
    let mut is_second = false;
    poll_fn(|context| {
        if std::mem::replace(&mut is_second, true) {
            return std::task::Poll::Ready(());
        }
        context.waker().wake_by_ref();
        std::task::Poll::Pending
    })
    .await;
}

/// `asyncio.ensure_future(value)`.
fn task_of(value: Val, world: &World) -> Arc<Task> {
    if let Some(task) = value.as_object::<Task>() {
        return task;
    }
    let owner = world.clone();
    Task::start(world, async move { owner.wait(value).await })
}

/// `safe_schedule_threadsafe` of Hermes: starts async work on the event loop from another thread. Without an event loop,
/// the work ends unused and the answer is `None`.
async fn schedule(args: Args, world: &World) -> Result {
    let (work, event_loop) = (args.need(0, "coro")?, args.need(1, "loop")?);
    if !event_loop.is_none() {
        return Ok(Val::Object(threads::from_loop(work.clone(), world)));
    }
    if world.has(work, "close").await {
        world.call(work, "close", Args::default()).await?;
    }
    let text = args.named("log_message").map_or_else(
        || "Failed to schedule coroutine on loop".to_owned(),
        Val::to_text,
    );
    let level = args.named("log_level").cloned().unwrap_or(10.into());
    let logger = match args.named("logger").filter(|logger| !logger.is_none()) {
        Some(logger) => logger.clone(),
        None => {
            let name = Args::new(["agent.async_utils".into()]);
            world
                .call(&world.name("logging:getLogger")?, "__call__", name)
                .await?
        }
    };
    let line = [level, "%s: %s".into(), text.into(), "loop is None".into()];
    world.call(&logger, "log", Args::new(line)).await?;
    Ok(Val::None)
}

/// Waits for a task that works on also when nobody waits for it any more.
async fn look_at(task: Arc<Task>) -> Result {
    at_the_end_of_a_task_stop(async move { task.wait().await }).await
}

/// `asyncio.wait_for(value, limit)`.
async fn wait_for(value: Val, limit: Option<Duration>, world: &World) -> Result {
    let Some(limit) = limit else {
        return world.wait(value).await;
    };
    if limit.is_zero() {
        let task = task_of(value, world);
        if task.result().is_none() {
            task.cancel(world);
        }
        return match task.wait().await {
            Err(error) if error.class() == "asyncio.exceptions:CancelledError" => Err(timed_out()),
            result => result,
        };
    }
    let here = task::here();
    let inner = Arc::<Cancel>::default();
    let place = Here {
        cancel: Arc::clone(&inner),
        ..here.clone()
    };
    let mut work = Box::pin(task::within(place, world.wait(value)));
    let mut timer = Box::pin(sleep(limit));
    let mut asked = Box::pin(here.cancel.asked());
    tokio::select! {
        biased;
        result = &mut work => return result,
        () = &mut asked => {
            inner.ask();
            return work.await;
        }
        () = &mut timer => inner.ask(),
    }
    match work.await {
        Err(error) if error.class() == "asyncio.exceptions:CancelledError" => Err(timed_out()),
        result => result,
    }
}

/// `asyncio.gather(...)`. The work starts at once.
fn gather(args: Args, world: &World) -> Val {
    let keep_errors = args.named("return_exceptions").is_some_and(Val::is_true);
    let tasks: Vec<_> = args
        .items
        .into_iter()
        .map(|value| task_of(value, world))
        .collect();
    if tasks.is_empty() {
        let done = Task::empty();
        done.finish(Ok(Val::List(Arc::default())), world);
        return Val::Object(done);
    }
    let owner = world.clone();
    Val::Object(Task::start_without_stop(world, async move {
        let here = task::here();
        let mut asked = Box::pin(here.cancel.asked());
        let mut is_asked = false;
        let mut open = tasks.clone();
        while !open.is_empty() {
            tokio::select! {
                biased;
                _ = select_all(open.iter().map(|task| Box::pin(task.wait()))) => {}
                () = &mut asked, if !is_asked => {
                    is_asked = true;
                    for task in &tasks {
                        task.cancel(&owner);
                    }
                    continue;
                }
            }
            let (done, left) = open
                .into_iter()
                .partition::<Vec<_>, _>(|task| task.result().is_some());
            open = left;
            let broken = done.iter().find_map(|task| task.result()?.err());
            if let Some(error) = broken.filter(|_| !keep_errors && !is_asked) {
                return Err(error);
            }
        }
        if is_asked {
            return Err(cancelled());
        }
        let all = tasks.iter().filter_map(|task| task.result());
        Ok(all.map(|result| result.unwrap_or_else(Val::from)).collect())
    }))
}

/// `asyncio.wait(tasks, timeout=..., return_when=...)`.
async fn wait(args: Args, world: &World) -> Result {
    let mut tasks = Vec::new();
    for value in world.items(&first(&args)).await? {
        tasks.push(task_of(value, world));
    }
    if tasks.is_empty() {
        return Err(Error::new(
            "builtins:ValueError",
            "Set of Tasks/Futures is empty.",
        ));
    }
    let limit = seconds(args.named("timeout"));
    let when = args.named("return_when").map_or_default(Val::to_text);
    let is_enough = |tasks: &[Arc<Task>]| {
        let mut results = tasks.iter().map(|task| task.result());
        match when.as_str() {
            "FIRST_COMPLETED" => results.any(|result| result.is_some()),
            "FIRST_EXCEPTION" => {
                let results: Vec<_> = results.collect();
                let is_broken = |result: &Option<Result>| matches!(result, Some(Err(error)) if error.class() != "asyncio.exceptions:CancelledError");
                results.iter().any(is_broken) || results.iter().all(Option::is_some)
            }
            _ => results.all(|result| result.is_some()),
        }
    };
    let ended = async {
        while !is_enough(&tasks) {
            let open = tasks.iter().filter(|task| task.result().is_none());
            select_all(open.map(|task| Box::pin(task.wait())))
                .await
                .0
                .ok();
        }
    };
    match limit {
        Some(limit) => tokio::time::timeout(limit, ended).await.unwrap_or_default(),
        None => ended.await,
    }
    let (done, open): (Vec<_>, Vec<_>) =
        tasks.into_iter().partition(|task| task.result().is_some());
    let set = |tasks: Vec<Arc<Task>>| {
        let items = tasks
            .into_iter()
            .map(|task| (Val::Object(task).into(), Val::None))
            .collect();
        Val::Set(Arc::new(Set::new(items, false)))
    };
    Ok(Val::tuple([set(done), set(open)]))
}

/// The event loop as a value. There is only one.
pub(crate) struct Loop {
    handler: Mutex<Val>,
}

/// `loop.call_soon` and `loop.call_later` give it.
struct Handle {
    is_cancelled: AtomicBool,
    when: f64,
}

impl Object for Handle {
    fn class(&self) -> &'static str {
        "asyncio:TimerHandle"
    }

    fn has(&self, name: &str) -> bool {
        ["cancel", "cancelled", "when"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "cancel" => {
                    self.is_cancelled.store(true, Ordering::Release);
                    Val::None
                }
                "cancelled" => self.is_cancelled.load(Ordering::Acquire).into(),
                "when" => self.when.into(),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

fn call_after(delay: Duration, mut args: Args, world: &World) -> Val {
    let function = if args.items.is_empty() {
        Val::None
    } else {
        args.items.remove(0)
    };
    args.named.retain(|(name, _)| name != "context");
    let handle = Arc::new(Handle {
        is_cancelled: AtomicBool::new(false),
        when: clock() + delay.as_secs_f64(),
    });
    let (own, owner) = (Arc::clone(&handle), world.clone());
    let end = TokioInstant::now().checked_add(delay);
    Task::start_quiet(world, async move {
        match end {
            _ if delay.is_zero() => {}
            Some(end) => sleep_until(end).await,
            None => std::future::pending().await,
        }
        if !own.is_cancelled.load(Ordering::Acquire)
            && let Err(error) = owner.call(&function, "__call__", args).await
        {
            tracing::error!(%error, "a function of the event loop broke");
        }
    });
    Val::Object(handle)
}

const LOOP: [&str; 29] = [
    "create_task",
    "create_future",
    "call_soon",
    "call_soon_threadsafe",
    "call_later",
    "call_at",
    "time",
    "run_in_executor",
    "is_running",
    "is_closed",
    "stop",
    "close",
    "add_signal_handler",
    "remove_signal_handler",
    "set_exception_handler",
    "get_exception_handler",
    "call_exception_handler",
    "default_exception_handler",
    "get_debug",
    "set_debug",
    "run_until_complete",
    "shutdown_asyncgens",
    "shutdown_default_executor",
    "set_default_executor",
    "get_task_factory",
    "set_task_factory",
    "run_forever",
    "__eq__",
    "__hash__",
];

impl Object for Loop {
    fn class(&self) -> &'static str {
        "asyncio.events:AbstractEventLoop"
    }

    fn has(&self, name: &str) -> bool {
        LOOP.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "create_task" => return create_task(&args, world),
                "create_future" => Val::Object(Task::empty()),
                "call_soon" | "call_soon_threadsafe" => call_after(Duration::ZERO, args, world),
                "call_later" | "call_at" => {
                    let number = if args.items.is_empty() {
                        0.0
                    } else {
                        args.items.remove(0).number().unwrap_or_default()
                    };
                    let delay = if name == "call_at" {
                        number - clock()
                    } else {
                        number
                    };
                    call_after(
                        seconds(Some(&delay.into())).unwrap_or_default(),
                        args,
                        world,
                    )
                }
                "time" => clock().into(),
                "run_in_executor" => {
                    let executor = args.items.remove(0);
                    if !executor.is_none() {
                        let future = world.call(&executor, "submit", args).await?;
                        return Ok(Val::Object(wrap(&future, world)));
                    }
                    let function = args.items.remove(0);
                    Val::Object(wrap(
                        &Val::Object(threads::run(function, args, Arc::default(), world)),
                        world,
                    ))
                }
                "is_running" => true.into(),
                "is_closed" | "get_debug" => false.into(),
                "run_until_complete" => return world.wait(first(&args)).await,
                "get_exception_handler" => lock(&self.handler).clone(),
                "set_exception_handler" => {
                    *lock(&self.handler) = first(&args);
                    Val::None
                }
                "call_exception_handler" | "default_exception_handler" => {
                    let handler = lock(&self.handler).clone();
                    if handler.is_none() || name.starts_with("default") {
                        let text = match first(&args) {
                            Val::Dict(fields) => {
                                fields.get("message").unwrap_or_default().to_text()
                            }
                            other => other.to_text(),
                        };
                        world.log("asyncio", "error", &text);
                        return Ok(Val::None);
                    }
                    world
                        .call(
                            &handler,
                            "__call__",
                            Args::new([Val::Object(self), first(&args)]),
                        )
                        .await?
                }
                "add_signal_handler" => {
                    add_signal_handler(args, world).await?;
                    Val::None
                }
                "remove_signal_handler" => {
                    let number = signal_number(&args)?;
                    let was_there = forget_signal(number);
                    if was_there {
                        let usual = if number == SIGINT {
                            "signal:default_int_handler"
                        } else {
                            "signal:SIG_DFL"
                        };
                        set_signal(number, usual, world).await?;
                    }
                    was_there.into()
                }
                "shutdown_asyncgens" | "shutdown_default_executor" => {
                    world.later(async { Ok(Val::None) })
                }
                _ => Val::None,
            })
        })
    }
}

const SIGINT: i128 = 2;

/// What `signal.signal` runs for a signal that the event loop has.
const NO_WORK: &str = "asyncio.unix_events:_sighandler_noop";

/// The function for each signal.
static HANDLERS: Mutex<Vec<(i128, (Val, Args))>> = Mutex::new(Vec::new());

/// The signals that a task of the event loop waits for.
static KNOWN: Mutex<Vec<i128>> = Mutex::new(Vec::new());

/// `signal.signal(number, handler)`. The event loop and this function share one place for each signal, and the last one
/// wins.
async fn set_signal(number: i128, handler: &str, world: &World) -> Result<()> {
    if !world.is_native("signal:signal") {
        return Ok(());
    }
    let args = Args::new([number.into(), world.name(handler)?]);
    let set = world.name("signal:signal")?;
    world.call(&set, "__call__", args).await.map(drop)
}

/// The number of a signal. `signal.SIGTERM` is a member of an enumeration of whole numbers.
fn signal_number(args: &Args) -> Result<i128> {
    let number = match args.need(0, "sig")? {
        Val::Object(member) => member.key().and_then(|value| value.int()),
        number => number.int(),
    };
    number.ok_or_else(|| Error::new("builtins:TypeError", "sig must be an int"))
}

/// Takes the function for the signal away. Returns whether there was one.
fn forget_signal(number: i128) -> bool {
    let mut handlers = lock(&HANDLERS);
    let before = handlers.len();
    handlers.retain(|(known, _)| *known != number);
    handlers.len() < before
}

async fn add_signal_handler(mut args: Args, world: &World) -> Result<()> {
    let number = signal_number(&args)?;
    let function = args.need(1, "callback")?.clone();
    args.items.drain(..2);
    set_signal(number, NO_WORK, world).await?;
    forget_signal(number);
    lock(&HANDLERS).push((number, (function, args)));
    let mut known = lock(&KNOWN);
    if known.contains(&number) {
        return Ok(());
    }
    known.push(number);
    drop(known);
    let kind = SignalKind::from_raw(i32::try_from(number).unwrap_or_default());
    let mut signals =
        signal(kind).map_err(|error| Error::new("builtins:RuntimeError", error.to_string()))?;
    let owner = world.clone();
    Task::start_quiet(world, async move {
        while signals.recv().await.is_some() {
            let handler = lock(&HANDLERS)
                .iter()
                .find(|(known, _)| *known == number)
                .map(|(_, handler)| handler.clone());
            let Some((function, args)) = handler else {
                continue;
            };
            if let Err(error) = owner.call(&function, "__call__", args).await {
                tracing::error!(%error, "the function for a signal broke");
            }
        }
    });
    Ok(())
}

fn create_task(args: &Args, world: &World) -> Result {
    let task = task_of(args.need(0, "coro")?.clone(), world);
    if let Some(name) = args.named("name") {
        task.rename(&name.to_text());
    }
    Ok(Val::Object(task))
}

/// A future of the event loop for one of a thread. A thread of the Python program gives a future of Python, and the
/// event loop there waits for it.
fn wrap(future: &Val, world: &World) -> Arc<Task> {
    let Some(source) = future.as_object::<Task>() else {
        let (future, owner) = (future.clone(), world.clone());
        let work = world.later(async move {
            let Some(outside) = owner.outside(&future) else {
                return owner.wait(future).await;
            };
            let args = Some(Args::new([future]));
            outside
                .ask(None, "asyncio:wrap_future", args, Form::Object, &owner)
                .await
        });
        return task_of(work, world);
    };
    let new = Task::empty();
    let (own, owner) = (Arc::downgrade(&new), world.clone());
    Task::start_quiet(world, async move {
        let result = source.wait().await;
        if let Some(own) = Weak::upgrade(&own) {
            own.finish(result, &owner);
        }
    });
    new
}

/// `asyncio.Lock` and `asyncio.Semaphore`.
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

    fn release(&self) -> Result {
        let is_full = self.places.available_permits() >= self.limit;
        if is_full && self.class == "asyncio:Lock" {
            return Err(Error::new("builtins:RuntimeError", "Lock is not acquired."));
        }
        if is_full && self.class == "asyncio:BoundedSemaphore" {
            return Err(Error::new(
                "builtins:ValueError",
                "BoundedSemaphore released too many times",
            ));
        }
        self.places.add_permits(1);
        Ok(Val::None)
    }

    async fn acquire(&self) -> Result {
        if let Ok(place) = self.places.acquire().await {
            place.forget();
        }
        Ok(true.into())
    }
}

impl Object for Gate {
    fn class(&self) -> &'static str {
        self.class
    }

    fn has(&self, name: &str) -> bool {
        ["acquire", "release", "locked", "__aenter__", "__aexit__"].contains(&name)
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "_value").then(|| self.places.available_permits().into())
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "acquire" => world.later(async move { self.acquire().await }),
                "__aenter__" => world.later(async move { self.acquire().await.map(|_| Val::None) }),
                "release" => self.release()?,
                // The end of the scope waits for nothing, so a cancel does not reach it.
                "__aexit__" => Coroutine::of(async move { self.release() }),
                "locked" => (self.places.available_permits() == 0).into(),
                _ => return Err(Error::no_field(self.class, name)),
            })
        })
    }
}

/// `asyncio.Event`.
#[derive(Default)]
struct Event {
    is_set: AtomicBool,
    changed: Notify,
}

impl Object for Event {
    fn class(&self) -> &'static str {
        "asyncio:Event"
    }

    fn has(&self, name: &str) -> bool {
        ["set", "clear", "is_set", "wait"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        world: &'a World,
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
                "wait" => world.later(async move {
                    let changed = self.changed.notified();
                    if !self.is_set.load(Ordering::Acquire) {
                        changed.await;
                    }
                    Ok(true.into())
                }),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

/// `asyncio.Condition`.
struct Condition {
    gate: Val,
    waiting: Mutex<VecDeque<Arc<Notify>>>,
}

impl Condition {
    async fn wait(&self, world: &World) -> Result {
        let woken = Arc::new(Notify::new());
        lock(&self.waiting).push_back(Arc::clone(&woken));
        world.call(&self.gate, "release", Args::default()).await?;
        let result = at_the_end_of_a_task_stop(async {
            woken.notified().await;
            Ok(())
        })
        .await;
        // Also after a cancel, the caller has the lock again.
        if let Some(gate) = self.gate.as_object::<Gate>() {
            gate.acquire().await?;
        }
        result.map(|()| true.into())
    }
}

impl Object for Condition {
    fn class(&self) -> &'static str {
        "asyncio:Condition"
    }

    fn has(&self, name: &str) -> bool {
        [
            "acquire",
            "release",
            "locked",
            "__aenter__",
            "__aexit__",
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
            let owner = world.clone();
            Ok(match name {
                "wait" => Coroutine::of(async move { self.wait(&owner).await }),
                "wait_for" => {
                    let test = args.need(0, "predicate")?.clone();
                    Coroutine::of(async move {
                        loop {
                            let value = owner.call(&test, "__call__", Args::default()).await?;
                            if owner.is_true(&value).await? {
                                return Ok(value);
                            }
                            self.wait(&owner).await?;
                        }
                    })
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

/// `asyncio.Queue`.
struct Queue {
    items: Mutex<VecDeque<Val>>,
    ready: Semaphore,
    /// The free places. A queue without a limit has none.
    free: Option<Semaphore>,
    limit: usize,
    open: Mutex<usize>,
    done: Notify,
}

impl Queue {
    fn of(args: &Args) -> Self {
        let limit = count(args, "maxsize", 0);
        Self {
            items: Mutex::default(),
            ready: Semaphore::new(0),
            free: (limit > 0).then(|| Semaphore::new(limit)),
            limit,
            open: Mutex::default(),
            done: Notify::new(),
        }
    }

    fn push(&self, value: Val) {
        lock(&self.items).push_back(value);
        *lock(&self.open) += 1;
        self.ready.add_permits(1);
    }

    fn pop(&self) -> Val {
        if let Some(free) = &self.free {
            free.add_permits(1);
        }
        lock(&self.items).pop_front().unwrap_or_default()
    }
}

impl Object for Queue {
    fn class(&self) -> &'static str {
        "asyncio:Queue"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "maxsize").then(|| self.limit.into())
    }

    fn has(&self, name: &str) -> bool {
        [
            "get",
            "put",
            "get_nowait",
            "put_nowait",
            "qsize",
            "empty",
            "full",
            "task_done",
            "join",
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
                "get" => world.later(async move {
                    if let Ok(place) = self.ready.acquire().await {
                        place.forget();
                    }
                    Ok(self.pop())
                }),
                "get_nowait" => {
                    let place = self
                        .ready
                        .try_acquire()
                        .map_err(|_| Error::with_args("asyncio.queues:QueueEmpty", Vec::new()))?;
                    place.forget();
                    self.pop()
                }
                "put" => world.later(async move {
                    if let Some(free) = &self.free
                        && let Ok(place) = free.acquire().await
                    {
                        place.forget();
                    }
                    self.push(first(&args));
                    Ok(Val::None)
                }),
                "put_nowait" => {
                    if let Some(free) = &self.free {
                        free.try_acquire()
                            .map_err(|_| Error::with_args("asyncio.queues:QueueFull", Vec::new()))?
                            .forget();
                    }
                    self.push(first(&args));
                    Val::None
                }
                "qsize" => lock(&self.items).len().into(),
                "empty" => lock(&self.items).is_empty().into(),
                "full" => (self.limit > 0 && lock(&self.items).len() >= self.limit).into(),
                "task_done" => {
                    let mut open = lock(&self.open);
                    *open = open.checked_sub(1).ok_or_else(|| {
                        Error::new("builtins:ValueError", "task_done() called too many times")
                    })?;
                    if *open == 0 {
                        self.done.notify_waiters();
                    }
                    Val::None
                }
                "join" => world.later(async move {
                    let done = self.done.notified();
                    if *lock(&self.open) > 0 {
                        done.await;
                    }
                    Ok(Val::None)
                }),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

/// `asyncio.timeout(...)`.
struct Limit {
    delay: Option<Duration>,
    timer: Mutex<Option<tokio::task::AbortHandle>>,
    is_over: Arc<AtomicBool>,
    cancel: Mutex<Option<Arc<Cancel>>>,
}

impl Object for Limit {
    fn class(&self) -> &'static str {
        "asyncio:Timeout"
    }

    fn has(&self, name: &str) -> bool {
        ["__aenter__", "__aexit__", "expired", "when", "reschedule"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "expired" => self.is_over.load(Ordering::Acquire).into(),
                "__aenter__" => Coroutine::of(async move {
                    let cancel = task::here().cancel;
                    *lock(&self.cancel) = Some(Arc::clone(&cancel));
                    self.start(self.delay);
                    Ok(Val::Object(self))
                }),
                "reschedule" => {
                    let delay = args
                        .items
                        .first()
                        .and_then(Val::number)
                        .map(|when| (when - clock()).max(0.0));
                    self.start(seconds(delay.map(Val::from).as_ref()));
                    Val::None
                }
                "__aexit__" => Coroutine::of(async move {
                    if let Some(timer) = lock(&self.timer).take() {
                        timer.abort();
                    }
                    let is_over = self.is_over.load(Ordering::Acquire);
                    let cancel = lock(&self.cancel).take();
                    if is_over && let Some(cancel) = cancel {
                        let left = cancel.take_back();
                        let class = args
                            .items
                            .get(1)
                            .and_then(Val::as_object::<crate::error::ErrorObject>);
                        if left == 0
                            && class.is_some_and(|error| {
                                Error(error).class() == "asyncio.exceptions:CancelledError"
                            })
                        {
                            return Err(timed_out());
                        }
                    }
                    Ok(Val::None)
                }),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }
}

impl Limit {
    fn start(&self, delay: Option<Duration>) {
        if let Some(timer) = lock(&self.timer).take() {
            timer.abort();
        }
        let (Some(delay), Some(cancel)) = (delay, lock(&self.cancel).clone()) else {
            return;
        };
        let is_over = Arc::clone(&self.is_over);
        let timer = tokio::spawn(async move {
            sleep(delay).await;
            is_over.store(true, Ordering::Release);
            cancel.ask();
        });
        *lock(&self.timer) = Some(timer.abort_handle());
    }
}

fn running(world: &World) -> Result {
    if !task::here().has_loop {
        return Err(Error::new("builtins:RuntimeError", "no running event loop"));
    }
    world.name("asyncio:LOOP")
}

fn count(args: &Args, name: &str, usual: usize) -> usize {
    args.get(0, name)
        .and_then(Val::int)
        .map_or(usual, |count| usize::try_from(count).unwrap_or_default())
}

pub(crate) const NAMES: Names = &[
    (
        "asyncio:LOOP",
        Native::Value(|| {
            Val::object(Loop {
                handler: Mutex::default(),
            })
        }),
    ),
    (
        "asyncio:FIRST_COMPLETED",
        Native::Value(|| "FIRST_COMPLETED".into()),
    ),
    (
        "asyncio:FIRST_EXCEPTION",
        Native::Value(|| "FIRST_EXCEPTION".into()),
    ),
    (
        "asyncio:ALL_COMPLETED",
        Native::Value(|| "ALL_COMPLETED".into()),
    ),
    (
        "asyncio:Lock",
        class!([], |_, _| Ok(Gate::of("asyncio:Lock", 1))),
    ),
    (
        "asyncio:Semaphore",
        class!([], |args, _| Ok(Gate::of(
            "asyncio:Semaphore",
            count(&args, "value", 1)
        ))),
    ),
    (
        "asyncio:BoundedSemaphore",
        class!(["asyncio:Semaphore"], |args, _| Ok(Gate::of(
            "asyncio:BoundedSemaphore",
            count(&args, "value", 1)
        ))),
    ),
    (
        "asyncio:Event",
        class!([], |_, _| Ok(Val::object(Event::default()))),
    ),
    (
        "asyncio:Condition",
        class!([], |args, _| {
            let gate = args
                .get(0, "lock")
                .cloned()
                .unwrap_or_else(|| Gate::of("asyncio:Lock", 1));
            Ok(Val::object(Condition {
                gate,
                waiting: Mutex::default(),
            }))
        }),
    ),
    (
        "asyncio:Queue",
        class!([], |args, _| Ok(Val::object(Queue::of(&args)))),
    ),
    (
        "asyncio:Queue.__init__",
        work!(|mut args, _| {
            let object = args.items.remove(0);
            if let Some(object) = object.as_object::<Instance>() {
                *lock(&object.content) = Some(Val::object(Queue::of(&args)));
            }
            Ok(Val::None)
        }),
    ),
    (
        "asyncio:Future",
        class!([], |_, _| Ok(Val::Object(Task::empty()))),
    ),
    (
        "asyncio:Task",
        class!(["asyncio:Future"], |args, world| create_task(&args, world)),
    ),
    ("asyncio.tasks:sleep", Native::Same("asyncio:sleep")),
    (
        "asyncio.threads:to_thread",
        Native::Same("asyncio:to_thread"),
    ),
    ("asyncio.locks:Lock", Native::Same("asyncio:Lock")),
    (NO_WORK, work!(|_, _| Ok(Val::None))),
    ("_asyncio:Future", Native::Same("asyncio:Future")),
    (
        "asyncio:sleep",
        work!(|args, world| {
            let delay = seconds(args.items.first()).unwrap_or_default();
            Ok(world.later(async move {
                if delay.is_zero() {
                    give_way().await;
                } else {
                    sleep(delay).await;
                }
                Ok(args.get(1, "result").cloned().unwrap_or_default())
            }))
        }),
    ),
    (
        "asyncio:create_task",
        work!(|args, world| create_task(&args, world)),
    ),
    (
        "asyncio:ensure_future",
        work!(|args, world| create_task(&args, world)),
    ),
    (
        "asyncio:to_thread",
        work!(|mut args, world| {
            let function = args.items.remove(0);
            let owner = world.clone();
            Ok(Coroutine::of(async move {
                look_at(threads::run(function, args, crate::Context::copy(), &owner)).await
            }))
        }),
    ),
    (
        "asyncio:gather",
        work!(|args, world| Ok(gather(args, world))),
    ),
    (
        "asyncio:wait",
        work!(|args, world| {
            let owner = world.clone();
            Ok(world.later(async move { wait(args, &owner).await }))
        }),
    ),
    (
        "asyncio:wait_for",
        work!(|args, world| {
            let owner = world.clone();
            let limit = seconds(args.get(1, "timeout"));
            Ok(Coroutine::of(async move {
                wait_for(first(&args), limit, &owner).await
            }))
        }),
    ),
    (
        "asyncio:shield",
        work!(|args, world| {
            let task = task_of(first(&args), world);
            Ok(Coroutine::of(look_at(task)))
        }),
    ),
    (
        "asyncio:timeout",
        work!(|args, _| {
            let delay = seconds(args.get(0, "delay"));
            Ok(Val::object(Limit {
                delay,
                timer: Mutex::default(),
                is_over: Arc::default(),
                cancel: Mutex::default(),
            }))
        }),
    ),
    (
        "asyncio:current_task",
        work!(|_, _| Ok(task::here()
            .task
            .and_then(|task| task.upgrade())
            .map_or(Val::None, |task| Val::Object(task)))),
    ),
    (
        "asyncio:all_tasks",
        work!(|_, _| {
            let items = task::all()
                .into_iter()
                .map(|task| (Val::Object(task).into(), Val::None))
                .collect();
            Ok(Val::Set(Arc::new(Set::new(items, false))))
        }),
    ),
    ("asyncio:get_running_loop", work!(|_, world| running(world))),
    ("asyncio:get_event_loop", work!(|_, world| running(world))),
    (
        "asyncio:_get_running_loop",
        work!(|_, world| Ok(running(world).unwrap_or_default())),
    ),
    (
        "asyncio:new_event_loop",
        work!(|_, world| world.name("asyncio:LOOP")),
    ),
    ("asyncio:set_event_loop", work!(|_, _| Ok(Val::None))),
    (
        "asyncio:run",
        work!(|args, world| {
            let place = Here {
                has_loop: true,
                cancel: Arc::default(),
                ..task::here()
            };
            task::within(place, world.wait(first(&args))).await
        }),
    ),
    // Two functions of the agent that only the gateway needs here. Their work is on the event loop of the gateway.
    (
        "agent.async_utils:safe_schedule_threadsafe",
        work!(|args, world| schedule(args, world).await),
    ),
    // It reads the error of a task, so that nobody says that the error was lost. The store says nothing about it.
    (
        "agent.async_utils:consume_detached_task_result",
        work!(|_, _| Ok(Val::None)),
    ),
    (
        "asyncio:run_coroutine_threadsafe",
        work!(|args, world| Ok(Val::Object(threads::from_loop(first(&args), world)))),
    ),
    (
        "asyncio:wrap_future",
        work!(|args, world| Ok(Val::Object(wrap(&first(&args), world)))),
    ),
    (
        "asyncio:iscoroutine",
        work!(|args, world| Ok((world.class_of(&first(&args)) == "builtins:coroutine").into())),
    ),
    (
        "asyncio:isfuture",
        work!(|args, _| Ok(first(&args)
            .as_object::<Task>()
            .is_some_and(|task| !task.is_of_thread())
            .into())),
    ),
    (
        "asyncio:iscoroutinefunction",
        work!(|args, world| {
            Ok(world
                .look(&first(&args), "__is_async__")
                .await?
                .unwrap_or_else(|| false.into()))
        }),
    ),
];
