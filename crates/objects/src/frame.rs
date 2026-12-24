//! One call of a function of Rust: it answers what the function asks, in place of a Python program.
//!
//! The messages have the form that `rules.py` describes, and [`Frame::perform`] does the same as `_do` there.

use std::{
    collections::HashMap,
    mem,
    pin::pin,
    sync::{Arc, Mutex},
    task::{Poll, Waker},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use ferrmes_base::rules::{
    Done, HermesError, Host, Needs, Reply, Rule,
    values::{ARGUMENT, NAME, NEED, NEW},
};
use futures_util::{
    FutureExt,
    future::{BoxFuture, poll_fn},
};
use indexmap::IndexMap;
use serde_json::{Map, Number, Value, json, value::RawValue};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::{
    Args, Body, Error, Locals, Object, Result, Table, Val, World,
    calls::work_on,
    classes::{ClassObject, Instance},
    code::Gate,
    context::Context,
    error::ErrorObject,
    function::Function,
    moment::DateTime,
    path::Path,
    task::{self, Cancel},
    value::{Set, lock},
    world::{Form, Record, RecordKind},
};

/// A call that is ready to start.
pub(crate) enum Work {
    Rule(Arc<Frame>),
    Code(Body, Locals, Arc<Gate>),
}

pub(crate) struct Frame {
    world: World,
    rule: &'static Rule,
    name: String,
    /// The module whose names the function sees.
    home: String,
    args: IndexMap<String, Val>,
    /// The objects that the function knows by a number.
    objects: Mutex<HashMap<u64, Val>>,
    /// The scopes that are open, by the number of the call that entered them.
    scopes: Mutex<IndexMap<u64, Val>>,
    found: Mutex<HashMap<&'static str, Val>>,
    sent: Mutex<HashMap<&'static str, String>>,
    /// The error of the last call that had one. When the function writes about an error, it is this one.
    last_error: Mutex<Option<Error>>,
    /// Whether it waits for the work of the `async` functions that it calls.
    is_async: bool,
    /// The calls of a function that can make more than one at a time.
    calls: Option<Mutex<Calls>>,
    /// What a generator gives to its caller, and the way back.
    gate: Arc<Gate>,
}

#[derive(Default)]
struct Calls {
    open: Vec<OpenCall>,
    waker: Option<Waker>,
}

struct OpenCall {
    cancel: Arc<Cancel>,
    /// Nobody asks this call to end any more.
    is_stopped: bool,
    /// It ends when the function does not wait for the call any more.
    is_wanted: Arc<Mutex<Option<oneshot::Sender<Reply>>>>,
    work: BoxFuture<'static, ()>,
}

/// Whether a call writes the error of an `except` block into the log: `logger.exception(text)`, or
/// `logger.error(text, exc_info=True)`.
fn names_the_error(message: &Value) -> bool {
    let path = message.get("do").and_then(Value::as_str);
    let method = path.and_then(|path| path.rsplit('.').next());
    method == Some("exception") || message.pointer("/named/exc_info") == Some(&Value::Bool(true))
}

/// The number of an object, as `id` gives it. It is the same while the object lives.
pub(crate) fn number_of(value: &Val) -> u64 {
    let address = match value {
        Val::Object(object) => Arc::as_ptr(object).cast::<()>().addr(),
        Val::List(list) => Arc::as_ptr(list).addr(),
        Val::Dict(dict) => Arc::as_ptr(dict).addr(),
        Val::Set(set) => Arc::as_ptr(set).addr(),
        Val::Text(text) => text.as_ptr().addr(),
        Val::Tuple(items) => items.as_ptr().addr(),
        Val::Bytes(bytes) => bytes.as_ptr().addr(),
        Val::None => 1,
        Val::Bool(value) => 2 + usize::from(*value),
        Val::Int(_) | Val::Float(_) => 5,
    };
    address as u64
}

impl Work {
    pub(crate) fn new(
        world: &World,
        function: &Function,
        args: IndexMap<String, Val>,
        is_async: bool,
    ) -> Result<Self> {
        if let Some(body) = function.body(world) {
            let gate = Arc::default();
            let locals = Locals::new(world.clone(), args, Arc::clone(&gate));
            return Ok(Self::Code(body, locals, gate));
        }
        let Some(rule) = world.rule(&function.name) else {
            tracing::error!(name = function.name, "this function is not in Rust yet");
            let text = format!("{} is not in Rust yet", function.name);
            return Err(Error::new("builtins:NotImplementedError", text));
        };
        Ok(Self::Rule(Arc::new(Frame {
            world: world.clone(),
            rule,
            name: function.name.clone(),
            home: function.home.clone(),
            args,
            objects: Mutex::default(),
            scopes: Mutex::default(),
            found: Mutex::default(),
            sent: Mutex::default(),
            last_error: Mutex::default(),
            is_async,
            calls: (is_async && !rule.is_in_step()).then(Mutex::default),
            gate: Arc::default(),
        })))
    }

    pub(crate) fn gate(&self) -> Arc<Gate> {
        Arc::clone(match self {
            Self::Rule(frame) => &frame.gate,
            Self::Code(_, _, gate) => gate,
        })
    }

    /// Whether the function itself learns that somebody ends its task, and says what happens then.
    pub(crate) fn has_code(&self) -> bool {
        matches!(self, Self::Code(..))
    }

    pub(crate) async fn run(self) -> Result {
        let frame = match self {
            Self::Rule(frame) => frame,
            Self::Code(body, locals, _) => return body(locals).await,
        };
        tracing::trace!(name = frame.name, "starts");
        let args = frame.encoded_args()?;
        let needs = frame.look_up_needs().await;
        let cancelled = CancellationToken::new();
        let host: Arc<dyn Host> = Arc::clone(&frame) as _;
        let work = frame.rule.run(args, needs, host, cancelled.clone());
        let done = match frame.calls {
            Some(_) => frame.drive(work, &cancelled).await,
            None => Ok(work.await),
        };
        let result = match done {
            Ok(done) => frame.end(done).await,
            Err(error) => Err(error),
        };
        let result = frame.leave_all(result).await;
        match &result {
            Ok(_) => tracing::trace!(name = frame.name, "ends"),
            Err(error) => tracing::debug!(name = frame.name, %error, "ended with an error"),
        }
        result
    }
}

impl Frame {
    /// Runs a function that can make many calls at a time, and its calls. A cancel ends the function, and the calls
    /// that it waited for get to know it.
    async fn drive(
        &self,
        work: impl Future<Output = Done>,
        cancelled: &CancellationToken,
    ) -> Result<Done> {
        let here = task::here();
        let has_end = self.rule.has_end();
        {
            let mut work = pin!(work);
            let mut asked = Box::pin(here.cancel.asked());
            let done = poll_fn(|context| {
                loop {
                    if let Poll::Ready(done) = work.as_mut().poll(context) {
                        return Poll::Ready(Some(done));
                    }
                    let is_moved = self.poll_calls(context);
                    if asked.poll_unpin(context).is_ready() {
                        if !has_end || cancelled.is_cancelled() {
                            return Poll::Ready(None);
                        }
                        cancelled.cancel();
                        asked = Box::pin(here.cancel.asked());
                    } else if !is_moved {
                        return Poll::Pending;
                    }
                }
            })
            .await;
            if let Some(done) = done {
                self.let_go();
                return Ok(done);
            }
        }
        // As in Python, the end of a function comes after the end of those that it waited for.
        let calls = self
            .calls
            .as_ref()
            .map_or_default(|calls| mem::take(&mut lock(calls).open));
        for call in calls {
            if !call.is_stopped {
                call.cancel.ask();
            }
            call.work.await;
        }
        Err(task::cancelled())
    }

    /// Goes on with the open calls. The answer is whether one of them ended.
    fn poll_calls(&self, context: &mut std::task::Context<'_>) -> bool {
        let Some(calls) = &self.calls else {
            return false;
        };
        let mut open = {
            let mut calls = lock(calls);
            calls.waker = Some(context.waker().clone());
            mem::take(&mut calls.open)
        };
        let count = open.len();
        open.retain_mut(|call| {
            let is_gone = lock(&call.is_wanted)
                .as_ref()
                .is_some_and(oneshot::Sender::is_closed);
            if is_gone && !call.is_stopped {
                call.is_stopped = true;
                call.cancel.ask();
            }
            call.work.poll_unpin(context).is_pending()
        });
        let is_moved = open.len() < count;
        let mut calls = lock(calls);
        let is_new = !calls.open.is_empty();
        open.append(&mut calls.open);
        calls.open = open;
        is_moved || is_new
    }

    /// The function ended. Its open calls get to know that nobody waits for them, and end alone.
    fn let_go(&self) {
        let calls = self
            .calls
            .as_ref()
            .map_or_default(|calls| mem::take(&mut lock(calls).open));
        for call in calls {
            if !call.is_stopped {
                call.cancel.ask();
            }
            tokio::spawn(Context::current().scope(call.work));
        }
    }

    fn encoded_args(&self) -> Result<HashMap<String, Box<RawValue>>> {
        let mut args = HashMap::new();
        for (name, value) in &self.args {
            let is_kept = self.rule.kept().contains(&name.as_str()) && !value.is_none();
            let value = if is_kept {
                self.keep(value)
            } else {
                self.encode(value)
            };
            args.insert(name.clone(), raw(&value)?);
        }
        let home = self.world.variable("HERMES_HOME");
        let number = std::process::id();
        for (name, value) in [
            ("$HERMES_HOME", json!(home)),
            ("$PID", json!(number)),
            ("$HERE", json!(number)),
        ] {
            args.insert(name.to_owned(), raw(&value)?);
        }
        Ok(args)
    }

    // The needs.

    /// What the function reads besides its arguments. Something that is not there stays out.
    async fn look_up_needs(&self) -> Needs {
        let mut needs = Needs::new();
        for need in self.rule.needs() {
            let Ok(value) = self.look_up(need).await else {
                lock(&self.sent).remove(need);
                continue;
            };
            let Ok(text) = raw(&self.encode(&value)) else {
                continue;
            };
            lock(&self.found).insert(need, value);
            if lock(&self.sent)
                .insert(need, text.get().to_owned())
                .as_deref()
                != Some(text.get())
            {
                needs.insert((*need).to_owned(), text);
            }
        }
        needs
    }

    fn look_up<'a>(&'a self, need: &'a str) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if let Some((need, fields)) = need.split_once('[') {
                let all = self.look_up(need).await?;
                let mut items = Vec::new();
                let all = if all.is_true() {
                    self.world.items(&all).await?
                } else {
                    Vec::new()
                };
                for item in all {
                    let mut known = Vec::new();
                    for name in fields.trim_end_matches(']').split(',') {
                        if let Ok(value) = self.world.get(&item, name).await {
                            known.push((name.to_owned(), value));
                        }
                    }
                    items.push(known.into_iter().collect::<Val>());
                }
                return Ok(items.into_iter().collect());
            }
            if let Some((need, method)) = need.split_once("().") {
                let value = self.look_up(&format!("{need}()")).await?;
                return self
                    .world
                    .call(&value, method.trim_end_matches("()"), Args::default())
                    .await;
            }
            let path = need.trim_end_matches("()");
            let value = match path.rsplit_once(':') {
                Some(("$env", name)) => {
                    let missing = || Error::new("builtins:KeyError", name);
                    Val::from(self.world.variable(name).ok_or_else(missing)?)
                }
                Some(("", name)) => self.world.look_up(&format!("{}:{name}", self.home)).await?,
                Some(_) => self.world.look_up(path).await?,
                None => match path.strip_prefix('.') {
                    Some(path) => self.argument(path).await?,
                    None => self.argument(&format!("self.{path}")).await?,
                },
            };
            if need.ends_with("()") {
                let value = self.world.call(&value, "__call__", Args::default()).await?;
                return Ok(value);
            }
            Ok(value)
        })
    }

    async fn argument(&self, path: &str) -> Result {
        let (name, rest) = path.split_once('.').unwrap_or((path, ""));
        let value = self
            .args
            .get(name)
            .ok_or_else(|| Error::new("builtins:KeyError", name))?;
        self.world.get(value, rest).await
    }

    // The calls of the function.

    async fn perform(self: &Arc<Self>, message: Value) -> Reply {
        let has_changes = message.get("set").is_some();
        let shown = tracing::enabled!(tracing::Level::DEBUG).then(|| message.to_string());
        if let Some(message) = &shown {
            tracing::trace!(name = self.name, message, "calls");
        }
        let error = names_the_error(&message).then(|| lock(&self.last_error).clone());
        let result = match error.flatten() {
            Some(error) => work_on(error, self.act(message)).await,
            None => self.act(message).await,
        };
        if let Err(error) = &result {
            if let Some(message) = &shown {
                tracing::debug!(name = self.name, message, %error, "a call ended with an error");
            }
            *lock(&self.last_error) = Some(error.clone());
        }
        let needs = if has_changes {
            self.look_up_needs().await
        } else {
            Needs::new()
        };
        let result = match result.and_then(|value| raw(&value)) {
            Ok(value) => Ok(value),
            Err(error) => Err(self.hermes_error(&error)),
        };
        (result, needs)
    }

    async fn act(self: &Arc<Self>, mut message: Value) -> Result<Value> {
        let mut take = |name: &str| message.get_mut(name).map(Value::take);
        self.change(
            take("set").unwrap_or_default(),
            &take("log").unwrap_or_default(),
        )
        .await?;
        if let Some(number) = take("leave") {
            let error = match take("error").filter(|error| !error.is_null()) {
                Some(error) => Some(self.error_of(error).await?),
                None => None,
            };
            let scope = number
                .as_u64()
                .and_then(|number| lock(&self.scopes).shift_remove(&number));
            let left = match scope {
                Some(scope) => leave(&self.world, &scope, error).await?,
                None => Val::None,
            };
            return Ok(self.encode(&left));
        }
        if let Some(value) = take("yield") {
            let value = self.decode(value).await?;
            let given = self.gate.give(value).await?;
            return Ok(if take("as").is_some() && !given.is_none() {
                self.keep(&given)
            } else {
                self.encode(&given)
            });
        }
        let form = take("as");
        let form = form.as_ref().and_then(Value::as_str);
        let number = take("call")
            .and_then(|number| number.as_u64())
            .unwrap_or_default();
        let on = self.decode(take("on").unwrap_or_default()).await?;
        let path = take("do").unwrap_or_default();
        let path = path.as_str().unwrap_or_default();
        let args = match take("args") {
            Some(args) => {
                let mut all = Args::default();
                for item in into_items(args) {
                    all.items.push(self.decode(item).await?);
                }
                if let Some(Value::Object(named)) = take("named") {
                    for (name, value) in named {
                        all.named.push((name, self.decode(value).await?));
                    }
                }
                Some(all)
            }
            None => None,
        };
        let wanted = match form {
            None => Form::Value,
            Some("later" | "scope") => Form::Later,
            Some(_) => Form::Object,
        };
        let (value, is_ready) = self.world.ask(&on, path, args, wanted).await?;
        let value = if is_ready || !self.is_async || task::is_of_thread(&value) {
            value
        } else {
            self.world.wait(value).await?
        };
        if form == Some("scope") {
            let entered = enter(&self.world, &value).await?;
            lock(&self.scopes).insert(number, value);
            return Ok(if entered.is_none() {
                Value::Null
            } else {
                self.keep(&entered)
            });
        }
        if form.is_some() && !value.is_none() {
            return Ok(self.keep(&value));
        }
        Ok(self.encode(&value))
    }

    /// The new values and the lines for the log that come with a message.
    async fn change(&self, set: Value, log: &Value) -> Result<()> {
        if let Value::Object(set) = set {
            for (what, value) in set {
                let value = self.decode(value).await?;
                let (owner, path) = what.split_once('.').unwrap_or((&what, ""));
                let missing = || Error::new("builtins:KeyError", owner);
                let owner = self.args.get(owner).ok_or_else(missing)?;
                match path.rsplit_once('.') {
                    Some((path, name)) => {
                        self.world
                            .set(&self.world.get(owner, path).await?, name, value)
                            .await?;
                    }
                    None if !path.is_empty() => self.world.set(owner, path, value).await?,
                    None => fill(owner, &value),
                }
            }
        }
        for line in log.as_array().into_iter().flatten() {
            if let (Some(level), Some(text)) = (line[0].as_str(), line[1].as_str()) {
                let write = self.world.log(&self.home, level, text);
                let error = lock(&self.last_error).clone();
                match error.filter(|_| level == "exception") {
                    Some(error) => work_on(error, write).await,
                    None => write.await,
                }
            }
        }
        Ok(())
    }

    async fn end(&self, done: Done) -> Result {
        let Done {
            answer,
            changes,
            log,
        } = done;
        self.change(changes.into(), &json!(log)).await?;
        match answer {
            Some(Ok(value)) => self.decode(value).await,
            Some(Err(error)) => Err(self.error_of(json!(error)).await?),
            // The rule knows only the usual arguments, and the code of the function knows all of them.
            None if let Some(body) = self.world.code(&self.name) => {
                let locals = Locals::new(
                    self.world.clone(),
                    self.args.clone(),
                    Arc::clone(&self.gate),
                );
                body(locals).await
            }
            // Another program can have the function too, when it is not one of the gateway itself.
            None if let Some(outside) = self.world.outside_of_helper(&self.name) => {
                let args = Some(self.own_args());
                let world = &self.world;
                outside
                    .ask(None, &self.name, args, Form::Later, world)
                    .await
            }
            None => {
                tracing::error!(name = self.name, "Rust has no answer for these arguments");
                let text = format!("Rust has no answer of {} for these arguments", self.name);
                Err(Error::new("builtins:NotImplementedError", text))
            }
        }
    }

    /// The arguments as the caller gave them.
    fn own_args(&self) -> Args {
        let text = self.world.function_text(&self.name);
        let params = text.iter().flat_map(|text| &text.params);
        let mut args = Args::default();
        for param in params {
            let Some(value) = self.args.get(&param.name).cloned() else {
                continue;
            };
            match (param.kind.as_str(), value) {
                ("*", Val::Tuple(items)) => args.items.extend(items.iter().cloned()),
                ("**", Val::Dict(more)) => {
                    let more = more.items().clone().into_iter();
                    args.named
                        .extend(more.map(|(name, value)| (name.0.to_text(), value)));
                }
                ("=", value) => args.named.push((param.name.clone(), value)),
                (_, value) => args.items.push(value),
            }
        }
        args
    }

    /// Ends the scopes that the function left open.
    async fn leave_all(&self, mut result: Result) -> Result {
        loop {
            let Some((_, scope)) = lock(&self.scopes).pop() else {
                return result;
            };
            let error = result.as_ref().err().cloned();
            if let Err(error) = leave(&self.world, &scope, error).await {
                result = Err(error);
            }
        }
    }

    // The values.

    fn keep(&self, value: &Val) -> Value {
        let number = number_of(value);
        lock(&self.objects).insert(number, value.clone());
        json!({"$ref": number})
    }

    /// The value as JSON, in the format of `wire.py`.
    fn encode(&self, value: &Val) -> Value {
        match value {
            Val::None => Value::Null,
            Val::Bool(value) => (*value).into(),
            Val::Int(number) => match (i64::try_from(*number), u64::try_from(*number)) {
                (Ok(number), _) => number.into(),
                (_, Ok(number)) => number.into(),
                _ => json!({"$int": number.to_string()}),
            },
            Val::Float(number) => Number::from_f64(*number)
                .map_or_else(|| json!({"$float": value.repr()}), Value::Number),
            Val::Text(text) => (**text).into(),
            Val::Bytes(bytes) => json!({"$bytes": BASE64_STANDARD.encode(bytes)}),
            Val::Tuple(items) => json!({"$tuple": self.encode_all(items.iter())}),
            Val::List(list) => {
                let items = list.items().clone();
                self.encode_all(items.iter())
            }
            Val::Dict(dict) => {
                let items = dict.items().clone();
                self.encode_dict(&items)
            }
            Val::Set(set) => {
                let items: Vec<_> = set.items().keys().map(|key| key.0.clone()).collect();
                json!({"$set": self.encode_all(items.iter()), "frozen": set.is_frozen})
            }
            Val::Object(object) => self.encode_object(object, value),
        }
    }

    fn encode_all<'a>(&self, items: impl Iterator<Item = &'a Val>) -> Value {
        items.map(|item| self.encode(item)).collect()
    }

    fn encode_dict(&self, items: &Table) -> Value {
        if items
            .keys()
            .all(|key| key.text().is_some_and(|name| !name.starts_with('$')))
        {
            let items = items
                .iter()
                .filter_map(|(key, value)| Some((key.text()?.to_owned(), self.encode(value))));
            return Value::Object(items.collect());
        }
        let items: Vec<_> = items
            .iter()
            .map(|(key, value)| json!([self.encode(&key.0), self.encode(value)]))
            .collect();
        json!({"$map": items})
    }

    fn encode_object(&self, object: &Arc<dyn Object>, value: &Val) -> Value {
        if let Some(object) = value.as_object::<Instance>() {
            if object.class.is_enumeration() {
                let value = object.field("_value_").unwrap_or_default();
                return json!({"$enum": object.class.name, "v": self.encode(&value)});
            }
            if object.class.is_record() || object.class.is_named_tuple() {
                let fields = object.record();
                let fields: Map<_, _> = fields
                    .iter()
                    .map(|(name, value)| (name.clone(), self.encode(value)))
                    .collect();
                return json!({"$": object.class.name, "f": fields});
            }
            // Hermes changes this one with its methods, so it is an object and not only its content.
            if let Some(content) = object
                .content()
                .filter(|_| object.class.name != "gateway.session_authority:LiveSession")
            {
                return self.encode(&content);
            }
            return self.keep(value);
        }
        if let Some(error) = value.as_object::<ErrorObject>() {
            return self.encode_error(&Error(error));
        }
        if let Some(class) = value.as_object::<ClassObject>() {
            return json!({"$class": class.0.name});
        }
        if let Some(class) = value
            .as_object::<Function>()
            .filter(|function| function.is_class)
        {
            return json!({"$class": class.name});
        }
        if let Some(path) = Path::get(value) {
            return json!({"$path": path});
        }
        if let Some(parts) = object.parts() {
            let parts = parts
                .iter()
                .map(|(name, value)| (name.clone(), self.encode(value)));
            return json!({"$": object.class(), "f": parts.collect::<Map<_, _>>()});
        }
        if let Some(Record { class, fields, .. }) = self.world.record(value)
            && let Some((_, value)) = fields.iter().find(|(name, _)| name == "_value_")
        {
            return json!({"$enum": class, "v": self.encode(value)});
        }
        if object.class() == "datetime:datetime"
            && let Some(text) = DateTime::write(value)
        {
            return json!({"$time": text});
        }
        match object.plain() {
            Some(plain) => self.encode(&plain),
            None => self.keep(value),
        }
    }

    pub(crate) fn encode_error(&self, error: &Error) -> Value {
        let value = Val::from(error.clone());
        let object = number_of(&value);
        lock(&self.objects).insert(object, value);
        let (args, fields, cause) = error.0.parts();
        let args = self.encode_all(args.iter());
        let fields: Map<_, _> = fields
            .iter()
            .filter(|(name, _)| !name.starts_with("__"))
            // The answer of a server can hold the error that holds this answer.
            .map(|(name, value)| {
                (
                    name.clone(),
                    if value.as_object::<ErrorObject>().is_some() {
                        self.keep(value)
                    } else {
                        self.encode(value)
                    },
                )
            })
            .collect();
        let mut parts = json!({"$": error.class(), "args": args, "attrs": fields, "text": error.text(), "object": {"$ref": object}});
        if let Some(cause) = cause {
            parts["cause"] = json!({"$": cause.class(), "args": [cause.text()], "attrs": {}});
        }
        parts
    }

    fn hermes_error(&self, error: &Error) -> HermesError {
        serde_json::from_value(self.encode_error(error))
            .unwrap_or_else(|_| HermesError::new(error.class(), error.text()))
    }

    /// The value of JSON in the format of `wire.py`. A dictionary with a name such as `$ref` that is no value of the
    /// wire stays a dictionary.
    fn decode(&self, value: Value) -> BoxFuture<'_, Result> {
        Box::pin(async move {
            let fields = match value {
                Value::Array(items) => {
                    let mut all = Vec::with_capacity(items.len());
                    for item in items {
                        all.push(self.decode(item).await?);
                    }
                    return Ok(all.into_iter().collect());
                }
                Value::Object(fields) => fields,
                plain => return Ok(Val::from_json(plain)),
            };
            if let Some(tag) = fields.keys().next().filter(|tag| tag.starts_with('$')) {
                let tag = tag.clone();
                if let Some(value) = self.decode_tagged(&tag, &fields).await? {
                    return Ok(value);
                }
            }
            let mut all = Vec::with_capacity(fields.len());
            for (name, value) in fields {
                all.push((name, self.decode(value).await?));
            }
            Ok(all.into_iter().collect())
        })
    }

    async fn decode_list(&self, value: &Value) -> Result<Vec<Val>> {
        let mut all = Vec::new();
        for item in value.as_array().into_iter().flatten() {
            all.push(self.decode(item.clone()).await?);
        }
        Ok(all)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "there is one arm for each form, and each arm is short"
    )]
    async fn decode_tagged(&self, tag: &str, fields: &Map<String, Value>) -> Result<Option<Val>> {
        let value = &fields[tag];
        let text = value.as_str();
        if let Some(text) = text {
            if tag == *ARGUMENT {
                return self.argument(text).await.map(Some);
            }
            if tag == *NAME {
                return self.named(text).await.map(Some);
            }
            if tag == *NEED {
                return Ok(lock(&self.found).get(text).cloned());
            }
            if tag == *NEW {
                let mut args = Args::new(self.decode_list(&fields["args"]).await?);
                for (name, value) in fields
                    .get("named")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                {
                    args.named
                        .push((name.clone(), self.decode(value.clone()).await?));
                }
                let class = self.named(text).await?;
                return self.world.call(&class, "__call__", args).await.map(Some);
            }
        }
        Ok(match (tag, value, text) {
            ("$ref", Value::Number(number), _) => number
                .as_u64()
                .and_then(|number| lock(&self.objects).get(&number).cloned()),
            ("$tuple", Value::Array(_), _) => Some(Val::tuple(self.decode_list(value).await?)),
            ("$set", Value::Array(_), _) => {
                let items = self.decode_list(value).await?;
                let items = items
                    .into_iter()
                    .map(|item| (item.into(), Val::None))
                    .collect();
                let is_frozen = fields
                    .get("frozen")
                    .and_then(Value::as_bool)
                    .unwrap_or_default();
                Some(Val::Set(Arc::new(Set::new(items, is_frozen))))
            }
            ("$map", Value::Array(pairs), _) => {
                let mut all = Vec::new();
                for pair in pairs {
                    all.push((
                        self.decode(pair[0].clone()).await?,
                        self.decode(pair[1].clone()).await?,
                    ));
                }
                Some(all.into_iter().collect())
            }
            ("$codes", Value::Array(codes), _) => {
                let codes = codes
                    .iter()
                    .filter_map(Value::as_u64)
                    .filter_map(|code| u32::try_from(code).ok());
                Some(
                    codes
                        .map(|code| char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
                        .collect::<String>()
                        .into(),
                )
            }
            ("$bytes", _, Some(text)) => BASE64_STANDARD.decode(text).ok().map(Val::from),
            ("$path", _, Some(text)) => Some(Path::of(text)),
            ("$time", _, Some(text)) => DateTime::read(text),
            ("$float", _, Some(text)) => text.parse::<f64>().ok().map(Val::from),
            ("$int", _, Some(text)) => text.parse::<i128>().ok().map(Val::from),
            ("$class", _, Some(text)) => self.named(text).await.ok(),
            ("$enum", _, Some(name)) if fields.contains_key("v") => {
                let value = self.decode(fields["v"].clone()).await?;
                let class = match self.world.class(name) {
                    Some(class) => Val::object(ClassObject(class)),
                    // Python has the class.
                    None => self.world.look_up(name).await?,
                };
                Some(
                    self.world
                        .call(&class, "__call__", Args::new([value]))
                        .await?,
                )
            }
            ("$", _, Some(class))
                if fields.contains_key("args")
                    && self.world.comes_from(class, "builtins:BaseException") =>
            {
                Some(self.error_of(Value::Object(fields.clone())).await?.into())
            }
            ("$", _, Some(class)) if fields.contains_key("f") => match self.world.class(class) {
                Some(class) if class.is_record() || class.is_named_tuple() => {
                    let object = Instance::empty(&class);
                    for (name, value) in fields["f"].as_object().into_iter().flatten() {
                        object.set(name, self.decode(value.clone()).await?);
                    }
                    Some(Val::Object(object))
                }
                Some(_) => None,
                // Python has the class. It gets these fields and makes the object.
                None => {
                    let mut parts = Vec::new();
                    for (name, value) in fields["f"].as_object().into_iter().flatten() {
                        parts.push((name.clone(), self.decode(value.clone()).await?));
                    }
                    Some(self.world.make_record(Record {
                        kind: RecordKind::Data,
                        class: class.to_owned(),
                        is_frozen: true,
                        fields: parts,
                    }))
                }
            },
            _ => None,
        })
    }

    /// A name of a module, as this function sees it.
    async fn named(&self, name: &str) -> Result {
        if let Some(kind) = name.strip_prefix("ferrmes_rules:RULES.") {
            return Ok(Val::object(Inner {
                home: self.home.clone(),
                is_scope: kind == "scope",
            }));
        }
        let name = name
            .strip_prefix(':')
            .map_or_else(|| name.to_owned(), |name| format!("{}:{name}", self.home));
        self.world.look_up(&name).await
    }

    fn error_of(&self, error: Value) -> BoxFuture<'_, Result<Error>> {
        Box::pin(async move {
            let known = error["object"]
                .as_object()
                .filter(|object| object.len() == 1)
                .cloned();
            let known = match known {
                Some(object) => self
                    .decode(Value::Object(object))
                    .await?
                    .as_object::<ErrorObject>()
                    .map(Error),
                None => None,
            };
            let cause = match error.get("cause").filter(|cause| !cause.is_null()) {
                Some(cause) => Some(self.error_of(cause.clone()).await?),
                None => None,
            };
            let made = if let Some(error) = known {
                error
            } else {
                let class = error["$"].as_str().unwrap_or("builtins:Exception");
                let made = Error::with_args(class, self.decode_list(&error["args"]).await?);
                for (name, value) in error["attrs"].as_object().into_iter().flatten() {
                    made.0.set(name, self.decode(value.clone()).await?);
                }
                made
            };
            if let Some(cause) = cause {
                made.0.set_cause(cause);
            }
            Ok(made)
        })
    }
}

