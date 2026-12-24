//! What the functions that `test-kit/port.py` writes use: the operators and the statements of Python.

use std::{
    cell::Cell,
    cmp::Ordering,
    pin::Pin,
    task::{Context, Poll},
    vec,
};

pub use ferrmes_objects::{Args, Error, Locals, Names, Native, Param, Result, Shared, Val, World};
use ferrmes_objects::{Dict, Key, List, handling};
pub use futures_util::future::BoxFuture;
use pin_project_lite::pin_project;
use std::sync::Arc;

use crate::{
    errors::type_error,
    operator::{self, Operator},
};

/// What a block does with the code around it.
pub enum Flow {
    /// It goes on.
    Next,
    Return(Val),
    Break,
    Continue,
}

thread_local! {
    /// The error that [`takes`] found for the `except` block that starts next. Nothing waits between the two.
    static TAKEN: Cell<Option<Error>> = const { Cell::new(None) };
}

pin_project! {
    /// What [`block`] gives.
    pub struct Block<F> {
        #[pin]
        work: F,
        is_started: bool,
        // The error of an `except` block.
        error: Option<Error>,
    }
}

impl<F: Future> Future for Block<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<F::Output> {
        let this = self.project();
        if !*this.is_started {
            *this.is_started = true;
            *this.error = TAKEN.take();
        }
        match this.error {
            Some(error) => handling(error.clone(), || this.work.poll(context)),
            None => this.work.poll(context),
        }
    }
}

/// A block that can raise an error or leave the function. The block of an `except` knows its error, for
/// `sys.exception`.
pub fn block<F: Future<Output = Result<Flow>>>(work: F) -> Block<F> {
    Block {
        work,
        is_started: false,
        error: None,
    }
}

/// The names of a list of functions.
#[macro_export]
macro_rules! code {
    ($name:literal, $body:path) => {
        ($name, $crate::code::Native::Code($body))
    };
}

pub fn text(text: &str) -> Val {
    text.into()
}

/// Calls the function with this name.
pub async fn call(world: &World, name: &str, args: Args) -> Result {
    let function = world.look_up(name).await?;
    world.call(&function, "__call__", args).await
}

/// A name that the module does not have on this system.
pub fn unknown(name: &str) -> Result {
    let text = format!("name '{name}' is not defined");
    Err(Error::new("builtins:NameError", text))
}

/// `name = value` for a name of the module.
pub async fn put_global(world: &World, module: &str, name: &str, value: Val) -> Result<()> {
    world.set(&world.name(module)?, name, value).await
}

pub trait MoreArgs: Sized {
    /// `*value`.
    fn all(self, value: &Val, world: &World) -> impl Future<Output = Result<Self>> + Send;
    /// `**value`.
    fn all_named(self, value: &Val, world: &World) -> impl Future<Output = Result<Self>> + Send;
    /// One more argument.
    #[must_use]
    fn and(self, value: Val) -> Self;
}

impl MoreArgs for Args {
    async fn all(mut self, value: &Val, world: &World) -> Result<Self> {
        self.items.extend(world.items(value).await?);
        Ok(self)
    }

    async fn all_named(mut self, value: &Val, world: &World) -> Result<Self> {
        for (name, value) in pairs(world, value).await? {
            self.named.push((name.to_text(), value));
        }
        Ok(self)
    }

    fn and(mut self, value: Val) -> Self {
        self.items.push(value);
        self
    }
}

/// The keys of a mapping and their values.
async fn pairs(world: &World, value: &Val) -> Result<Vec<(Val, Val)>> {
    if let Val::Dict(dict) = value {
        let items = dict.items().clone();
        return Ok(items
            .into_iter()
            .map(|(key, value)| (key.0, value))
            .collect());
    }
    let mut pairs = Vec::new();
    let keys = world.call(value, "keys", Args::default()).await?;
    for key in world.items(&keys).await? {
        let found = operator::item(value, &key, world).await?;
        pairs.push((key, found));
    }
    Ok(pairs)
}

