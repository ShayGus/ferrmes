//! Gets the updates: it asks Telegram for them, or Telegram sends them to a server of the gateway.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use ferrmes_net::server::Server;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::{
    app::not_now, bot::BotObject, error_of, field, no_method, queue::Queue, thing::ThingObject,
};
use crate::{
    form::Field,
    hook, listen,
    poll::{self, Again, Begin, Hook, Place},
    things::Thing,
};

const END_OF_LOOP: &str = "_Updater__polling_task_stop_event";
const LAST_QUESTION: &str = "_Updater__polling_cleanup_cb";

pub(super) struct Updater {
    bot: BotObject,
    queue: Arc<Queue>,
    place: Arc<Place>,
    is_open: AtomicBool,
    is_running: AtomicBool,
    /// Only one start or stop runs at a time.
    change: tokio::sync::Mutex<()>,
    work: Mutex<Work>,
}

#[derive(Default)]
struct Work {
    polling: Option<(Val, Begin)>,
    /// Ends the loop that asks Telegram.
    end: CancellationToken,
    /// Hermes puts an own function here, when the last question to Telegram must not go out.
    last_question: Val,
    server: Option<Server>,
}

/// `asyncio.Event`, as far as Hermes uses the one of the library.
struct End(CancellationToken);

impl Object for End {
    fn class(&self) -> &'static str {
        "asyncio:Event"
    }

    fn has(&self, name: &str) -> bool {
        ["set", "is_set"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "set" => {
                    self.0.cancel();
                    Ok(Val::None)
                }
                "is_set" => Ok(self.0.is_cancelled().into()),
                _ => Err(no_method(self.class(), name)),
            }
        })
    }
}

/// A function that does nothing, for example the last question before Hermes changes it.
struct Nothing;

impl Object for Nothing {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, world: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move { Ok(world.later(async { Ok(Val::None) })) })
    }
}

/// What a start wants of Telegram.
async fn begin_of(args: &Args, world: &World) -> Result<Begin> {
    let wanted = match args.named("allowed_updates") {
        Some(wanted) => field(wanted, world).await?,
        None => Value::Null.into(),
    };
    Ok(Begin {
        allowed_updates: match wanted {
            Field::Plain(value) => value,
            _ => Value::Null,
        },
        drop_pending_updates: args.named("drop_pending_updates").map(Val::is_true),
    })
}

fn again(args: &Args) -> Again {
    let times = args
        .named("bootstrap_retries")
        .and_then(Val::int)
        .unwrap_or_default();
    u32::try_from(times).map_or(Again::Always, Again::Times)
}

fn put(bot: &BotObject, queue: &Queue, update: Value) {
    if let Some(update) = Thing::new("Update", update) {
        queue.put(ThingObject::val(update, bot));
    }
}

impl Updater {
    pub(super) fn new(bot: BotObject, queue: Arc<Queue>) -> Arc<Self> {
        Arc::new(Self {
            bot,
            queue,
            place: Arc::default(),
            is_open: AtomicBool::new(false),
            is_running: AtomicBool::new(false),
            change: tokio::sync::Mutex::default(),
            work: Mutex::default(),
        })
    }

    fn work(&self) -> std::sync::MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn open(&self) {
        self.is_open.store(true, Ordering::SeqCst);
    }

