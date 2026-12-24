//! This side of the line to the Python program. `python/line.py` has the messages.

use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use ferrmes_objects::{
    Args, Context, Dict, Error, Form, Key, Place, Result, Val, World, on_a_thread,
};
use futures_util::FutureExt;
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncWrite, AsyncWriteExt},
    sync::{mpsc, oneshot, watch},
};

use crate::{
    contexts::{Contexts, News, variable},
    environ::Environ,
    objects::{Objects, lock},
    values::{Reader, Writer},
};

/// The number of the thread with the event loop. Both programs have one, and they count as the same one.
const LOOP: i64 = 1;

pub(crate) struct Line {
    pub(crate) objects: Objects,
    contexts: Contexts,
    environ: Environ,
    next: AtomicU64,
    messages: mpsc::UnboundedSender<Message>,
    /// The questions that Python did not answer yet.
    pending: Mutex<HashMap<u64, Pending>>,
    /// The threads that only Python has.
    threads: Mutex<HashMap<i64, Arc<Place>>>,
    /// The threads of the store that have one in Python.
    known: Mutex<HashSet<u64>>,
    /// The start of a gateway that the program does not wait for.
    wanted: watch::Sender<Option<Wanted>>,
    /// The work for the questions of `async` functions of Python. The bool says that Python asked for its end.
    tasks: Mutex<HashMap<u64, (Val, bool)>>,
}

struct Pending {
    answer: oneshot::Sender<Answer>,
    /// Whether the event loop is blocked until the answer comes.
    is_in_step: bool,
}

/// What Python answered.
struct Answer {
    result: Result,
    news: News,
    /// The arguments that the function changed.
    out: Vec<(Value, Val)>,
}

/// A line for Python.
pub(crate) struct Message {
    parts: Map<String, Value>,
    /// The objects of Python in it. Python must hear of their end after it reads the line.
    #[expect(dead_code, reason = "only its end counts")]
    alive: Vec<Val>,
}

impl From<Value> for Message {
    fn from(parts: Value) -> Self {
        let parts = match parts {
            Value::Object(parts) => parts,
            _ => Map::new(),
        };
        let alive = Vec::new();
        Self { parts, alive }
    }
}

/// A question that is not answered. When nobody waits for the answer any more, Python ends its work.
struct Asked<'a> {
    line: &'a Line,
    id: u64,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if lock(&self.line.pending).remove(&self.id).is_some() {
            self.line.send(json!({"cancel": self.id}).into());
        }
    }
}

fn ended() -> Error {
    Error::new("builtins:RuntimeError", "the agent program has ended")
}

fn cancelled() -> Error {
    Error::with_args("asyncio.exceptions:CancelledError", Vec::new())
}

/// The gateway that a `hermes` command wants: the arguments of `gateway.run_bootstrap:start_gateway`, and the context
/// variables that the command has set.
#[derive(Clone, Default)]
pub struct Wanted {
    pub args: Args,
    variables: Vec<(String, Val)>,
}

impl Wanted {
    /// The context for the gateway in this store.
    pub fn context(&self, world: &World) -> Arc<Context> {
        let context = Arc::<Context>::default();
        Arc::clone(&context).sync_scope(|| {
            for (name, value) in &self.variables {
                if let Some(variable) = variable(name, world) {
                    variable.set(value.clone());
                }
            }
        });
        context
    }
}

