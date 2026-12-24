//! Short ways to use the objects of Python in a turn.

use serde::{
    Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{one_line, str_of, strip},
    rules::{
        Answer, Call, HermesError,
        live::Live,
        values::{Object, Tuple, is_true, to_text},
    },
};

pub use crate::busy::inside;

/// The error of a task that somebody cancelled.
pub const CANCELLED: &str = "asyncio.exceptions:CancelledError";

/// `getattr(object, name, None)` for each name, with one look at Python.
pub async fn attributes<const N: usize>(of: &Live<'_>, names: [&str; N]) -> Done<[Value; N]> {
    let [object, nothing] =
        [json!(of), Value::Null].map(|value| made("itertools:repeat", &[value]));
    let read = (
        Object::name("builtins:getattr"),
        object,
        names.to_vec(),
        nothing,
    );
    let all = made("builtins:map", &read);
    let values: Vec<Value> = of.function("builtins:list", [all]).await?;
    values.try_into().map_err(|_| {
        HermesError::new(
            "builtins:RuntimeError",
            "Python gave another number of values",
        )
    })
}

/// `setattr(object, name, value)` for each row, with one look at Python.
pub async fn set_all(of: &Live<'_>, rows: &[(&str, Value)]) -> Done<()> {
    let (fields, values): (Vec<_>, Vec<_>) = rows.iter().cloned().unzip();
    let object = made("itertools:repeat", &[of]);
    let write = (Object::name("builtins:setattr"), object, fields, values);
    let all = made("builtins:map", &write);
    of.function::<Vec<Value>>("builtins:list", [all])
        .await
        .map(drop)
}

/// `setattr(object.path, name, value)` for each row, with one look at Python.
pub async fn set_in(of: &Live<'_>, path: &str, rows: &[(&str, Value)]) -> Done<()> {
    let (fields, values): (Vec<_>, Vec<_>) = rows.iter().cloned().unzip();
    let object = made("itertools:repeat", &[inside(of, path)]);
    let write = (Object::name("builtins:setattr"), object, fields, values);
    let all = made("builtins:map", &write);
    of.function::<Vec<Value>>("builtins:list", [all])
        .await
        .map(drop)
}

/// An argument of the function, as the same object that Python gave.
pub fn given(name: &str) -> Value {
    json!(Object::argument(name))
}

/// The same as [`made`] for a function whose arguments have names.
pub fn made_with(function: &str, args: &impl Serialize, named: Value) -> Value {
    let mut made = made(function, args);
    made["named"] = named;
    made
}

/// `object.method(args)`, which Python runs when it gets this value.
pub fn run_in(of: &Live<'_>, method: &str, args: Vec<Value>) -> Value {
    let all: Vec<_> = [inside(of, method)].into_iter().chain(args).collect();
    made("operator:call", &all)
}

/// The constructor of the class behind the class of `this`.
pub async fn start_as(this: &Live<'_>, class: &str, args: Vec<Value>) -> Done<()> {
    let all: Vec<_> = [json!(this)].into_iter().chain(args).collect();
    this.function::<()>(&format!("{class}.__init__"), all).await
}

/// The end of a constructor: `self.field = value` for each row.
pub fn fields(rows: &[(&str, Value)]) -> Option<Answer> {
    let done = Answer::from(Value::Null);
    let set = |done: Answer, (field, value): &(&str, Value)| {
        done.changes(&format!("self.{field}"), value.clone())
    };
    Some(rows.iter().fold(done, set))
}

/// Calls a method, or with an empty name the object itself, for what it does and not for its value.
pub async fn tell(of: &Live<'_>, method: &str, args: impl Serialize) -> Done<()> {
    of.call::<()>(method, args).await
}

/// `str(value or "")`, for a line of the log or for a comparison.
pub fn or_nothing(value: &Value) -> String {
    Some(value)
        .filter(|value| is_true(value))
        .map_or_default(str_of)
}

/// `str(value or "").strip().lower()`.
pub fn plain_name(value: &Value) -> String {
    let name = Some(value).filter(|value| is_true(value)).and_then(to_text);
    strip(&name.unwrap_or_default()).to_lowercase()
}

