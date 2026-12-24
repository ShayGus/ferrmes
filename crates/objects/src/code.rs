//! Functions of Hermes whose Rust code works on the values of the store, without a rule. `test-kit/port.py` writes them.

use std::{
    mem,
    sync::{Arc, Mutex},
};

use futures_util::future::BoxFuture;
use indexmap::IndexMap;
use tokio::sync::oneshot;

use crate::{Error, Object, Result, Val, World, function::Function, value::lock};

/// The code of a function. It gets its arguments with their names.
pub type Body = fn(Locals) -> BoxFuture<'static, Result>;

/// The way between a generator and its caller.
#[derive(Default)]
pub(crate) struct Gate {
    pub(crate) given: Mutex<Option<Val>>,
    pub(crate) resume: Mutex<Option<oneshot::Sender<Result>>>,
}

impl Gate {
    /// `yield value`: waits until the caller wants the next one.
    pub(crate) async fn give(&self, value: Val) -> Result {
        let (sender, back) = oneshot::channel();
        *lock(&self.resume) = Some(sender);
        *lock(&self.given) = Some(value);
        // Nobody holds the generator any more.
        let ended = |_| Error::with_args("builtins:GeneratorExit", Vec::new());
        back.await.map_err(ended)?
    }
}

/// What a function starts with.
pub struct Locals {
    world: World,
    values: IndexMap<String, Val>,
    gate: Arc<Gate>,
}

impl Locals {
    pub(crate) fn new(world: World, values: IndexMap<String, Val>, gate: Arc<Gate>) -> Self {
        Self {
            world,
            values,
            gate,
        }
    }

    pub fn world(&self) -> World {
        self.world.clone()
    }

    /// The value of an argument.
    pub fn take(&mut self, name: &str) -> Val {
        self.values
            .get_mut(name)
            .map(mem::take)
            .unwrap_or_default()
    }

    /// A name that this function and another one inside or around it use.
    pub fn shared(&mut self, name: &str) -> Shared {
        Shared::of(self.take(name))
    }

    /// `yield value`. The answer is what the caller sends.
    pub async fn give(&self, value: Val) -> Result {
        self.gate.give(value).await
    }
}

/// A name that a function and the functions inside it use together.
#[derive(Clone)]
pub struct Shared(Arc<Cell>);

struct Cell(Mutex<Val>);

impl Object for Cell {
    fn class(&self) -> &'static str {
        "types:CellType"
    }
}

impl Shared {
    /// The name with its first value. The value can be such a name already, from the function around.
    pub fn of(value: Val) -> Self {
        let cell = value.as_object::<Cell>();
        Self(cell.unwrap_or_else(|| Arc::new(Cell(Mutex::new(value)))))
    }

    pub fn get(&self) -> Val {
        lock(&self.0.0).clone()
    }

    pub fn set(&self, value: Val) {
        let old = mem::replace(&mut *lock(&self.0.0), value);
        // The end of the old value can lead back to this name.
        drop(old);
    }

    fn value(&self) -> Val {
        Val::Object(Arc::clone(&self.0) as _)
    }
}

/// A parameter of a function in a function: its name, its kind as in `hermes.json`, and its default.
pub struct Param {
    pub name: &'static str,
    pub kind: &'static str,
    pub default: Option<Val>,
}

/// The code of a function that another function made.
pub(crate) struct Own {
    pub(crate) body: Body,
    pub(crate) params: Vec<Param>,
}

impl World {
    /// A function that another one makes: `def` or `lambda` inside of it. `shared` are the names that it has from there.
    pub fn closure(
        &self,
        name: &str,
        kinds: &'static [&'static str],
        body: Body,
        params: Vec<Param>,
        shared: &[(&str, &Shared)],
    ) -> Val {
        let shared = shared
            .iter()
            .map(|(name, shared)| ((*name).to_owned(), shared.value()));
        Val::object(Function::with_code(
            name,
            kinds,
            Own { body, params },
            shared.collect(),
        ))
    }
}
