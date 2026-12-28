//! The watchdogs of the loop on which the hooks of the gateway run, see `loop_watchdog.py`.

use std::{sync::Arc, time::Duration};

use pyo3::{
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};
use serde_json::{Map, Value};

use crate::python::{Loader, report};

/// When the loop counts as dead: this many times one after the other, it did not answer in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopLimits {
    /// The pause before each question.
    pub interval: Duration,
    /// The time for the answer.
    pub timeout: Duration,
    pub max_strikes: u32,
}

/// The gateway whose loop has a watchdog. A thread of Python calls these functions just before it ends the process.
pub trait Watched: Send + Sync + 'static {
    /// Notes for the next start and for the person why the process ended. `memory_pressure` is one of the words `ok`,
    /// `elevated`, `critical` and `unknown`.
    fn mark_exited(&self, exit_code: u8, reason: &str, memory_pressure: Option<&str>);

    /// Removes the file with the number of the process.
    fn remove_process_file(&self);

    /// Waits a short time for the last lines of the log. The log takes no more lines then.
    fn drain_log(&self);

    /// What the gateway does now, for the record of a stop that took too long.
    fn snapshot(&self) -> Map<String, Value>;
}

impl Loader {
    /// Ends the process with `exit_code` when the loop does not answer any more, until [`Self::begin_the_stop`].
    pub fn watch_the_loop(&self, gateway: &Arc<impl Watched>, limits: LoopLimits, exit_code: u8) {
        self.tell_the_watchdog(|python, watchdog| {
            let arguments = (
                for_python(python, watchdog, gateway)?,
                limits.interval.as_secs_f64(),
                limits.timeout.as_secs_f64(),
                limits.max_strikes,
                exit_code,
            );
            watchdog.call_method1("start", arguments).map(drop)
        });
    }

    /// Ends the process with `exit_code` when the gateway has not stopped after this time, see [`Self::end_the_stop`].
    pub fn begin_the_stop(&self, gateway: &Arc<impl Watched>, time: Duration, exit_code: u8) {
        self.tell_the_watchdog(|python, watchdog| {
            let gateway = for_python(python, watchdog, gateway)?;
            let arguments = (gateway, time.as_secs_f64(), exit_code);
            watchdog.call_method1("begin_the_stop", arguments).map(drop)
        });
    }

    /// The gateway has stopped. The loop still has to answer once in the time of [`Self::begin_the_stop`].
    pub fn end_the_stop(&self) {
        self.tell_the_watchdog(|_, watchdog| watchdog.call_method0("end_the_stop").map(drop));
    }

    fn tell_the_watchdog(
        &self,
        call: impl FnOnce(Python<'_>, &Bound<'_, PyModule>) -> PyResult<()>,
    ) {
        Python::attach(|python| {
            let result = call(python, self.loop_watchdog.bind(python));
            report(python, result.map(|()| python.None()));
        });
    }
}

/// The gateway as an object of Python with the functions of [`Watched`].
fn for_python<'py, G: Watched>(
    python: Python<'py>,
    watchdog: &Bound<'py, PyModule>,
    gateway: &Arc<G>,
) -> PyResult<Bound<'py, PyAny>> {
    type Call<G> = fn(&G, &Bound<'_, PyTuple>) -> PyResult<Option<String>>;
    let calls: [(&str, Call<G>); 4] = [
        ("mark_exited", |gateway, arguments| {
            let (code, reason, pressure): (u8, String, Option<String>) = arguments.extract()?;
            let mark = || gateway.mark_exited(code, &reason, pressure.as_deref());
            arguments.py().detach(mark);
            Ok(None)
        }),
        ("remove_process_file", |gateway, arguments| {
            arguments.py().detach(|| gateway.remove_process_file());
            Ok(None)
        }),
        ("drain_log", |gateway, arguments| {
            arguments.py().detach(|| gateway.drain_log());
            Ok(None)
        }),
        ("snapshot", |gateway, arguments| {
            let snapshot = arguments.py().detach(|| gateway.snapshot());
            Ok(Some(Value::from(snapshot).to_string()))
        }),
    ];
    let functions = PyDict::new(python);
    for (name, call) in calls {
        let gateway = Arc::clone(gateway);
        let function = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
            call(&gateway, arguments)
        };
        functions.set_item(
            name,
            PyCFunction::new_closure(python, None, None, function)?,
        )?;
    }
    watchdog.getattr("Gateway")?.call((), Some(&functions))
}