    pub(super) fn close(&self) -> Result<()> {
        if self.is_running.load(Ordering::SeqCst) {
            return Err(not_now("This Updater is still running!"));
        }
        self.is_open.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn may_start(&self) -> Result<()> {
        if self.is_running.load(Ordering::SeqCst) {
            return Err(not_now("This Updater is already running!"));
        }
        if !self.is_open.load(Ordering::SeqCst) {
            return Err(not_now(
                "This Updater was not initialized via `Updater.initialize`!",
            ));
        }
        self.is_running.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// `start_polling`
    async fn ask(&self, args: Args, world: &World) -> Result {
        let _change = self.change.lock().await;
        self.may_start()?;
        let result = self.begin_to_ask(&args, world).await;
        if result.is_err() {
            self.is_running.store(false, Ordering::SeqCst);
        }
        result.map(|()| Val::Object(Arc::clone(&self.queue) as _))
    }

    async fn begin_to_ask(&self, args: &Args, world: &World) -> Result<()> {
        let begin = begin_of(args, world).await?;
        poll::begin(self.bot.client(), &begin, None, again(args))
            .await
            .map_err(|error| error_of(&error))?;
        let on_error = args.named("error_callback").cloned().unwrap_or_default();
        let end = CancellationToken::new();
        let (bot, queue, place) = (
            self.bot.clone(),
            Arc::clone(&self.queue),
            Arc::clone(&self.place),
        );
        let (wants, stop, near) = (begin.clone(), end.clone(), world.clone());
        let task = world.start(async move {
            let tell = |error| {
                let (error, on_error, near) = (error_of(&error), on_error.clone(), near.clone());
                async move {
                    if on_error.is_none() {
                        tracing::error!("Exception happened while polling for updates. {error}");
                    } else if let Err(error) = near.run(&on_error, Args::new([error.into()])).await
                    {
                        tracing::error!("Hermes did not take an error of the updates: {error}");
                    }
                }
            };
            let take = |update| put(&bot, &queue, update);
            let result = place.poll(bot.client(), &wants, &stop, tell, take).await;
            result.map_err(|error| error_of(&error))?;
            Ok(Val::None)
        });
        let mut work = self.work();
        work.polling = Some((task, begin));
        work.end = end;
        work.last_question = Val::object(Nothing);
        Ok(())
    }

    /// `start_webhook`
    async fn serve(&self, args: Args, world: &World) -> Result {
        let _change = self.change.lock().await;
        self.may_start()?;
        let result = self.begin_to_serve(&args, world).await;
        if result.is_err() {
            self.is_running.store(false, Ordering::SeqCst);
            self.work().server = None;
        }
        result.map(|()| Val::Object(Arc::clone(&self.queue) as _))
    }

    async fn begin_to_serve(&self, args: &Args, world: &World) -> Result<()> {
        let begin = begin_of(args, world).await?;
        let text = |name: &str| args.named(name).map(Val::to_text);
        let secret = text("secret_token");
        let path = text("url_path").unwrap_or_default();
        let port = args.named("port").and_then(Val::int).unwrap_or(80);
        let port = u16::try_from(port)
            .map_err(|_| Error::new("builtins:OverflowError", "port must be 0-65535."))?;
        let hook = Hook {
            address: text("webhook_url").unwrap_or_default(),
            secret: secret.clone(),
        };
        poll::begin(self.bot.client(), &begin, Some(&hook), again(args))
            .await
            .map_err(|error| error_of(&error))?;
        let (bot, queue) = (self.bot.clone(), Arc::clone(&self.queue));
        let take = move |kind: Option<&str>, own: Option<&[u8]>, body: &[u8]| {
            let update = hook::update(secret.as_deref(), kind, own, body)?;
            put(&bot, &queue, update);
            Ok(())
        };
        let host = text("listen").unwrap_or_default();
        let server = listen::start(&host, port, path, take).await;
        let server = server.map_err(|error| {
            Error::new("builtins:OSError", error.to_string())
                .with("errno", error.raw_os_error().unwrap_or_default())
        })?;
        self.work().server = Some(server);
        Ok(())
    }

    /// `stop`
    async fn stop(&self, world: &World) -> Result {
        let _change = self.change.lock().await;
        if !self.is_running.swap(false, Ordering::SeqCst) {
            return Err(not_now("This Updater is not running!"));
        }
        let (server, polling, last) = {
            let mut work = self.work();
            work.end.cancel();
            let last = std::mem::take(&mut work.last_question);
            (work.server.take(), work.polling.take(), last)
        };
        if let Some(server) = server {
            server.stop().await;
        }
        if let Some((task, begin)) = polling {
            // The loop told its error already.
            _ = world.wait(task).await;
            if last.as_object::<Nothing>().is_some() {
                self.place.mark(self.bot.client(), &begin).await;
            } else {
                world.run(&last, Args::default()).await?;
            }
        }
        Ok(Val::None)
    }
}

impl Object for Updater {
    fn class(&self) -> &'static str {
        "telegram.ext:Updater"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "running" => self.is_running.load(Ordering::SeqCst).into(),
            "bot" => Val::object(self.bot.clone()),
            "update_queue" => Val::Object(Arc::clone(&self.queue) as _),
            END_OF_LOOP => Val::object(End(self.work().end.clone())),
            LAST_QUESTION => self.work().last_question.clone(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == LAST_QUESTION {
            self.work().last_question = value;
        }
        name == LAST_QUESTION
    }

    fn has(&self, name: &str) -> bool {
        [
            "initialize",
            "shutdown",
            "start_polling",
            "start_webhook",
            "stop",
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
            let near = world.clone();
            Ok(match name {
                "initialize" => world.later(async move {
                    self.bot.begin().await.map_err(|error| error_of(&error))?;
                    self.open();
                    Ok(Val::None)
                }),
                "shutdown" => world.later(async move {
                    self.close()?;
                    self.bot.end();
                    Ok(Val::None)
                }),
                "start_polling" => world.later(async move { self.ask(args, &near).await }),
                "start_webhook" => world.later(async move { self.serve(args, &near).await }),
                "stop" => world.later(async move { self.stop(&near).await }),
                _ => return Err(no_method(self.class(), name)),
            })
        })
    }
}
