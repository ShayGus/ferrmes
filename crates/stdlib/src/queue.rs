//! `queue`. A thread of the store waits here without holding a real thread, as with the locks of `threading`.

use std::{collections::VecDeque, time::Duration};

use tokio::{
    sync::Notify,
    time::{Instant, timeout_at},
};

use crate::prelude::*;

const QUEUE: &str = "queue:Queue";
const STACK: &str = "queue:LifoQueue";
const SIMPLE: &str = "_queue:SimpleQueue";

/// `queue.Queue`, `queue.LifoQueue` and `queue.SimpleQueue`.
struct Queue {
    class: &'static str,
    content: Mutex<Content>,
    /// The largest number of things. 0 is any number.
    most: i64,
    changed: Notify,
}

#[derive(Default)]
struct Content {
    items: VecDeque<Val>,
    /// The things that `task_done` did not count yet.
    open: usize,
}

impl Object for Queue {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "maxsize" if self.class != SIMPLE => Some(self.most.into()),
            "unfinished_tasks" if self.class != SIMPLE => Some(lock(&self.content).open.into()),
            _ => None,
        }
    }
}

impl Queue {
    fn of(class: &'static str, most: i64) -> Val {
        Val::object(Self {
            class,
            content: Mutex::default(),
            most,
            changed: Notify::new(),
        })
    }

    fn is_full(&self, content: &Content) -> bool {
        usize::try_from(self.most).is_ok_and(|most| most > 0 && content.items.len() >= most)
    }

    /// Tries again after each change, until `work` has an answer or the time is over.
    async fn wait<T>(
        &self,
        end: Option<Instant>,
        mut work: impl FnMut(&mut Content) -> Option<T>,
    ) -> Option<T> {
        loop {
            let mut changed = std::pin::pin!(self.changed.notified());
            // From here on, a change is not lost.
            changed.as_mut().enable();
            let answer = work(&mut lock(&self.content));
            if answer.is_some() {
                self.changed.notify_waiters();
                return answer;
            }
            match end {
                Some(end) => timeout_at(end, changed).await.ok()?,
                None => changed.await,
            }
        }
    }
}

/// The time at which a wait ends, from the arguments `block` and `timeout`. The first one is at `place`.
fn end_of(args: &Args, place: usize) -> Result<Option<Instant>> {
    let now = Instant::now();
    if !args.flag(place, "block", true) {
        return Ok(Some(now));
    }
    let Some(limit) = args.float(place + 1, "timeout")? else {
        return Ok(None);
    };
    if limit < 0.0 {
        return Err(value_error("'timeout' must be a non-negative number"));
    }
    let limit = Duration::try_from_secs_f64(limit).ok();
    Ok(limit.and_then(|limit| now.checked_add(limit)))
}

async fn put(args: &Args, end: Option<Instant>) -> Result<()> {
    let own = args.me::<Queue>()?;
    let item = args.given(1, "item").cloned().unwrap_or_default();
    let work = |content: &mut Content| {
        (!own.is_full(content)).then(|| {
            content.items.push_back(item.clone());
            content.open += 1;
        })
    };
    let done = own.wait(end, work).await;
    done.ok_or_else(|| Error::with_args("queue:Full", Vec::new()))
}

async fn get(args: &Args, end: Option<Instant>) -> Result {
    let own = args.me::<Queue>()?;
    let next = if own.class == STACK {
        VecDeque::pop_back
    } else {
        VecDeque::pop_front
    };
    let item = own.wait(end, |content| next(&mut content.items)).await;
    item.ok_or_else(|| Error::with_args("_queue:Empty", Vec::new()))
}

fn task_done(args: &Args) -> Result<()> {
    let own = args.me::<Queue>()?;
    let mut content = lock(&own.content);
    let left = content.open.checked_sub(1);
    content.open = left.ok_or_else(|| value_error("task_done() called too many times"))?;
    drop(content);
    own.changed.notify_waiters();
    Ok(())
}

async fn join(args: Args, _: &World) -> Result<()> {
    let own = args.me::<Queue>()?;
    let is_done = |content: &mut Content| (content.open == 0).then_some(());
    own.wait(None, is_done).await;
    Ok(())
}

fn queue(class: &'static str, args: &Args) -> Result {
    let most = args.whole(0, "maxsize")?.unwrap_or_default();
    Ok(Queue::of(class, most))
}

/// The names of the methods that both classes have.
macro_rules! both {
    ($($method:literal: $work:expr),* $(,)?) => {
        &[
            ("queue:Queue", class!(&[], quickly!(|args: &Args| queue(QUEUE, args)))),
            (STACK, class!(&[QUEUE], quickly!(|args: &Args| queue(STACK, args)))),
            (SIMPLE, class!(&[], quickly!(|_: &Args| Ok::<_, Error>(Queue::of(SIMPLE, 0))))),
            ("queue:SimpleQueue", Native::Same(SIMPLE)),
            ("_queue:Empty", Native::Error(&["builtins:Exception"])),
            ("queue:Empty", Native::Same("_queue:Empty")),
            ("queue:Full", Native::Error(&["builtins:Exception"])),
            ("queue:Queue.full", quick!(|args: &Args| {
                let own = args.me::<Queue>()?;
                let is_full = own.is_full(&lock(&own.content));
                Ok::<_, Error>(is_full)
            })),
            ("queue:Queue.task_done", quick!(task_done)),
            ("queue:Queue.join", calls!(join)),
            $(
                (concat!("queue:Queue.", $method), $work),
                (concat!("_queue:SimpleQueue.", $method), $work),
            )*
        ]
    };
}

pub(crate) static NAMES: Names = both! {
    "put": calls!(async |args: Args, _: &World| put(&args, end_of(&args, 2)?).await),
    "put_nowait": calls!(async |args: Args, _: &World| put(&args, Some(Instant::now())).await),
    "get": calls!(async |args: Args, _: &World| get(&args, end_of(&args, 1)?).await),
    "get_nowait": calls!(async |args: Args, _: &World| get(&args, Some(Instant::now())).await),
    "qsize": quick!(|args: &Args| {
        Ok::<_, Error>(lock(&args.me::<Queue>()?.content).items.len())
    }),
    "empty": quick!(|args: &Args| {
        Ok::<_, Error>(lock(&args.me::<Queue>()?.content).items.is_empty())
    }),
};