impl Host for Frame {
    fn ask(self: Arc<Self>, message: Value) -> BoxFuture<'static, Reply> {
        let Some(calls) = &self.calls else {
            return Box::pin(async move { self.perform(message).await });
        };
        // The start and the end of a scope are parts of the function itself: `asyncio.timeout` ends the function.
        let is_part = message.get("as").and_then(Value::as_str) == Some("scope")
            || message.get("leave").is_some();
        let here = task::here();
        let cancel = if is_part {
            Arc::clone(&here.cancel)
        } else {
            Arc::default()
        };
        let (sender, answer) = oneshot::channel();
        let is_wanted = Arc::new(Mutex::new(Some(sender)));
        let (frame, wanted) = (Arc::clone(&self), Arc::clone(&is_wanted));
        let place = task::Here {
            cancel: Arc::clone(&cancel),
            ..here
        };
        let work = Box::pin(task::within(place, async move {
            let reply = frame.perform(message).await;
            if let Some(sender) = lock(&wanted).take() {
                sender.send(reply).ok();
            }
        }));
        let mut calls = lock(calls);
        calls.open.push(OpenCall {
            cancel,
            is_stopped: is_part,
            is_wanted,
            work,
        });
        if let Some(waker) = &calls.waker {
            waker.wake_by_ref();
        }
        drop(calls);
        Box::pin(async move {
            let ended = |_| {
                (
                    Err(HermesError::new("asyncio.exceptions:CancelledError", "")),
                    Needs::new(),
                )
            };
            answer.await.unwrap_or_else(ended)
        })
    }
}