// Operators.

/// `+`, `-` and the others with two sides.
#[derive(Clone, Copy)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Floor,
    Mod,
    Pow,
    Or,
    And,
    Xor,
    Left,
    Right,
}

impl Op {
    /// The operator, and the name of its method for `a += b`.
    const fn parts(self) -> (Operator, &'static str) {
        match self {
            Self::Add => (operator::ADD, "__iadd__"),
            Self::Sub => (operator::SUBTRACT, "__isub__"),
            Self::Mul => (operator::TIMES, "__imul__"),
            Self::Div => (operator::DIVIDE, "__itruediv__"),
            Self::Floor => (operator::FLOOR, "__ifloordiv__"),
            Self::Mod => (operator::MODULO, "__imod__"),
            Self::Pow => (operator::POWER, "__ipow__"),
            Self::Or => (operator::OR, "__ior__"),
            Self::And => (operator::AND, "__iand__"),
            Self::Xor => (operator::XOR, "__ixor__"),
            Self::Left => (operator::LEFT, "__ilshift__"),
            Self::Right => (operator::RIGHT, "__irshift__"),
        }
    }
}

/// `a + b`.
pub async fn op(world: &World, op: Op, a: &Val, b: &Val) -> Result {
    operator::operate(op.parts().0, a, b, world).await
}

/// `a += b`: a list, a set and a dictionary change, and all others get a new value.
pub async fn change(world: &World, op: Op, a: &Val, b: &Val) -> Result {
    let (operator, method) = op.parts();
    match (a, op) {
        (Val::List(list), Op::Add) => {
            let more = world.items(b).await?;
            list.items().extend(more);
            return Ok(a.clone());
        }
        (Val::Dict(dict), Op::Or) => {
            let more = pairs(world, b).await?;
            let more = more.into_iter().map(|(key, value)| (Key(key), value));
            dict.items().extend(more);
            return Ok(a.clone());
        }
        (Val::Set(set), _) if !set.is_frozen => {
            if let Val::Set(new) = operator::operate(operator, a, b, world).await? {
                let new = new.items().clone();
                *set.items() = new;
            }
            return Ok(a.clone());
        }
        (Val::Object(_), _) if world.has(a, method).await => {
            return world.call(a, method, Args::new([b.clone()])).await;
        }
        _ => {}
    }
    operator::operate(operator, a, b, world).await
}

/// `-value`.
pub async fn negative(world: &World, value: &Val) -> Result {
    if matches!(value, Val::Object(_)) {
        return world.call(value, "__neg__", Args::default()).await;
    }
    operator::negative(&Args::new([value.clone()]))
}

/// `~value`.
pub fn inverted(value: &Val) -> Result {
    let number = value.int().ok_or_else(|| {
        type_error(format!(
            "bad operand type for unary ~: '{}'",
            Error::shown_class(value.class())
        ))
    })?;
    Ok((!number).into())
}

/// `a == b`.
pub async fn equal(world: &World, a: &Val, b: &Val) -> Result<bool> {
    operator::equal(a, b, world).await
}

/// `a < b` and the others. `fits` says which order is right.
pub async fn ordered(world: &World, a: &Val, b: &Val, fits: fn(Ordering) -> bool) -> Result<bool> {
    let sides = Args::new([a.clone(), b.clone()]);
    operator::ordered(&sides, world, fits).await
}

/// `thing in value`.
pub async fn contains(world: &World, value: &Val, thing: &Val) -> Result<bool> {
    operator::contains(value, thing, world).await
}

/// `a is b`.
pub fn is_same(a: &Val, b: &Val) -> bool {
    operator::is_same(a, b)
}

// Parts of a value.

/// `value[index]`.
pub async fn item(world: &World, value: &Val, index: &Val) -> Result {
    operator::item(value, index, world).await
}