/// The value, if Python takes it for true.
pub fn some(value: &Value) -> Option<&Value> {
    Some(value).filter(|value| is_true(value))
}

/// `await asyncio.to_thread(object.method, args)`.
pub async fn in_worker<T: DeserializeOwned>(
    of: &Live<'_>,
    method: &str,
    args: impl Serialize,
) -> Done<T> {
    in_worker_named(of, method, args, json!({})).await
}

pub async fn in_worker_named<T: DeserializeOwned>(
    of: &Live<'_>,
    method: &str,
    args: impl Serialize,
    named: Value,
) -> Done<T> {
    let mut all = vec![json!(of.part(method).await?)];
    if let Value::Array(args) = json!(args) {
        all.extend(args);
    }
    let thread = of.other("asyncio:to_thread");
    thread.call_named("", all, named).await
}

/// A step that may fail. An error of it only gives a line of the log.
pub fn or_log<T>(result: Done<T>, line: &str) -> Done<Option<T>> {
    let result = except(result)?;
    if result.is_err() {
        tracing::debug!("{line}");
    }
    Ok(result.ok())
}

/// `with suppress(Exception):`.
pub fn quiet<T>(result: Done<T>) -> Done<Option<T>> {
    Ok(except(result)?.ok())
}

/// `await task`.
pub async fn wait_for(task: &Live<'_>) -> Done<()> {
    let wait = "asyncio:wait_for";
    task.function::<()>(wait, (task, Value::Null)).await
}

/// `asyncio.create_task(object.method(args))`.
pub async fn spawn<'a>(of: &Live<'a>, method: &str, args: impl Serialize) -> Done<Live<'a>> {
    let work = of.later(method, args).await?;
    let task = of.other("asyncio:create_task").later("", [work]).await?;
    must(task)
}

/// Starts a thread that ends with the program. It has the settings of this moment, as `copy_context().run` gives them.
pub async fn in_new_thread(
    near: &Live<'_>,
    work: impl Serialize,
    args: Vec<Value>,
    named: Value,
    name: &str,
) -> Done<()> {
    let context = made("contextvars:copy_context", &NONE);
    let enter = made("builtins:getattr", &(context, "run"));
    let args = [json!(work)].into_iter().chain(args);
    let thread = json!({
        "target": enter,
        "args": Tuple { items: args.collect::<Vec<_>>() },
        "kwargs": named,
        "name": name,
        "daemon": true,
    });
    let new = near.other("threading:Thread");
    let thread = new.part_of_named("", (), thread).await?;
    tell(&thread, "start", ()).await
}

/// `await asyncio.sleep(seconds)`.
pub async fn sleep(near: &Live<'_>, seconds: impl Serialize) -> Done<()> {
    near.function::<()>("asyncio:sleep", [seconds]).await
}

/// Whether the value is a dictionary.
pub async fn is_dict(value: &Live<'_>) -> Done<bool> {
    let class = Object::name("builtins:dict");
    value.function("builtins:isinstance", (value, class)).await
}

/// The values of an argument such as `**values`, to give them to another function in the same way.
pub async fn all_of(call: &Call, name: &str) -> Done<Dictionary> {
    named_of(&Live::argument(call, name)).await
}

/// The same for any dictionary whose keys are texts.
pub async fn named_of(all: &Live<'_>) -> Done<Dictionary> {
    let keys: Vec<Value> = all.function("builtins:list", [all]).await?;
    let mut named = Dictionary::default();
    for key in keys {
        let value = made("operator:getitem", &(all, &key));
        named.set(key, value);
    }
    Ok(named)
}

/// The values of an argument such as `*values`, to give them to another function in the same order. Some can be `None`.
pub async fn each_of(values: &Live<'_>) -> Done<Vec<Value>> {
    let count: usize = values.call("__len__", ()).await?;
    let one = |place| made("operator:getitem", &(values, place));
    Ok((0..count).map(one).collect())
}

/// The class of a [`refusal`].
pub const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// The state of Hermes refuses the work. The reason is a short code.
pub fn refusal(reason: &str) -> HermesError {
    refusal_of(reason, None)
}

