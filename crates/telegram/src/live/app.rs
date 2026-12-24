//! The app: it gets the updates from Telegram and gives them to the functions of Hermes.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

use ferrmes_objects::{Args, Dict, Error, Key, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use super::{
    bot::BotObject,
    claims::{Claims, object},
    error_of,
    handlers::{self, Context, Served, WATCHERS},
    lanes::Lanes,
    no_method,
    queue::{Queue, Taken},
    updater::Updater,
};

const STOP: &str = "telegram.ext:ApplicationHandlerStop";

/// `TelegramApplication`
pub(super) struct App {
    own: Weak<Self>,
    bot: BotObject,
    updater: Arc<Updater>,
    queue: Arc<Queue>,
    lanes: Arc<Lanes>,
    claims: Claims,
    /// The functions of each group. A plugin of a person changes this object.
    handlers: Mutex<Arc<Dict>>,
    /// The functions of plugins that want to see the errors.
    watchers_of_errors: Mutex<Vec<Val>>,
    is_open: AtomicBool,
    is_running: AtomicBool,
    fetcher: Mutex<Option<Val>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn not_now(text: &str) -> Error {
    Error::new("builtins:RuntimeError", text)
}

impl App {
    pub(super) fn new(bot: BotObject, lanes: Arc<Lanes>, claims: Claims) -> Arc<Self> {
        let queue = Queue::new();
        Arc::new_cyclic(|own| Self {
            own: own.clone(),
            updater: Updater::new(bot.clone(), Arc::clone(&queue)),
            bot,
            queue,
            lanes,
            claims,
            handlers: Mutex::default(),
            watchers_of_errors: Mutex::default(),
            is_open: AtomicBool::new(false),
            is_running: AtomicBool::new(false),
            fetcher: Mutex::default(),
        })
    }

    pub(super) const fn adapter(&self) -> &Val {
        &self.claims.adapter
    }

    pub(super) fn val(&self) -> Val {
        self.own
            .upgrade()
            .map_or(Val::None, |own| Val::Object(own as _))
    }

    /// Adds a function at the end of its group.
    pub(super) fn add(&self, group: i64, handler: Val) {
        let mut handlers = lock(&self.handlers);
        if let Some(Val::List(own)) = handlers.items().get(&Key::from(group)) {
            own.items().push(handler);
            return;
        }
        // The groups stand in the order of their numbers.
        let groups = handlers.items().clone();
        let mut groups: BTreeMap<i128, Val> = groups
            .into_iter()
            .filter_map(|(group, all)| Some((group.0.int()?, all)))
            .collect();
        groups.insert(group.into(), [handler].into_iter().collect());
        let new = Dict::default();
        for (group, all) in groups {
            new.put(group, all);
        }
        *handlers = Arc::new(new);
    }

    /// Somebody served the update that is in work in this task.
    pub(super) async fn accept(&self, world: &World) -> Result<()> {
        if let Some(claim) = self.claims.now(world).await? {
            claim.change(|state| state.is_accepted = true);
        }
        Ok(())
    }

    async fn begin(&self) -> Result {
        if !self.is_open.load(Ordering::SeqCst) {
            self.bot.begin().await.map_err(|error| error_of(&error))?;
            self.updater.open();
            self.is_open.store(true, Ordering::SeqCst);
        }
        Ok(Val::None)
    }

    fn end(&self) -> Result {
        if self.is_running.load(Ordering::SeqCst) {
            return Err(not_now("This Application is still running!"));
        }
        if self.is_open.swap(false, Ordering::SeqCst) {
            self.updater.close()?;
            self.bot.end();
        }
        Ok(Val::None)
    }

    fn start(self: &Arc<Self>, world: &World) -> Result {
        if self.is_running.load(Ordering::SeqCst) {
            return Err(not_now("This Application is already running!"));
        }
        if !self.is_open.load(Ordering::SeqCst) {
            return Err(not_now(
                "This Application was not initialized via `Application.initialize`!",
            ));
        }
        self.is_running.store(true, Ordering::SeqCst);
        let (app, near) = (Arc::clone(self), world.clone());
        let fetcher = world.start(async move {
            app.fetch(&near).await;
            Ok(Val::None)
        });
        *lock(&self.fetcher) = Some(fetcher);
        tracing::info!("Application started");
        Ok(Val::None)
    }

    /// Ends after the updates that came already.
    async fn stop(&self, world: &World) -> Result {
        if !self.is_running.swap(false, Ordering::SeqCst) {
            return Err(not_now("This Application is not running!"));
        }
        tracing::info!("Application is stopping. This might take a moment.");
        let fetcher = lock(&self.fetcher).take();
        if let Some(fetcher) = fetcher {
            // `None` is no update. It ends the loop.
            self.queue.put(Val::None);
            self.queue.join().await;
            world.wait(fetcher).await?;
        }
        tracing::info!("Application.stop() complete");
        Ok(Val::None)
    }

    /// Starts the work of each update in the order in which they came.
    async fn fetch(self: &Arc<Self>, world: &World) {
        loop {
            let taken = self.queue.take().await;
            if taken.update.is_none() {
                return;
            }
            match self.lanes.enter(&taken.update, world).await {
                Ok(turn) => {
                    let (app, near) = (Arc::clone(self), world.clone());
                    world.start(async move {
                        turn.begin().await;
                        let result = app.process(&taken, &near).await;
                        drop(turn);
                        result.map(|()| Val::None)
                    });
                }
                Err(error) => Self::log(&error),
            }
        }
    }

    async fn process(&self, taken: &Taken, world: &World) -> Result<()> {
        let update = &taken.update;
        let result = self.serve(update, world).await;
        if let Err(error) = &result {
            self.on_error(update, error, world).await?;
        }
        result
    }

    /// `process_update`
    async fn serve(&self, update: &Val, world: &World) -> Result<()> {
        if !self.is_open.load(Ordering::SeqCst) {
            return Err(not_now(
                "This Application was not initialized via `Application.initialize`!",
            ));
        }
        let id = object(update)?.get("update_id").unwrap_or_default();
        let bot = self.bot.get("id").and_then(|id| id.int());
        let bot = i64::try_from(bot.unwrap_or_default()).unwrap_or_default();
        let work = || self.give(update, world);
        self.claims.serve(bot, &id, update, world, work).await
    }

    /// Gives an update to the first function of each group that wants it.
    async fn give(&self, update: &Val, world: &World) -> Result<()> {
        let context = self.context(Val::None);
        let groups = lock(&self.handlers).items().clone();
        for (group, all) in groups {
            let Val::List(all) = all else { continue };
            let all = all.items().clone();
            let is_watcher = group.0.int() != Some(0);
            for handler in all {
                let served = handlers::serve(self, &handler, update, &context, world).await;
                match served {
                    Ok(Served::NotWanted) => continue,
                    Ok(Served::Done) => {
                        if self.ends(is_watcher, world).await? {
                            return Ok(());
                        }
                    }
                    Err(error) if error.class() == STOP => return Ok(()),
                    Err(error) => {
                        if self.on_error(update, &error, world).await? {
                            return Ok(());
                        }
                    }
                }
                break;
            }
        }
        Ok(())
    }

    /// Notes that a function had the update. Says if no other function must get it, because this one failed.
    async fn ends(&self, is_watcher: bool, world: &World) -> Result<bool> {
        let Some(claim) = self.claims.now(world).await? else {
            return Ok(false);
        };
        let state = claim.state();
        if state.is_failed && !state.is_accepted {
            return Ok(true);
        }
        if !is_watcher {
            claim.change(|state| state.is_completed = true);
        }
        Ok(false)
    }

    fn context(&self, error: Val) -> Val {
        Val::object(Context {
            app: self.own.clone(),
            bot: Val::object(self.bot.clone()),
            error,
        })
    }

    fn log(error: &Error) {
        tracing::error!("No error handlers are registered, logging exception. {error}");
    }

    /// `process_error`. Says if no other function must get the update.
    async fn on_error(&self, update: &Val, error: &Error, world: &World) -> Result<bool> {
        let claim = self.claims.now(world).await?;
        if let Some(claim) = &claim {
            claim.change(|state| state.is_failed = true);
        }
        let watchers = lock(&self.watchers_of_errors).clone();
        if watchers.is_empty() {
            Self::log(error);
        }
        let context = self.context(error.clone().into());
        for watcher in watchers {
            if let Some(claim) = &claim {
                claim.change(|state| state.is_accepted = true);
            }
            let args = Args::new([update.clone(), context.clone()]);
            match world.run(&watcher, args).await {
                Err(error) if error.class() == STOP => return Ok(true),
                Err(error) => tracing::error!(
                    "An error was raised and an uncaught error was raised while handling the error with an error_handler. \
                     {error}"
                ),
                Ok(_) => {}
            }
        }
        Ok(claim.is_some_and(|claim| !claim.state().is_accepted))
    }

    /// Work of a plugin that belongs to the update in work.
    async fn background(self: &Arc<Self>, args: Args, world: &World) -> Result {
        let work = args.need(0, "coroutine")?.clone();
        let update = args.get(1, "update").cloned().unwrap_or_default();
        let claim = self.claims.now(world).await?;
        if let Some(claim) = &claim {
            claim.change(|state| state.owners += 1);
        }
        let (app, near) = (Arc::clone(self), world.clone());
        Ok(world.start(async move {
            let result = near.wait(work).await;
            if let Err(error) = &result {
                app.on_error(&update, error, &near).await?;
            }
            if let Some(claim) = claim {
                app.claims.release(&claim, &near).await?;
            }
            result
        }))
    }
}

impl Object for App {
    fn class(&self) -> &'static str {
        "plugins.platforms.telegram.update_admission:TelegramApplication"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "bot" => Val::object(self.bot.clone()),
            "updater" => Val::Object(Arc::clone(&self.updater) as _),
            "update_queue" => Val::Object(Arc::clone(&self.queue) as _),
            "update_processor" => Val::Object(Arc::clone(&self.lanes) as _),
            "handlers" => Val::Dict(Arc::clone(&lock(&self.handlers))),
            "running" => self.is_running.load(Ordering::SeqCst).into(),
            "adapter" => self.adapter().clone(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        METHODS.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let near = world.clone();
            Ok(match name {
                "initialize" => world.later(async move { self.begin().await }),
                "shutdown" => world.later(async move { self.end() }),
                "start" => world.later(async move { self.start(&near) }),
                "stop" => world.later(async move { self.stop(&near).await }),
                "settle_fetched_updates" => world.later(async move {
                    self.queue.join().await;
                    Ok(Val::None)
                }),
                "process_update" => {
                    let update = args.need(0, "update")?.clone();
                    world.later(async move { self.serve(&update, &near).await.map(Val::from) })
                }
                "add_handler" => {
                    let group = args.get(1, "group").and_then(Val::int).unwrap_or_default();
                    let group = i64::try_from(group).unwrap_or(WATCHERS);
                    self.add(group, args.need(0, "handler")?.clone());
                    Val::None
                }
                "add_error_handler" => {
                    let watcher = args.need(0, "callback")?.clone();
                    lock(&self.watchers_of_errors).push(watcher);
                    Val::None
                }
                "create_task" => self.background(args, world).await?,
                _ => return Err(no_method(self.class(), name)),
            })
        })
    }
}

const METHODS: [&str; 9] = [
    "initialize",
    "shutdown",
    "start",
    "stop",
    "settle_fetched_updates",
    "process_update",
    "add_handler",
    "add_error_handler",
    "create_task",
];
