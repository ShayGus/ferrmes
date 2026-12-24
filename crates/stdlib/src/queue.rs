//! `queue.SimpleQueue`. The other queues are in `written`. A thread of the store waits here without holding a real thread, as with the locks of `threading`.

use std::{collections::VecDeque, time::Duration};

use tokio::{
    sync::Notify,
    time::{Instant, timeout_at},
};

use crate::prelude::*;

const SIMPLE: &str = "_queue:SimpleQueue";

#[derive(Default)]
struct Queue {
    items: Mutex<VecDeque<Val>>,
    changed: Notify,
}

impl Object for Queue {
    fn class(&self) -> &'static str {
        SIMPLE
    }
}

/// The time at which a wait ends, from the arguments `block` and `timeout`.
fn end_of(args: &Args) -> Result<Option<Instant>> {
    let now = Instant::now();
    if !args.flag(1, "block", true) {
        return Ok(Some(now));
    }
    let Some(limit) = args.float(2, "timeout")? else {
        return Ok(None);
    };
    if limit < 0.0 {
        return Err(value_error("'timeout' must be a non-negative number"));
    }
    let limit = Duration::try_from_secs_f64(limit).ok();
    Ok(limit.and_then(|limit| now.checked_add(limit)))
}

fn put(args: &Args) -> Result<()> {
    let own = args.me::<Queue>()?;
    let item = args.given(1, "item").cloned().unwrap_or_default();
    lock(&own.items).push_back(item);
    own.changed.notify_waiters();
    Ok(())
}

/// Tries again after each change, until there is something or the time is over.
async fn get(args: &Args, end: Option<Instant>) -> Result {
    let own = args.me::<Queue>()?;
    let empty = || Error::with_args("_queue:Empty", Vec::new());
    loop {
        let mut changed = std::pin::pin!(own.changed.notified());
        // From here on, a change is not lost.
        changed.as_mut().enable();
        if let Some(item) = lock(&own.items).pop_front() {
            return Ok(item);
        }
        match end {
            Some(end) => timeout_at(end, changed).await.map_err(|_| empty())?,
            None => changed.await,
        }
    }
}

pub(crate) static NAMES: Names = &[
    (
        SIMPLE,
        class!(
            &[],
            quickly!(|_: &Args| Ok::<_, Error>(Val::object(Queue::default())))
        ),
    ),
    ("queue:SimpleQueue", Native::Same(SIMPLE)),
    ("_queue:Empty", Native::Error(&["builtins:Exception"])),
    ("queue:Empty", Native::Same("_queue:Empty")),
    ("_queue:SimpleQueue.put", quick!(put)),
    ("_queue:SimpleQueue.put_nowait", quick!(put)),
    (
        "_queue:SimpleQueue.get",
        calls!(async |args: Args, _: &World| get(&args, end_of(&args)?).await),
    ),
    (
        "_queue:SimpleQueue.get_nowait",
        calls!(async |args: Args, _: &World| get(&args, Some(Instant::now())).await),
    ),
    (
        "_queue:SimpleQueue.qsize",
        quick!(|args: &Args| Ok::<_, Error>(lock(&args.me::<Queue>()?.items).len())),
    ),
    (
        "_queue:SimpleQueue.empty",
        quick!(|args: &Args| Ok::<_, Error>(lock(&args.me::<Queue>()?.items).is_empty())),
    ),
];