/// The same with the name of the value that is wrong.
pub fn refusal_of(reason: &str, field: Option<&str>) -> HermesError {
    HermesError::new(REFUSAL, reason)
        .with("reason", reason)
        .with("field", field)
        .with("detail", Value::Null)
}

/// The same with a line about the reason. Hermes keeps the start of it.
pub fn refusal_with(reason: &str, field: Option<&str>, detail: &str) -> HermesError {
    let detail = one_line(detail, 160);
    let detail = Some(detail).filter(|detail| !detail.is_empty());
    refusal_of(reason, field).with("detail", detail)
}

/// The storage of the profile that an authority serves.
pub async fn storage<'a>(owner: &Live<'a>) -> Done<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    owner.other(find).part_of("", [owner]).await
}

/// `functools.partial(object.method, args)`.
pub fn bound(object: &Live<'_>, method: &str, args: Vec<Value>) -> Value {
    let method = inside(object, method);
    let args: Vec<_> = [method].into_iter().chain(args).collect();
    made("functools:partial", &args)
}

/// `yield` in a scope: the work of the caller. Its error is the one that ends the scope.
pub async fn give(call: &Call) -> Done<()> {
    give_this(call, Value::Null).await
}

/// `yield value`.
pub async fn give_this(call: &Call, value: impl Serialize) -> Done<()> {
    call.give::<IgnoredAny>(value).await.map(drop)
}

/// A scope that gives these values to context variables, and takes them back in the other order.
pub async fn give_with(call: &Call, rows: &[(&str, Value)]) -> Done<()> {
    let set = set_variables(call, rows).await?;
    let done = give(call).await;
    set.back().await?;
    done
}

/// Context variables with a new value.
#[derive(Default)]
pub struct Variables<'a>(Vec<(Live<'a>, Live<'a>)>);

/// `variable.set(value)` for each row.
pub async fn set_variables<'a>(call: &'a Call, rows: &[(&str, Value)]) -> Done<Variables<'a>> {
    let mut set = Vec::new();
    for (name, value) in rows {
        let variable = Live::name(call, name);
        let token = variable.part_of("set", [value]).await?;
        set.push((variable, token));
    }
    Ok(Variables(set))
}

impl Variables<'_> {
    /// `variable.reset(token)` for each one, the last one first.
    pub async fn back(self) -> Done<()> {
        for (variable, token) in self.0.iter().rev() {
            tell(variable, "reset", [token]).await?;
        }
        Ok(())
    }
}

/// An error of a class of Hermes that makes its own text, or that has no arguments.
pub async fn error_of(near: &Live<'_>, class: &str, args: impl Serialize) -> Done<HermesError> {
    let error = near.other(class).part_of("", args).await?;
    Ok(HermesError::made(class, &error))
}

/// A new object of a class without arguments, such as `threading:Lock`.
pub async fn new<'a>(near: &Live<'a>, class: &str) -> Done<Live<'a>> {
    near.other(class).part_of("", ()).await
}

/// Both parts of the named arguments. The second one wins.
pub fn with_all(mut named: Value, more: Value) -> Value {
    if let (Value::Object(all), Value::Object(more)) = (&mut named, more) {
        all.extend(more);
    }
    named
}

/// Reads the arguments of a program, such as `argparse` does: a long name can be shorter, and a wrong one ends the
/// program with the code 2. Without `given` they come from the command line.
pub async fn arguments(
    near: &Live<'_>,
    command: clap::Command,
    given: Option<Vec<String>>,
) -> Done<clap::ArgMatches> {
    let given = match given {
        Some(given) => given,
        None => {
            let rest = made("builtins:slice", &(1, Value::Null));
            let all = Object::name("sys:argv");
            near.function("operator:getitem", (all, rest)).await?
        }
    };
    let command = command.no_binary_name(true).infer_long_args(true);
    command.try_get_matches_from(given).map_err(|wrong| {
        if let Err(error) = wrong.print() {
            tracing::debug!("the text about the arguments has no reader: {error}");
        }
        HermesError::new("builtins:SystemExit", wrong.exit_code())
    })
}