impl Line {
    pub(crate) fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<Message>) {
        let (messages, receiver) = mpsc::unbounded_channel();
        let line = Arc::new_cyclic(|me| Self {
            objects: Objects::new(me.clone()),
            contexts: Contexts::new(),
            environ: Environ::new(),
            next: AtomicU64::new(1),
            messages,
            pending: Mutex::default(),
            threads: Mutex::default(),
            known: Mutex::default(),
            wanted: watch::Sender::new(None),
            tasks: Mutex::default(),
        });
        (line, receiver)
    }

    pub(crate) fn send(&self, message: Message) {
        // Nobody reads it when the program has ended.
        self.messages.send(message).ok();
    }

    /// Writes the messages. Each time it also tells what Rust does not have any more.
    pub(crate) async fn write(
        &self,
        output: &mut (impl AsyncWrite + Unpin),
        messages: &mut mpsc::UnboundedReceiver<Message>,
        world: &World,
    ) -> io::Result<()> {
        let mut all = Vec::new();
        while messages.recv_many(&mut all, 64).await > 0 {
            let gone = self.objects.dropped();
            let (contexts, snapshots) = self.contexts.left();
            let (environ, globals) = (self.environ.news(), self.environ.globals(world));
            if let Some(first) = all.first_mut() {
                let mut add = |name: &str, value: Value, is_empty: bool| {
                    if !is_empty {
                        first.parts.insert(name.to_owned(), value);
                    }
                };
                add("drop", json!(gone), gone.is_empty());
                add("leave", json!(contexts), contexts.is_empty());
                add("drop_snap", json!(snapshots), snapshots.is_empty());
                add("env", json!(environ), environ.is_empty());
                add("globals", json!(globals), globals.is_empty());
            }
            let mut text = Vec::new();
            for message in &all {
                serde_json::to_writer(&mut text, &message.parts)?;
                text.push(b'\n');
            }
            output.write_all(&text).await?;
            all.clear();
        }
        Ok(())
    }

    // The questions of Rust.

    /// Waits until the program wants a gateway without itself.
    pub(crate) async fn wanted(&self) -> Wanted {
        let mut wanted = self.wanted.subscribe();
        let wanted = wanted.wait_for(Option::is_some).await;
        // The sender is in this object, so an error cannot come.
        wanted
            .map_or_else(|_| None, |wanted| wanted.clone())
            .unwrap_or_default()
    }

    /// The thread of Python that does a question of this thread.
    fn thread(&self, world: &World) -> i64 {
        // Work that no thread of the store does belongs to the event loop.
        let number = world.thread().max(1);
        let threads = lock(&self.threads);
        let own = threads.iter().find(|(_, place)| place.number() == number);
        own.map_or_else(
            || {
                lock(&self.known).insert(number);
                number.cast_signed()
            },
            |(own, _)| *own,
        )
    }

    /// Python gives its thread to another one of the store.
    pub(crate) fn end_thread(&self, number: u64) {
        if lock(&self.known).remove(&number) {
            self.send(json!({"end": number}).into());
        }
    }

    /// Reads a field or calls something, see [`ferrmes_objects::Outside::ask`].
    pub(crate) async fn ask(
        &self,
        on: Option<&Val>,
        path: &str,
        args: Option<Args>,
        form: Form,
        world: &World,
    ) -> Result {
        let mut writer = Writer::new(&self.objects, world);
        let mut parts = Map::new();
        let (on, path) = match on {
            Some(on) => (writer.value(on), path),
            None => (json!({"$name": path}), ""),
        };
        parts.insert("on".to_owned(), on);
        parts.insert("do".to_owned(), path.into());
        if let Some(args) = &args {
            let (items, named) = writer.args(args);
            parts.insert("args".to_owned(), items);
            parts.insert("named".to_owned(), named);
        }
        match form {
            Form::Value => {}
            Form::Object => drop(parts.insert("as".to_owned(), "ref".into())),
            Form::Later => drop(parts.insert("as".to_owned(), "later".into())),
        }
        self.question(parts, writer, args.unwrap_or_default(), world)
            .await
    }

    /// `await value`, for work of Python.
    pub(crate) async fn wait(&self, value: &Val, world: &World) -> Result {
        let mut writer = Writer::new(&self.objects, world);
        let value = writer.value(value);
        let parts = Map::from_iter([("wait".to_owned(), value)]);
        self.question(parts, writer, Args::default(), world).await
    }

    async fn question(
        &self,
        mut parts: Map<String, Value>,
        mut writer: Writer<'_>,
        args: Args,
        world: &World,
    ) -> Result {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        parts.insert("id".to_owned(), id.into());
        parts.insert("thread".to_owned(), self.thread(world).into());
        let context = Context::current();
        self.contexts.write(&context, &mut parts, &mut writer);
        let is_in_step = world.is_in_step();
        let (put, mut answer) = oneshot::channel();
        lock(&self.pending).insert(
            id,
            Pending {
                answer: put,
                is_in_step,
            },
        );
        let asked = Asked { line: self, id };
        self.send(message(parts, writer));
        let mut is_cancelled = false;
        let answer = loop {
            tokio::select! {
                biased;
                answer = &mut answer => break answer.map_err(|_| ended())?,
                () = world.asked_to_end(), if !is_cancelled => {
                    // The work of Python can do something before it ends, and it can also refuse to end.
                    is_cancelled = true;
                    self.send(json!({"cancel": id}).into());
                }
            }
        };
        drop(asked);
        let number = self.contexts.number_of(&context);
        self.contexts.take(&context, number, answer.news, world);
        for (place, value) in answer.out {
            let old = match &place {
                Value::String(name) => args.named(name),
                place => place
                    .as_u64()
                    .and_then(|place| args.items.get(usize::try_from(place).ok()?)),
            };
            if let Some(old) = old {
                change(old, &value);
            }
        }
        answer.result
    }

    // What Python says.

    pub(crate) fn receive(self: &Arc<Self>, line: &str, world: &World) -> serde_json::Result<()> {
        let mut message: Map<String, Value> = serde_json::from_str(line)?;
        let mut environ = |name: &str| match message.remove(name) {
            Some(Value::Object(variables)) => Some(variables),
            _ => None,
        };
        if let (all, changed) = (environ("environ"), environ("env"))
            && (all.is_some() || changed.is_some())
        {
            self.environ.take(all, changed.unwrap_or_default());
        }
        if let Some(Value::String(folder)) = message.remove("root") {
            world.set_root(&folder);
        }
        if let Some(Value::Object(classes)) = message.remove("classes") {
            self.objects.learn(classes);
        }
        let reader = Reader {
            objects: &self.objects,
            world,
        };
        let number = |name: &str| message.get(name).and_then(Value::as_u64);
        if let Some(id) = number("re") {
            self.receive_answer(id, &mut message, &reader);
        } else if let Some(id) = number("id") {
            self.receive_question(id, &mut message, &reader);
        } else if let Some(id) = number("cancel") {
            self.cancel(id, world);
        }
        for number in message
            .remove("ended")
            .and_then(numbers)
            .unwrap_or_default()
        {
            lock(&self.threads).remove(&number);
        }
        if let Some(gone) = message.remove("drop_cx") {
            self.contexts
                .forget(&serde_json::from_value::<Vec<_>>(gone)?);
        }
        if let Some(gone) = message.remove("drop") {
            self.objects
                .drop_own(&serde_json::from_value::<Vec<_>>(gone)?);
        }
        Ok(())
    }

    fn receive_answer(&self, id: u64, message: &mut Map<String, Value>, reader: &Reader<'_>) {
        let news = Contexts::read(message, reader);
        let result = match message.remove("error") {
            Some(Value::Object(mut error)) => {
                let class = error.remove("$").unwrap_or_default();
                let class = class.as_str().unwrap_or("builtins:Exception");
                Err(reader.error(class, &mut error))
            }
            _ if message.contains_key("cancelled") => Err(cancelled()),
            _ => Ok(reader.value(message.remove("ok").unwrap_or_default())),
        };
        let out = match message.remove("out") {
            Some(Value::Array(pairs)) => pairs,
            _ => Vec::new(),
        };
        let out = out.into_iter().filter_map(|mut pair| {
            let value = pair.get_mut(1)?.take();
            Some((pair.get_mut(0)?.take(), reader.value(value)))
        });
        let answer = Answer {
            result,
            news,
            out: out.collect(),
        };
        let pending = lock(&self.pending).remove(&id);
        if let Some(pending) = pending {
            // Nobody waits any more when the caller has ended.
            pending.answer.send(answer).ok();
        }
    }

    fn cancel(&self, id: u64, world: &World) {
        let task = lock(&self.tasks).get(&id).map(|(task, _)| task.clone());
        let Some(task) = task else { return };
        let is_asked = world.call(&task, "cancel", Args::default()).now_or_never();
        if matches!(is_asked, Some(Ok(asked)) if asked.is_true())
            && let Some((_, is_told)) = lock(&self.tasks).get_mut(&id)
        {
            *is_told = true;
        }
    }

    /// Does what Python asks.
    fn receive_question(
        self: &Arc<Self>,
        id: u64,
        message: &mut Map<String, Value>,
        reader: &Reader<'_>,
    ) {
        let news = Contexts::read(message, reader);
        let args = message.remove("args");
        // Only these can come back changed.
        let raw: Vec<_> = args
            .iter()
            .flat_map(|args| args.as_array().into_iter().flatten())
            .map(|value| (value.is_array() || value.is_object()).then(|| value.clone()))
            .collect();
        let question = Question {
            on: reader.value(message.remove("on").unwrap_or_default()),
            wait: message.remove("wait").map(|value| reader.value(value)),
            name: match message.remove("do") {
                Some(Value::String(name)) => name,
                _ => String::new(),
            },
            args: args.map(|args| reader.args(args, message.remove("named").unwrap_or_default())),
            raw,
            is_async: message.contains_key("async"),
        };
        let number = message.get("cx").and_then(Value::as_u64);
        let own = number.and_then(|number| self.contexts.find(number));
        let (context, number) = match own {
            Some(own) if message.contains_key("own") => (own, number),
            Some(own) => (own.sync_scope(Context::copy), None),
            None => (Arc::default(), None),
        };
        self.contexts.take(&context, number, news, reader.world);
        if message.contains_key("alone") {
            self.wanted.send_replace(Some(Wanted {
                args: question.args.unwrap_or_default(),
                variables: context.all(),
            }));
            return;
        }
        let is_nested = message.get("in").and_then(Value::as_u64).is_some_and(|id| {
            let pending = lock(&self.pending);
            pending.get(&id).is_some_and(|asked| asked.is_in_step)
        });
        let thread = message
            .get("thread")
            .and_then(Value::as_i64)
            .unwrap_or(LOOP);
        let world = reader.world.clone();
        let line = Arc::clone(self);
        let raw = question.raw.clone();
        let args = question.args.clone().unwrap_or_default();
        let is_async = question.is_async;
        let own = world.clone();
        let work = Arc::clone(&context).scope(async move { question.run(&own).await });
        let answer = move |result: Result| {
            let answer = line.answer(id, &result, &args, &raw, &context, number, &world);
            line.send(answer);
        };
        let world = reader.world;
        if thread != LOOP {
            let place = (thread < 0).then(|| {
                let mut threads = lock(&self.threads);
                let place = threads.entry(thread);
                Arc::clone(place.or_insert_with(|| Arc::new(world.new_thread())))
            });
            let number = place.as_ref().map_or_else(
                || u64::try_from(thread).unwrap_or_default(),
                |place| place.number(),
            );
            if is_async {
                // The thread of Python has an event loop of its own, and a task there waits for the answer.
                let task = world.start_on_loop_of(number, work);
                lock(&self.tasks).insert(id, (task.clone(), false));
                let world = world.clone();
                tokio::spawn(async move {
                    answer(world.wait(task).await);
                    drop(place);
                });
                return;
            }
            // The thread of Python waits for the answer, so the one of Rust does nothing else.
            let work = world.on_thread(number, work);
            on_a_thread(async move {
                answer(work.await);
                drop(place);
            });
        } else if is_nested && !is_async {
            let work = world.on_thread(1, work);
            on_a_thread(async move { answer(work.await) });
        } else {
            let task = world.start_on_loop(work);
            if is_async {
                lock(&self.tasks).insert(id, (task.clone(), false));
            }
            let world = world.clone();
            tokio::spawn(async move { answer(world.wait(task).await) });
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "only the end of a question calls it"
    )]
    fn answer(
        &self,
        id: u64,
        result: &Result,
        args: &Args,
        raw: &[Option<Value>],
        context: &Arc<Context>,
        number: Option<u64>,
        world: &World,
    ) -> Message {
        let mut writer = Writer::new(&self.objects, world);
        let mut parts = Map::new();
        parts.insert("re".to_owned(), id.into());
        let (name, value) = match result {
            Ok(value) => ("ok", writer.value(value)),
            Err(error) if error.class() == "asyncio.exceptions:CancelledError" => {
                ("cancelled", true.into())
            }
            Err(error) => ("error", writer.error(error)),
        };
        parts.insert(name.to_owned(), value);
        let changed = args.items.iter().zip(raw).enumerate();
        let changed: Vec<_> = changed
            .filter_map(|(place, (value, raw))| {
                let can_change = matches!(value, Val::List(_) | Val::Dict(_) | Val::Set(_));
                let is_changed = can_change && !self.is_same(raw.as_ref()?, value);
                is_changed.then(|| json!([place, writer.value(value)]))
            })
            .collect();
        if !changed.is_empty() {
            parts.insert("out".to_owned(), changed.into());
        }
        if let Some(number) = number {
            self.contexts
                .write_changes(number, context, &mut parts, &mut writer);
        }
        if matches!(lock(&self.tasks).remove(&id), Some((_, true))) {
            parts.insert("told".to_owned(), true.into());
        }
        message(parts, writer)
    }

    /// Whether a value of Python is still as it came. `raw` is its JSON.
    fn is_same(&self, raw: &Value, value: &Val) -> bool {
        match (raw, value) {
            (Value::Array(raw), Val::List(list)) => {
                let items = list.items().clone();
                raw.len() == items.len()
                    && raw
                        .iter()
                        .zip(&items)
                        .all(|(raw, item)| self.is_same(raw, item))
            }
            (Value::Object(raw), value) => {
                let first = raw.iter().next().filter(|(tag, _)| tag.starts_with('$'));
                match (first, value) {
                    (None, Val::Dict(dict)) => {
                        let items = dict.items().clone();
                        raw.len() == items.len()
                            && raw.iter().all(|(name, raw)| {
                                let item = items.get(&Key::from(name.as_str()));
                                item.is_some_and(|item| self.is_same(raw, item))
                            })
                    }
                    (Some((tag, raw)), Val::Dict(dict)) if tag == "$map" => {
                        let items = dict.items().clone();
                        raw.as_array().is_some_and(|raw| {
                            raw.len() == items.len()
                                && raw
                                    .iter()
                                    .zip(items.values())
                                    .all(|(raw, item)| self.is_same(&raw[1], item))
                        })
                    }
                    (Some((tag, raw)), Val::Set(set)) if tag == "$set" => raw
                        .as_array()
                        .is_some_and(|raw| raw.len() == set.items().len()),
                    (Some((tag, number)), Val::Object(_)) if tag == "$rs" => number
                        .as_u64()
                        .and_then(|number| self.objects.own(number))
                        .is_some_and(|own| own.is_equal(value)),
                    (Some(_), Val::Dict(_) | Val::List(_) | Val::Set(_)) | (None, _) => false,
                    (Some(_), _) => true, // nobody can change it
                }
            }
            (Value::Array(_), _) => false,
            (raw, value) => value.to_json().is_some_and(|value| value == *raw),
        }
    }

    /// The program has ended, so no answer comes any more.
    pub(crate) fn end(&self) {
        let pending = std::mem::take(&mut *lock(&self.pending));
        drop(pending);
    }
}

