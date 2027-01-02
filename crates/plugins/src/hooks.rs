//! The hooks of the gateway: folders in `<home>/hooks` with a `HOOK.yaml` and a `handler.py`. They are no plugins, and no
//! setting turns them on or off.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use pyo3::{
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};
use serde_json::{Map, Value};

use crate::python::{Loader, PluginError};

/// How a handler, a task that it left behind, or [`Loader::end_with`] ended the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HookExit {
    pub code: u8,
    /// It raised `KeyboardInterrupt`.
    pub is_interrupt: bool,
}

impl HookExit {
    fn read(exit: &Bound<'_, PyAny>) -> PyResult<Option<Self>> {
        let exit: Option<(u8, bool)> = exit.extract()?;
        Ok(exit.map(|(code, is_interrupt)| Self { code, is_interrupt }))
    }
}

impl Loader {
    /// Runs the loop on which all hooks run, until [`Self::end_hooks`]. Returns earlier with a [`HookExit`] when a hook
    /// ends the program.
    ///
    /// `on_signal` gets the number of each signal that a hook handles with `signal.signal`. The other parts of the program
    /// do not hear of such a signal.
    ///
    /// # Errors
    ///
    /// Returns an error when this is not the thread that called [`Self::start`], and when the loop runs already.
    pub fn run_hooks(
        &self,
        on_signal: impl Fn(i32) + Send + Sync + 'static,
    ) -> Result<Option<HookExit>, PluginError> {
        self.run_hooks_inner(on_signal, None::<fn(u8)>)
    }

    /// Like [`Self::run_hooks`], and also reports whether the loop is idle (`0`), running callbacks (`1`), or closed
    /// (`2`) so callers can match Hermes's single-event-loop blocking when a hook blocks without awaiting.
    ///
    /// # Errors
    ///
    /// Returns an error when this is not the thread that called [`Self::start`], and when the loop runs already.
    pub fn run_hooks_observed(
        &self,
        on_signal: impl Fn(i32) + Send + Sync + 'static,
        on_state: impl Fn(u8) + Send + Sync + 'static,
    ) -> Result<Option<HookExit>, PluginError> {
        self.run_hooks_inner(on_signal, Some(on_state))
    }