/// `RULES.inner` and `RULES.scope` of `rules.py`: they make a function of Rust that Hermes can call, or a scope.
struct Inner {
    home: String,
    is_scope: bool,
}

impl Object for Inner {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        _name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let name = args.text(0, "name")?;
            let known = match args.get(1, "known") {
                Some(Val::Dict(known)) => known
                    .items()
                    .iter()
                    .map(|(name, value)| (name.0.to_text(), value.clone()))
                    .collect(),
                _ => Vec::new(),
            };
            let parameters = match args.get(2, "parameters") {
                Some(Val::List(names)) => names.items().iter().map(Val::to_text).collect(),
                _ => Vec::new(),
            };
            let same = self.home.split(':').next() == name.split(':').next();
            let home = if same {
                self.home.clone()
            } else {
                name.split(':').next().unwrap_or_default().to_owned()
            };
            let kinds: &[&str] = if self.is_scope {
                &["steps", "scope"]
            } else if world.rule(name).is_some_and(Rule::is_in_step) {
                &["async"]
            } else {
                &[]
            };
            let function = Function::inner(name, home, known, parameters, kinds);
            if self.is_scope {
                return world
                    .call_function(&Arc::new(function), Args::default())
                    .await;
            }
            Ok(Val::object(function))
        })
    }
}