/// `value[index] = new`.
pub async fn put_item(world: &World, value: &Val, index: &Val, new: Val) -> Result<()> {
    operator::put(value, index, new, world).await
}

/// `del value[index]`.
pub async fn remove_item(world: &World, value: &Val, index: &Val) -> Result<()> {
    operator::remove(value, index, world).await
}

/// `a:b:c` between brackets.
pub async fn slice(world: &World, from: Val, to: Val, step: Val) -> Result {
    call(world, "builtins:slice", Args::new([from, to, step])).await
}

/// `del value.name`.
pub async fn remove_field(world: &World, value: &Val, name: &str) -> Result<()> {
    let args = Args::new([name.into()]);
    world.call(value, "__delattr__", args).await.map(drop)
}

/// `a, b = value`.
pub async fn unpack<const N: usize>(world: &World, value: &Val) -> Result<[Val; N]> {
    let items = world.items(value).await.map_err(|error| {
        if error.class() == "builtins:TypeError" && error.text().ends_with("is not iterable") {
            let class = Error::shown_class(&world.class_of(value));
            return type_error(format!("cannot unpack non-iterable {class} object"));
        }
        error
    })?;
    let count = items.len();
    items.try_into().map_err(|_| {
        wrong_count(if count < N {
            format!("not enough values to unpack (expected {N}, got {count})")
        } else {
            format!("too many values to unpack (expected {N}, got {count})")
        })
    })
}

fn wrong_count(text: String) -> Error {
    Error::new("builtins:ValueError", text)
}

/// `a, *b, c = value`: the values, with the list of the rest at the place `rest`.
pub async fn unpack_rest<const N: usize>(
    world: &World,
    value: &Val,
    rest: usize,
) -> Result<[Val; N]> {
    let mut items = world.items(value).await?;
    let count = items.len();
    if count + 1 < N {
        let least = N - 1;
        return Err(wrong_count(format!(
            "not enough values to unpack (expected at least {least}, got {count})"
        )));
    }
    let end = rest + count + 1 - N;
    let middle: Val = items.drain(rest..end).collect();
    items.insert(rest, middle);
    items.try_into().map_err(|_| wrong_count(String::new()))
}

/// The steps of a `for`.
pub enum Each {
    Known(vec::IntoIter<Val>),
    /// A list can change while the loop runs.
    List(Arc<List>, usize),
    Steps(Val),
    /// The steps of `async for`.
    Later(Val),
}

impl Each {
    pub async fn of_async(world: &World, value: &Val) -> Result<Self> {
        let steps = world.call(value, "__aiter__", Args::default()).await?;
        Ok(Self::Later(steps))
    }

    pub async fn of(world: &World, value: &Val) -> Result<Self> {
        Ok(match value {
            Val::List(list) => Self::List(Arc::clone(list), 0),
            Val::Tuple(items) => {
                let items = items.to_vec();
                Self::Known(items.into_iter())
            }
            Val::Object(_) => Self::Steps(world.iterator(value).await?),
            _ => Self::Known(world.items(value).await?.into_iter()),
        })
    }

    pub async fn next(&mut self, world: &World) -> Result<Option<Val>> {
        match self {
            Self::Known(items) => Ok(items.next()),
            Self::List(list, place) => {
                let item = list.items().get(*place).cloned();
                *place += 1;
                Ok(item)
            }
            Self::Steps(steps) => world.next(steps).await,
            Self::Later(steps) => {
                let step = async {
                    let step = world.call(steps, "__anext__", Args::default()).await?;
                    world.wait(step).await
                };
                match step.await {
                    Err(error) => {
                        let end = world.name("builtins:StopAsyncIteration")?;
                        if takes(world, &error, &end).await? {
                            Ok(None)
                        } else {
                            Err(error)
                        }
                    }
                    item => item.map(Some),
                }
            }
        }
    }
}

