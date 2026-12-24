//! Work of `async` functions, the tasks that do it, and how a task ends early.

use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    task::Poll,
};

use futures_util::{
    FutureExt,
    future::{BoxFuture, poll_fn},
};
use tokio::sync::Notify;

use crate::{
    Args, Context, Dict, Error, Object, Result, Val, World,
    asyncio::{FOREVER, seconds},
    value::lock,
};

/// Work that Hermes gives around before somebody waits for it.
pub(crate) struct Coroutine(Mutex<Option<BoxFuture<'static, Result>>>);

impl Coroutine {
    pub(crate) fn of(work: impl Future<Output = Result> + Send + 'static) -> Val {
        Val::object(Self(Mutex::new(Some(Box::pin(work)))))
    }

    fn take(&self) -> Option<BoxFuture<'static, Result>> {
        lock(&self.0).take()
    }
}

impl Object for Coroutine {
    fn class(&self) -> &'static str {
        "builtins:coroutine"
    }

    fn has(&self, name: &str) -> bool {
        ["close", "__await__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "close" => {
                    self.take();
                    Ok(Val::None)
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// Whether somebody asked a task to end.
#[derive(Default)]
pub(crate) struct Cancel {
    state: Mutex<CancelState>,
    asked: Notify,
}

#[derive(Default)]
struct CancelState {
    /// The next place where the task waits raises the error.
    is_new: bool,
    /// How many times somebody asked for it, without those that `uncancel` took back.
    count: u32,
}

impl Cancel {
    pub(crate) fn ask(&self) {
        let mut state = lock(&self.state);
        state.is_new = true;
        state.count += 1;
        drop(state);
        self.asked.notify_waiters();
    }

    pub(crate) fn count(&self) -> u32 {
        lock(&self.state).count
    }

    pub(crate) fn take_back(&self) -> u32 {
        let mut state = lock(&self.state);
        state.count = state.count.saturating_sub(1);
        if state.count == 0 {
            state.is_new = false;
        }
        state.count
    }

    /// Waits until somebody asks for the end. Only one place of the task gets each ask.
    pub(crate) async fn asked(&self) {
        loop {
            let next = self.asked.notified();
            if std::mem::take(&mut lock(&self.state).is_new) {
                return;
            }
            next.await;
        }
    }
}

tokio::task_local! {
    /// The task that runs here.
    static HERE: Here;
}

/// The number of the thread with the event loop.
pub(crate) const LOOP_THREAD: u64 = 1;

/// Where a function runs.
#[derive(Clone, Default)]
pub(crate) struct Here {
    pub(crate) cancel: Arc<Cancel>,
    /// The task object. A thread without an event loop has none.
    pub(crate) task: Option<Weak<Task>>,
    /// Whether an event loop runs here.
    pub(crate) has_loop: bool,
    /// The number of the thread, as `threading.get_ident` gives it.
    pub(crate) thread: u64,
    /// Whether a function without `async` runs on the event loop, so that nothing else can run there.
    pub(crate) is_in_step: bool,
}

pub(crate) fn here() -> Here {
    HERE.try_with(Clone::clone).unwrap_or_default()
}

/// Whether a task or a thread of the store does the work that runs here.
pub(crate) fn is_known() -> bool {
    HERE.try_with(|_| ()).is_ok()
}

pub(crate) fn cancelled() -> Error {
    Error::with_args("asyncio.exceptions:CancelledError", Vec::new())
}

/// Does work that waits for something outside of the store, such as a timer. When somebody ends the task, it stops
/// with the error `CancelledError`. The place that is the deepest gets the error.
pub(crate) async fn at_the_end_of_a_task_stop<T>(
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    let here = here();
    tokio::select! {
        biased;
        done = work => done,
        () = here.cancel.asked() => Err(cancelled()),
    }
}

/// Runs work in another place, for example in a task of its own.
pub(crate) fn within<F: Future>(here: Here, work: F) -> impl Future<Output = F::Output> {
    HERE.scope(here, work)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `asyncio.Task`.
    Task,
    /// `asyncio.Future`: somebody else sets its result.
    Future,
    /// `concurrent.futures.Future`.
    Thread,
}

/// Something that has a result later.
pub(crate) struct Task {
    kind: Kind,
    name: Mutex<String>,
    state: Mutex<State>,
    done: Notify,
    cancel: Arc<Cancel>,
    me: Weak<Self>,
    context: Arc<Context>,
    /// The task of the event loop that does the work of a future of a thread.
    source: Mutex<Option<Weak<Self>>>,
    /// The fields that Hermes gives it.
    fields: Dict,
}

#[derive(Default)]
struct State {
    result: Option<Result>,
    /// What runs after the end, see `add_done_callback`.
    after: Vec<Val>,
    /// Whether a thread began the work of a future of `concurrent.futures`.
    has_begun: bool,
}

/// The tasks that can still work, for `asyncio.all_tasks`.
static ALL: Mutex<Vec<Weak<Task>>> = Mutex::new(Vec::new());

/// The tasks that are not done.
pub(crate) fn all() -> Vec<Arc<Task>> {
    let tasks: Vec<_> = lock(&ALL).iter().filter_map(Weak::upgrade).collect();
    tasks
        .into_iter()
        .filter(|task| task.result().is_none())
        .collect()
}

impl Task {
    fn new(kind: Kind, context: Arc<Context>) -> Arc<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let name = format!("Task-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        Arc::new_cyclic(|me| Self {
            kind,
            name: Mutex::new(name),
            state: Mutex::default(),
            done: Notify::new(),
            cancel: Arc::default(),
            me: Weak::clone(me),
            context,
            source: Mutex::default(),
            fields: Dict::default(),
        })
    }

    /// A future without work, as `loop.create_future()` gives.
    pub(crate) fn empty() -> Arc<Self> {
        Self::new(Kind::Future, Context::current())
    }

    /// A future of `concurrent.futures`.
    pub(crate) fn of_thread() -> Arc<Self> {
        Self::new(Kind::Thread, Context::current())
    }

    pub(crate) fn is_of_thread(&self) -> bool {
        self.kind == Kind::Thread
    }

    pub(crate) fn start(
        world: &World,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Arc<Self> {
        Self::start_without_stop(world, at_the_end_of_a_task_stop(work))
    }

    /// The same for work that knows itself what to do when somebody ends the task.
    pub(crate) fn start_without_stop(
        world: &World,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Arc<Self> {
        Self::spawn(world, here().thread, work)
    }

    /// The same for work that a thread gives to the event loop.
    pub(crate) fn start_on_loop(
        world: &World,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Arc<Self> {
        Self::start_on_loop_of(LOOP_THREAD, world, work)
    }

    /// The same for the event loop of another thread.
    pub(crate) fn start_on_loop_of(
        thread: u64,
        world: &World,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Arc<Self> {
        Self::spawn(world, thread, at_the_end_of_a_task_stop(work))
    }

    fn spawn(
        world: &World,
        thread: u64,
        work: impl Future<Output = Result> + Send + 'static,
    ) -> Arc<Self> {
        let task = Self::new(Kind::Task, Context::copy());
        let mut all = lock(&ALL);
        all.retain(|task| task.strong_count() > 0);
        all.push(Arc::downgrade(&task));
        drop(all);
        let place = Here {
            cancel: Arc::clone(&task.cancel),
            task: Some(Arc::downgrade(&task)),
            has_loop: true,
            thread,
            is_in_step: false,
        };
        let (owner, own) = (Arc::clone(&task), world.clone());
        let context = Arc::clone(&task.context);
        let work = async move {
            // A task that ends before its start does not begin its work.
            let result = if owner.cancel.count() > 0 {
                Err(cancelled())
            } else {
                work.await
            };
            owner.finish(result, &own);
        };
        world.spawn(thread, Box::pin(context.scope(within(place, work))));
        task
    }

    /// Work of the event loop itself, such as a timer. No task object stands for it.
    pub(crate) fn start_quiet(world: &World, work: impl Future<Output = ()> + Send + 'static) {
        let place = Here {
            has_loop: true,
            thread: LOOP_THREAD,
            ..Here::default()
        };
        world.spawn(
            LOOP_THREAD,
            Box::pin(Context::copy().scope(within(place, work))),
        );
    }

    /// Lets the end of this future also end the task that works for it.
    pub(crate) fn follow(&self, source: &Arc<Self>) {
        *lock(&self.source) = Some(Arc::downgrade(source));
    }

    pub(crate) fn rename(&self, name: &str) {
        name.clone_into(&mut lock(&self.name));
    }

    /// A thread begins the work. `false` means that somebody ended it before.
    pub(crate) fn begin(&self) -> bool {
        let mut state = lock(&self.state);
        state.has_begun = true;
        state.result.is_none()
    }

    /// Sets the result. `false` means that it had one.
    pub(crate) fn finish(&self, result: Result, world: &World) -> bool {
        let mut state = lock(&self.state);
        if state.result.is_some() {
            return false;
        }
        state.result = Some(result);
        let after = std::mem::take(&mut state.after);
        drop(state);
        self.done.notify_waiters();
        for function in after {
            self.tell(function, world);
        }
        true
    }

    fn tell(&self, function: Val, world: &World) {
        let Some(me) = self.me.upgrade() else { return };
        let world = world.clone();
        let is_of_thread = self.is_of_thread();
        let thread = if is_of_thread {
            here().thread
        } else {
            LOOP_THREAD
        };
        let place = Here {
            has_loop: !is_of_thread,
            thread,
            ..Here::default()
        };
        let owner = world.clone();
        owner.spawn(
            thread,
            Box::pin(Arc::clone(&self.context).scope(within(place, async move {
                if let Err(error) = world
                    .call(&function, "__call__", Args::new([Val::Object(me)]))
                    .await
                {
                    tracing::error!(%error, "a function at the end of a task broke");
                }
            }))),
        );
    }

    pub(crate) fn result(&self) -> Option<Result> {
        lock(&self.state).result.clone()
    }

    pub(crate) async fn wait(&self) -> Result {
        loop {
            let done = self.done.notified();
            if let Some(result) = self.result() {
                return result;
            }
            done.await;
        }
    }

    /// Asks the task to end. A future ends at once.
    pub(crate) fn cancel(&self, world: &World) -> bool {
        if self.result().is_some() {
            return false;
        }
        match self.kind {
            Kind::Task => self.cancel.ask(),
            Kind::Thread if lock(&self.state).has_begun => return false,
            _ => {
                if let Some(source) = lock(&self.source).as_ref().and_then(Weak::upgrade) {
                    source.cancel(world);
                }
                self.finish(Err(cancelled()), world);
            }
        }
        true
    }

    pub(crate) fn when_done(&self, function: Val, world: &World) {
        let mut state = lock(&self.state);
        if state.result.is_some() {
            drop(state);
            self.tell(function, world);
        } else {
            state.after.push(function);
        }
    }
}

fn is_cancelled(result: &Result) -> bool {
    matches!(result, Err(error) if error.class() == "asyncio.exceptions:CancelledError")
}

impl Object for Task {
    fn class(&self) -> &'static str {
        match self.kind {
            Kind::Task => "asyncio:Task",
            Kind::Future => "asyncio:Future",
            Kind::Thread => "concurrent.futures:Future",
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.fields.get(name)
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.put(name, value);
        true
    }

    fn remove(&self, name: &str) -> bool {
        let gone = self.fields.items().shift_remove(&crate::Key::from(name));
        gone.is_some()
    }

    fn has(&self, name: &str) -> bool {
        [
            "done",
            "cancel",
            "cancelled",
            "cancelling",
            "uncancel",
            "result",
            "exception",
            "set_result",
            "set_exception",
            "add_done_callback",
            "remove_done_callback",
            "get_name",
            "set_name",
            "get_loop",
            "get_coro",
            "running",
            "set_running_or_notify_cancel",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let twice = || Error::new("asyncio.exceptions:InvalidStateError", "invalid state");
        let early = || Error::new("asyncio.exceptions:InvalidStateError", "Result is not set.");
        Box::pin(async move {
            if self.is_of_thread() && ["result", "exception"].contains(&name) {
                // A thread waits for the result.
                let limit = seconds(args.get(0, "timeout")).unwrap_or(FOREVER);
                let ended = tokio::time::timeout(limit, self.wait()).await.is_ok();
                if !ended {
                    return Err(Error::with_args("builtins:TimeoutError", Vec::new()));
                }
            }
            Ok(match name {
                "set_running_or_notify_cancel" => self.begin().into(),
                "done" => self.result().is_some().into(),
                "running" => self.result().is_none().into(),
                "cancel" => self.cancel(world).into(),
                "cancelled" => self
                    .result()
                    .is_some_and(|result| is_cancelled(&result))
                    .into(),
                "cancelling" => self.cancel.count().into(),
                "uncancel" => self.cancel.take_back().into(),
                "result" => return self.result().ok_or_else(early)?,
                "exception" => match self.result().ok_or_else(early)? {
                    result if is_cancelled(&result) => return result,
                    Ok(_) => Val::None,
                    Err(error) => error.into(),
                },
                "set_result" => {
                    let value = args.items.into_iter().next().unwrap_or_default();
                    return if self.finish(Ok(value), world) {
                        Ok(Val::None)
                    } else {
                        Err(twice())
                    };
                }
                "set_exception" => {
                    let error = Error::from_value(args.need(0, "exception")?, world).await?;
                    return if self.finish(Err(error), world) {
                        Ok(Val::None)
                    } else {
                        Err(twice())
                    };
                }
                "add_done_callback" => {
                    self.when_done(args.need(0, "fn")?.clone(), world);
                    Val::None
                }
                "remove_done_callback" => {
                    let function = args.need(0, "fn")?;
                    let mut state = lock(&self.state);
                    let count = state.after.len();
                    state.after.retain(|other| !other.is_equal(function));
                    (count - state.after.len()).into()
                }
                "get_name" => lock(&self.name).as_str().into(),
                "set_name" => {
                    *lock(&self.name) = args.need(0, "value")?.to_text();
                    Val::None
                }
                "get_loop" => return world.name("asyncio:LOOP"),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        let state = if self.result().is_some() {
            "finished"
        } else {
            "pending"
        };
        Some(format!(
            "<{} {state} name='{}'>",
            if self.kind == Kind::Task {
                "Task"
            } else {
                "Future"
            },
            lock(&self.name)
        ))
    }
}

/// Whether `await` works on it.
pub(crate) fn can_wait(value: &Val) -> bool {
    let task = value.as_object::<Task>();
    value.as_object::<Coroutine>().is_some() || task.is_some_and(|task| !task.is_of_thread())
}

/// Whether it is the future of a thread. Python needs `asyncio.wrap_future` to wait for it.
pub(crate) fn is_of_thread(value: &Val) -> bool {
    let task = value.as_object::<Task>();
    task.is_some_and(|task| task.is_of_thread())
}

/// `await value`.
pub(crate) async fn wait(value: Val, world: &World) -> Result {
    if let Some(work) = value.as_object::<Coroutine>() {
        let twice = || {
            Error::new(
                "builtins:RuntimeError",
                "cannot reuse already awaited coroutine",
            )
        };
        return work.take().ok_or_else(twice)?.await;
    }
    if let Some(task) = value.as_object::<Task>() {
        // When the one that waits ends, the task that it waits for ends too, as in Python.
        let here = here();
        let result = poll_ends(&here, &task).await;
        return result;
    }
    if let Val::Object(object) = &value
        && object.has("__await__")
    {
        let work = Arc::clone(object)
            .call("__await__", Args::default(), world)
            .await?;
        return Box::pin(wait(work, world)).await;
    }
    Ok(value)
}

async fn poll_ends(here: &Here, task: &Arc<Task>) -> Result {
    let mut ended = Box::pin(task.wait());
    let mut asked = Box::pin(here.cancel.asked());
    let mut is_asked = false;
    poll_fn(move |context| {
        if let Poll::Ready(result) = ended.poll_unpin(context) {
            // A task that ends in another way than with this error had its reason, but this one was asked to end.
            return Poll::Ready(result);
        }
        if !is_asked && asked.poll_unpin(context).is_ready() {
            is_asked = true;
            if task.kind == Kind::Task {
                task.cancel.ask();
            } else {
                return Poll::Ready(Err(cancelled()));
            }
            context.waker().wake_by_ref();
        }
        Poll::Pending
    })
    .await
}
