//! The place in the code that writes a line into the log. Rust code has none, and no format of Hermes shows it.

use std::{
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

use ferrmes_objects::{Names, Native, Result, Val};
use futures_util::future::BoxFuture;

use crate::code::{Locals, text};

/// `logging:Logger.findCaller`: what Python gives when it finds no place.
fn find_caller(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async {
        Ok(Val::tuple(vec![
            text("(unknown file)"),
            0.into(),
            text("(unknown function)"),
            Val::None,
        ]))
    })
}

/// When this process began to write lines, in billionths of a second.
fn start() -> Val {
    static START: LazyLock<i64> = LazyLock::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        i64::try_from(now.unwrap_or_default().as_nanos()).unwrap_or_default()
    });
    (*START).into()
}

pub(crate) static NAMES: Names = &[
    crate::code!("logging:Logger.findCaller", find_caller),
    ("logging:_startTime", Native::Value(start)),
];