pub fn list(items: Vec<Val>) -> Val {
    items.into_iter().collect()
}

pub async fn set(world: &World, items: Vec<Val>) -> Result {
    call(world, "builtins:set", Args::new([list(items)])).await
}

/// A dictionary while it gets its things.
#[derive(Default)]
pub struct NewDict(Dict);

impl NewDict {
    pub fn put(&self, key: Val, value: Val) {
        self.0.put(key, value);
    }

    /// `**value` in it.
    pub async fn all(&self, value: &Val, world: &World) -> Result<()> {
        for (key, value) in pairs(world, value).await? {
            self.0.put(key, value);
        }
        Ok(())
    }

    pub fn done(self) -> Val {
        Val::Dict(Arc::new(self.0))
    }
}

/// `{value!r:rule}` in a text.
pub async fn shown(world: &World, value: &Val, form: char, rule: &str) -> Result<String> {
    let value = match form {
        'r' => Val::from(repr(world, value).await?),
        's' => world.text(value).await?.into(),
        'a' => call(world, "builtins:ascii", Args::new([value.clone()])).await?,
        _ if rule.is_empty() => return world.text(value).await,
        _ => value.clone(),
    };
    if rule.is_empty() {
        return Ok(value.to_text());
    }
    let args = Args::new([value, rule.into()]);
    Ok(call(world, "builtins:format", args).await?.to_text())
}

async fn repr(world: &World, value: &Val) -> Result<String> {
    let args = Args::new([value.clone()]);
    Ok(call(world, "builtins:repr", args).await?.to_text())
}

// Errors and scopes.

/// The error of `raise value`.
pub async fn raised(world: &World, value: &Val) -> Error {
    Error::from_value(value, world)
        .await
        .unwrap_or_else(|error| error)
}

/// The error of `raise value from cause`.
pub async fn raised_from(world: &World, value: &Val, cause: &Val) -> Error {
    let error = raised(world, value).await;
    if !cause.is_none() {
        error.set_cause(raised(world, cause).await);
    }
    error
}

/// Whether `except class` takes the error.
pub async fn takes(world: &World, error: &Error, class: &Val) -> Result<bool> {
    let is_taken = world.is_instance(&error.clone().into(), class).await?;
    if is_taken {
        TAKEN.set(Some(error.clone()));
    }
    Ok(is_taken)
}

/// The start of `with`.
pub async fn enter(world: &World, scope: &Val) -> Result {
    world.call(scope, "__enter__", Args::default()).await
}

/// The end of `with`. The scope can take the error.
pub async fn leave(world: &World, scope: &Val, done: Result<Flow>) -> Result<Flow> {
    let args = ends(world, &done).await?;
    let is_taken = world.call(scope, "__exit__", args).await?;
    finish(world, done, &is_taken).await
}

/// The start of `async with`.
pub async fn enter_async(world: &World, scope: &Val) -> Result {
    let work = world.call(scope, "__aenter__", Args::default()).await?;
    world.wait(work).await
}

/// The end of `async with`.
pub async fn leave_async(world: &World, scope: &Val, done: Result<Flow>) -> Result<Flow> {
    let args = ends(world, &done).await?;
    let work = world.call(scope, "__aexit__", args).await?;
    let is_taken = world.wait(work).await?;
    finish(world, done, &is_taken).await
}

async fn ends(world: &World, done: &Result<Flow>) -> Result<Args> {
    Ok(match done {
        Ok(_) => Args::new([Val::None, Val::None, Val::None]),
        Err(error) => {
            let error = Val::from(error.clone());
            let class = world.get(&error, "__class__").await?;
            Args::new([class, error, Val::None])
        }
    })
}

async fn finish(world: &World, done: Result<Flow>, is_taken: &Val) -> Result<Flow> {
    if done.is_err() && world.is_true(is_taken).await? {
        return Ok(Flow::Next);
    }
    done
}
