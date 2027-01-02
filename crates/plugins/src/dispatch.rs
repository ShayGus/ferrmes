use std::{
    path::Path,
    sync::{Mutex, PoisonError},
};

use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
    types::{PyCFunction, PyDict, PyTuple},
};
use tokio::sync::oneshot;

use crate::{
    python::{Loader, PluginError},
    turn::Call,
};

/// Result of `pre_gateway_dispatch` for one inbound message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreDispatchResult {
    /// Proceed with normal dispatch.
    Allow,
    /// Drop the message without auth, pairing, or admission.
    Skip(Option<String>),
    /// Replace `event.text` and continue normal dispatch.
    Rewrite(String),
}

/// Result of `post_gateway_admission` for one admitted message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostAdmissionResult {
    /// Proceed to the agent turn.
    Continue,
    /// A plugin handled the message; deliver the optional reply and skip the agent turn.
    Handled(Option<String>),
}

/// Arguments for a `pre_command` plugin hook call.
#[derive(Clone, Debug)]
pub struct PreCommandCall {
    pub surface: String,
    pub command: String,
    pub alias_used: String,
    pub args_raw: String,
    pub session_key: String,
    pub platform: String,
}

/// Result of a side-channel `gateway.adapters[platform].send(...)` call from a plugin.
#[derive(Clone, Debug)]
pub struct AdapterSendOutcome {
    pub success: bool,
    pub message_id: Option<String>,
    pub error: Option<String>,
}

/// Callback invoked when a `pre_gateway_dispatch` plugin calls `gateway.adapters[platform].send(...)`.
pub type AdapterSendFn = Box<
    dyn Fn(&str, &str, &str, Option<&str>, Option<&str>) -> AdapterSendOutcome
        + Send
        + Sync
        + 'static,
>;

/// Callback invoked when a `pre_gateway_dispatch` plugin calls `session_store.append_to_transcript(...)`.
pub type TranscriptAppendFn = Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync + 'static>;

impl Loader {
    /// Whether any loaded plugin in `home` registered a callback for `hook`.
    ///
    /// # Errors
    ///
    /// Returns an error if plugin discovery or Python fails.
    pub fn has_hook(&self, home: &Path, hook: &str) -> Result<bool, PluginError> {
        Python::attach(|python| {
            let result =
                self.dispatch
                    .call_method1(python, "has_hook", (home.as_os_str(), hook))?;
            Ok(result.extract(python)?)
        })
    }