    fn run_hooks_inner(
        &self,
        on_signal: impl Fn(i32) + Send + Sync + 'static,
        on_state: Option<impl Fn(u8) + Send + Sync + 'static>,
    ) -> Result<Option<HookExit>, PluginError> {
        Python::attach(|python| {
            let tell = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                let (number,) = arguments.extract()?;
                on_signal(number);
                Ok::<_, PyErr>(())
            };
            let tell = PyCFunction::new_closure(python, None, None, tell)?;
            let state = match on_state {
                Some(on_state) => {
                    let report =
                        move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                            let (value,) = arguments.extract()?;
                            on_state(value);
                            Ok::<_, PyErr>(())
                        };
                    Some(PyCFunction::new_closure(python, None, None, report)?)
                }
                None => None,
            };
            let exit = self.hooks.call_method1(python, "run", (tell, state))?;
            Ok(HookExit::read(exit.bind(python))?)
        })
    }

    /// Schedules `done` to run on the hook event loop's next turn, or calls it immediately if the loop is not running.
    pub fn take_loop_turn(&self, done: impl FnOnce() + Send + 'static) {
        let done = Arc::new(Mutex::new(Some(done)));
        let callback_done = Arc::clone(&done);
        Python::attach(|python| {
            let call = move |_: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                if let Some(done) = callback_done
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                {
                    done();
                }
                Ok::<_, PyErr>(())
            };
            let result = PyCFunction::new_closure(python, None, None, call)
                .and_then(|callback| self.hooks.call_method1(python, "take_turn", (callback,)));
            if result.is_err() {
                if let Some(done) = done.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    done();
                }
                crate::python::report(python, result);
            }
        });
    }

    /// How this error ends a program of Python. Nothing: it is no `SystemExit` and no `KeyboardInterrupt`, so Python
    /// prints it and ends with the code 1.
    ///
    /// # Errors
    ///
    /// Returns an error when `code` of the error is an object that fails.
    pub fn exit_of(&self, error: &PluginError) -> Result<Option<HookExit>, PluginError> {
        Python::attach(|python| {
            let exit = self
                .hooks
                .call_method1(python, "exit_of", (error.for_python(python),))?;
            Ok(HookExit::read(exit.bind(python))?)
        })
    }

    /// Checks a suspected file at the hooks path during home initialization, before the gateway claims ownership.
    ///
    /// # Errors
    ///
    /// Returns the Python storage diagnostic if the path cannot be used as a directory.
    pub fn check_hooks_path(&self, home: &Path) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.hooks
                .call_method1(python, "check_hooks_path", (home.as_os_str(),))?;
            Ok(())
        })
    }

    /// Loads the hooks of a home and prints a line for each one. Returns how many there are, or nothing when the loop
    /// ends. The hooks of a home load once, at the latest with its first event.
    ///
    /// # Errors
    ///
    /// Returns the error that ends the gateway of Hermes, such as the `TypeError` for `events: 5`.
    pub fn load_hooks(&self, home: &Path) -> Result<Option<usize>, PluginError> {
        Python::attach(|python| {
            let count = self
                .hooks
                .call_method1(python, "load", (home.as_os_str(),))?;
            Ok(count.extract(python)?)
        })
    }

    /// Calls the handlers of this home for an event such as `gateway:startup`, one after the other: first those for its
    /// name, then those for `gateway:*`. A handler that fails prints a line and stops nothing. Returns when the last
    /// handler returned. The result is false when the loop ended before.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::load_hooks`].
    pub fn send_to_hooks(
        &self,
        home: &Path,
        event: &str,
        context: &Map<String, Value>,
    ) -> Result<bool, PluginError> {
        let context = serde_json::to_string(context).map_err(PluginError::Context)?;
        Python::attach(|python| {
            let arguments = (home.as_os_str(), event, context);
            let sent = self.hooks.call_method1(python, "emit", arguments)?;
            Ok(sent.extract(python)?)
        })
    }

    /// Calls the handlers of this home for an event such as `command:status` and collects their non-`None` dict results
    /// in order. A handler that fails prints a line and stops nothing.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::load_hooks`].
    pub fn send_to_hooks_collect(
        &self,
        home: &Path,
        event: &str,
        context: &Map<String, Value>,
    ) -> Result<Vec<Value>, PluginError> {
        let context = serde_json::to_string(context).map_err(PluginError::Context)?;
        let raw: String = Python::attach(|python| {
            let arguments = (home.as_os_str(), event, context);
            let collected = self.hooks.call_method1(python, "emit_collect", arguments)?;
            collected.extract(python)
        })?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    /// Makes [`Self::run_hooks`] end with this `SystemExit` or `KeyboardInterrupt`. In Hermes, one from a plugin ends the
    /// loop of the gateway, on which the hooks run too.
    pub fn end_with(&self, error: &PluginError) {
        Python::attach(|python| {
            let arguments = (error.for_python(python),);
            let result = self.hooks.call_method1(python, "end_with", arguments);
            crate::python::report(python, result);
        });
    }

    /// Does what `asyncio` does when the task of a connection fails: it writes the error to the log, and a `SystemExit` or
    /// a `KeyboardInterrupt` ends [`Self::run_hooks`]. `number` is the one of the socket.
    pub fn fail_connection(&self, error: &PluginError, number: i32) {
        Python::attach(|python| {
            let arguments = (error.for_python(python), number);
            let result = self
                .hooks
                .call_method1(python, "fail_connection", arguments);
            crate::python::report(python, result);
        });
    }

    /// Ends the loop. As in Hermes, it waits for the handlers of an event that runs now, and then cancels the tasks that
    /// handlers left behind.
    pub fn end_hooks(&self) {
        Python::attach(|python| {
            crate::python::report(python, self.hooks.call_method0(python, "end"));
        });
    }
}