fn raw(value: &Value) -> Result<Box<RawValue>> {
    serde_json::value::to_raw_value(value)
        .map_err(|error| Error::new("builtins:TypeError", error.to_string()))
}

fn into_items(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

/// Gives a list, a dictionary or a set the content of another one.
fn fill(owner: &Val, value: &Val) {
    match (owner, value) {
        (Val::List(owner), Val::List(value)) => {
            let items = value.items().clone();
            *owner.items() = items;
        }
        (Val::Dict(owner), Val::Dict(value)) => {
            let items = value.items().clone();
            *owner.items() = items;
        }
        (Val::Set(owner), Val::Set(value)) => {
            let items = value.items().clone();
            *owner.items() = items;
        }
        (Val::Object(_), value) => {
            if let Some(content) = owner
                .as_object::<Instance>()
                .and_then(|object| object.content())
            {
                fill(&content, value);
            }
        }
        _ => {}
    }
}

/// `with scope:` or `async with scope:`. The value is the one after the word `as`.
pub(crate) async fn enter(world: &World, scope: &Val) -> Result {
    let is_async = world.has(scope, "__aenter__").await;
    let value = world
        .call(
            scope,
            if is_async { "__aenter__" } else { "__enter__" },
            Args::default(),
        )
        .await?;
    if is_async {
        world.wait(value).await
    } else {
        Ok(value)
    }
}

/// The end of the scope, with the error of the work. The value is whether the scope takes the error.
pub(crate) async fn leave(world: &World, scope: &Val, error: Option<Error>) -> Result {
    let is_async = world.has(scope, "__aexit__").await;
    let args = match error {
        Some(error) => [
            world.name(error.class()).unwrap_or_default(),
            error.into(),
            Val::None,
        ],
        None => [Val::None, Val::None, Val::None],
    };
    let value = world
        .call(
            scope,
            if is_async { "__aexit__" } else { "__exit__" },
            Args::new(args),
        )
        .await?;
    if is_async {
        world.wait(value).await
    } else {
        Ok(value)
    }
}