fn numbers(value: Value) -> Option<Vec<i64>> {
    serde_json::from_value(value).ok()
}

fn message(mut parts: Map<String, Value>, writer: Writer<'_>) -> Message {
    if !writer.classes.is_empty() {
        parts.insert("classes".to_owned(), writer.classes.into());
    }
    let alive = writer.alive;
    Message { parts, alive }
}

/// What Python asks.
struct Question {
    on: Val,
    wait: Option<Val>,
    name: String,
    args: Option<Args>,
    /// The JSON of the arguments that can change.
    raw: Vec<Option<Value>>,
    /// Whether an `async` function of Python waits for the answer.
    is_async: bool,
}

impl Question {
    async fn run(self, world: &World) -> Result {
        if let Some(work) = self.wait {
            return world.wait(work).await;
        }
        let Some(args) = self.args else {
            return world.get(&self.on, &self.name).await;
        };
        let name = if self.name.is_empty() {
            "__call__"
        } else {
            &self.name
        };
        let value = world.call(&self.on, name, args).await?;
        if self.is_async {
            world.wait(value).await
        } else {
            Ok(value)
        }
    }
}

/// Gives a list, a dictionary or a set the content of another one. A part that both have stays the same object.
fn change(old: &Val, new: &Val) {
    fn part(old: Option<&Val>, new: &Val) -> Val {
        match (old, new) {
            (Some(old @ Val::List(_)), Val::List(_))
            | (Some(old @ Val::Dict(_)), Val::Dict(_))
            | (Some(old @ Val::Set(_)), Val::Set(_)) => {
                change(old, new);
                old.clone()
            }
            _ => new.clone(),
        }
    }
    match (old, new) {
        (Val::List(old), Val::List(new)) => {
            let (items, new) = (old.items().clone(), new.items().clone());
            let items = new
                .iter()
                .enumerate()
                .map(|(place, new)| part(items.get(place), new))
                .collect();
            *old.items() = items;
        }
        (Val::Dict(old), Val::Dict(new)) => {
            let (items, new) = (old.items().clone(), Dict::items(new).clone());
            let items = new
                .iter()
                .map(|(key, new)| (key.clone(), part(items.get(key), new)))
                .collect();
            *old.items() = items;
        }
        (Val::Set(old), Val::Set(new)) => {
            let new = new.items().clone();
            *old.items() = new;
        }
        _ => {}
    }
}
