//! The updates that wait for Hermes.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use tokio::sync::{Notify, watch};

use super::no_method;

pub(super) struct Queue {
    items: Mutex<VecDeque<Val>>,
    new: Notify,
    /// The updates that are not done yet, also those in work.
    open: watch::Sender<usize>,
}

/// An update in work. It is done when this goes away.
pub(super) struct Taken {
    pub(super) update: Val,
    queue: Arc<Queue>,
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.queue.open.send_modify(|open| *open -= 1);
    }
}

impl Queue {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            items: Mutex::default(),
            new: Notify::new(),
            open: watch::Sender::new(0),
        })
    }

    fn items(&self) -> std::sync::MutexGuard<'_, VecDeque<Val>> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn put(&self, update: Val) {
        self.open.send_modify(|open| *open += 1);
        self.items().push_back(update);
        self.new.notify_one();
    }

    pub(super) async fn take(self: &Arc<Self>) -> Taken {
        loop {
            let update = self.items().pop_front();
            if let Some(update) = update {
                let queue = Arc::clone(self);
                return Taken { update, queue };
            }
            self.new.notified().await;
        }
    }

    /// Waits until all updates are done.
    pub(super) async fn join(&self) {
        // The sender is in this object, so it does not end before.
        _ = self.open.subscribe().wait_for(|open| *open == 0).await;
    }
}

impl Object for Queue {
    fn class(&self) -> &'static str {
        "asyncio:Queue"
    }

    fn has(&self, name: &str) -> bool {
        ["put", "put_nowait", "join", "qsize"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "put" | "put_nowait" => {
                    self.put(args.need(0, "item")?.clone());
                    Ok(match name {
                        "put" => world.later(async { Ok(Val::None) }),
                        _ => Val::None,
                    })
                }
                "join" => Ok(world.later(async move {
                    self.join().await;
                    Ok(Val::None)
                })),
                "qsize" => Ok(self.items().len().into()),
                _ => Err(no_method(self.class(), name)),
            }
        })
    }
}