    /// Runs `pre_gateway_dispatch` on the gateway's Python asyncio loop without blocking the caller's thread.
    ///
    /// # Errors
    ///
    /// Returns an error when Python or the asyncio loop fails to schedule or finish the hook.
    pub async fn pre_gateway_dispatch(
        &self,
        home: &Path,
        event_json: &str,
        platforms: &[String],
        on_send: AdapterSendFn,
        on_append: TranscriptAppendFn,
    ) -> Result<PreDispatchResult, PluginError> {
        let (call, receiver) = Python::attach(|python| {
            let send_closure = move |arguments: &Bound<'_, PyTuple>,
                                     _: Option<&Bound<'_, PyDict>>| {
                let (platform, chat_id, content, reply_to, metadata_json): (
                    String,
                    String,
                    String,
                    Option<String>,
                    Option<String>,
                ) = arguments.extract()?;
                let outcome = arguments.py().detach(|| {
                    on_send(
                        &platform,
                        &chat_id,
                        &content,
                        reply_to.as_deref(),
                        metadata_json.as_deref(),
                    )
                });
                Ok::<_, PyErr>((outcome.success, outcome.message_id, outcome.error))
            };
            let send_cb = PyCFunction::new_closure(python, None, None, send_closure)?;

            let append_closure =
                move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                    let (session_id, message_json): (String, String) = arguments.extract()?;
                    let result = arguments
                        .py()
                        .detach(|| on_append(&session_id, &message_json));
                    result.map_err(PyRuntimeError::new_err)
                };
            let append_cb = PyCFunction::new_closure(python, None, None, append_closure)?;

            let future = self.dispatch.call_method1(
                python,
                "start_pre_gateway_dispatch",
                (home.as_os_str(), event_json, platforms, send_cb, append_cb),
            )?;
            let (sender, receiver) =
                oneshot::channel::<PyResult<Option<(String, Option<String>)>>>();
            let sender = Mutex::new(Some(sender));
            let done = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                let result = arguments
                    .get_item(0)?
                    .call_method0("result")
                    .and_then(|value| value.extract::<Option<(String, Option<String>)>>());
                if let Some(sender) = sender.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    drop(sender.send(result));
                }
                Ok::<_, PyErr>(())
            };
            let done = PyCFunction::new_closure(python, None, None, done)?;
            future.call_method1(python, "add_done_callback", (done,))?;
            Ok::<_, PyErr>((Call(Some(future)), receiver))
        })?;
        let mut call = call;
        let result = receiver.await;
        call.0 = None;
        let ended = |_| PyRuntimeError::new_err("the event loop ended before pre_gateway_dispatch");
        let parsed = result.map_err(ended)??;
        Ok(match parsed {
            Some((action, value)) if action == "skip" => PreDispatchResult::Skip(value),
            Some((action, Some(text))) if action == "rewrite" => PreDispatchResult::Rewrite(text),
            _ => PreDispatchResult::Allow,
        })
    }

    /// Runs `post_gateway_admission` on the gateway's Python asyncio loop (bounded by Hermes's hook timeout).
    ///
    /// # Errors
    ///
    /// Returns an error when Python or the asyncio loop fails to schedule or finish the hook.
    pub async fn post_gateway_admission(
        &self,
        home: &Path,
        session_key: &str,
        platform: &str,
        source_json: &str,
        message_id: &str,
        text: &str,
    ) -> Result<PostAdmissionResult, PluginError> {
        let (call, receiver) = Python::attach(|python| {
            let future = self.dispatch.call_method1(
                python,
                "start_post_gateway_admission",
                (
                    home.as_os_str(),
                    session_key,
                    platform,
                    source_json,
                    message_id,
                    text,
                ),
            )?;
            let (sender, receiver) = oneshot::channel::<PyResult<Option<(bool, Option<String>)>>>();
            let sender = Mutex::new(Some(sender));
            let done = move |arguments: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| {
                let result = arguments
                    .get_item(0)?
                    .call_method0("result")
                    .and_then(|value| value.extract::<Option<(bool, Option<String>)>>());
                if let Some(sender) = sender.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    drop(sender.send(result));
                }
                Ok::<_, PyErr>(())
            };
            let done = PyCFunction::new_closure(python, None, None, done)?;
            future.call_method1(python, "add_done_callback", (done,))?;
            Ok::<_, PyErr>((Call(Some(future)), receiver))
        })?;
        let mut call = call;
        let result = receiver.await;
        call.0 = None;
        let ended =
            |_| PyRuntimeError::new_err("the event loop ended before post_gateway_admission");
        let parsed = result.map_err(ended)??;
        Ok(match parsed {
            Some((true, reply)) => PostAdmissionResult::Handled(reply),
            _ => PostAdmissionResult::Continue,
        })
    }

    /// Fires the observer-only `pre_command` plugin hook synchronously on the calling thread.
    ///
    /// # Errors
    ///
    /// Returns an error only if the bridge call itself fails.
    pub fn fire_pre_command(&self, home: &Path, call: &PreCommandCall) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.dispatch.call_method1(
                python,
                "fire_pre_command",
                (
                    home.as_os_str(),
                    call.surface.as_str(),
                    call.command.as_str(),
                    call.alias_used.as_str(),
                    call.args_raw.as_str(),
                    call.session_key.as_str(),
                    call.platform.as_str(),
                ),
            )?;
            Ok(())
        })
    }

    /// Fires the observer-only `gateway_platform_event` plugin hook synchronously on the calling thread.
    ///
    /// # Errors
    ///
    /// Returns an error only if the bridge call itself fails.
    pub fn fire_gateway_platform_event(
        &self,
        home: &Path,
        event_json: &str,
    ) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.dispatch.call_method1(
                python,
                "fire_gateway_platform_event",
                (home.as_os_str(), event_json),
            )?;
            Ok(())
        })
    }
}
