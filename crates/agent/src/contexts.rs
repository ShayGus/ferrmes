//! `contextvars` in both programs: each context of Rust has one in Python.
//!
//! Some variables are in both programs, see `names::VARIABLES`. The others are only in Python. So a copy of a context,
//! such as the one of a new task, must also begin with these values: it names the last snapshot of the context that it
//! comes from.

use std::{
    collections::HashMap,
    mem,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use ferrmes_objects::{Context, Object, Val, Variable, World};
use serde_json::{Map, Value, json};

use crate::{
    names,
    objects::lock,
    values::{Reader, Writer},
};

pub(crate) struct Contexts {
    /// The variable of the store that has the [`Marker`] of each context.
    marker: Arc<Variable>,
    next: AtomicU64,
    known: Mutex<HashMap<u64, Known>>,
    /// The contexts that no work of Rust uses any more.
    left: Mutex<Vec<u64>>,
    left_snapshots: Arc<Mutex<Vec<u64>>>,
}

struct Known {
    context: Arc<Context>,
    /// Whether Python heard that only its own work can still use the context.
    has_left: bool,
    /// The variables as Python knows them.
    variables: HashMap<String, Val>,
}

/// The number of a context. A copy of the context also has it, until the copy gets its own one.
struct Marker {
    number: u64,
    owner: Weak<Context>,
    snapshot: Option<Arc<Snapshot>>,
}

impl Object for Marker {
    fn class(&self) -> &'static str {
        "ferrmes:Marker"
    }
}

/// The values that a context of Python had after a call.
struct Snapshot {
    number: u64,
    left: Arc<Mutex<Vec<u64>>>,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        lock(&self.left).push(self.number);
    }
}

/// The value of a variable that has none, in a message.
fn unset() -> Value {
    json!({"$unset": true})
}

/// The variable that both programs have with this name.
pub(crate) fn variable(name: &str, world: &World) -> Option<Arc<Variable>> {
    let (_, place) = names::VARIABLES.iter().find(|(known, _)| *known == name)?;
    world.name(place).ok()?.as_object::<Variable>()
}

impl Contexts {
    pub(crate) fn new() -> Self {
        Self {
            marker: Variable::new("ferrmes", None),
            next: AtomicU64::new(1),
            known: Mutex::default(),
            left: Mutex::default(),
            left_snapshots: Arc::default(),
        }
    }

    fn marker_of(&self, context: &Arc<Context>) -> Option<Arc<Marker>> {
        let value = Arc::clone(context).sync_scope(|| self.marker.value())?;
        value.as_object::<Marker>()
    }

    /// The number of a context that Python knows.
    pub(crate) fn number_of(&self, context: &Arc<Context>) -> Option<u64> {
        let marker = self.marker_of(context)?;
        (Weak::as_ptr(&marker.owner) == Arc::as_ptr(context)).then_some(marker.number)
    }

    /// The number of a context. A new one also has the snapshot that it begins with.
    fn number(&self, context: &Arc<Context>) -> (u64, Option<Arc<Marker>>) {
        let marker = self.marker_of(context);
        if let Some(marker) = &marker
            && Weak::as_ptr(&marker.owner) == Arc::as_ptr(context)
        {
            return (marker.number, None);
        }
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let mut known = lock(&self.known);
        for (number, known) in known.iter_mut().filter(|(_, known)| !known.has_left) {
            if Arc::strong_count(&known.context) == 1 {
                known.has_left = true;
                lock(&self.left).push(*number);
            }
        }
        known.insert(
            number,
            Known {
                context: Arc::clone(context),
                has_left: false,
                variables: HashMap::new(),
            },
        );
        drop(known);
        self.mark(context, number, None);
        (number, marker)
    }

    fn mark(&self, context: &Arc<Context>, number: u64, snapshot: Option<u64>) {
        let left = Arc::clone(&self.left_snapshots);
        let snapshot = snapshot.map(|number| Arc::new(Snapshot { number, left }));
        let marker = Val::object(Marker {
            number,
            owner: Arc::downgrade(context),
            snapshot,
        });
        Arc::clone(context).sync_scope(|| self.marker.set(marker));
    }

    /// The context of Rust with this number.
    pub(crate) fn find(&self, number: u64) -> Option<Arc<Context>> {
        Some(Arc::clone(&lock(&self.known).get(&number)?.context))
    }

    /// Python does not use these contexts any more.
    pub(crate) fn forget(&self, numbers: &[u64]) {
        let mut known = lock(&self.known);
        let gone: Vec<_> = numbers
            .iter()
            .filter_map(|number| known.remove(number))
            .collect();
        drop(known); // the end of a value can need this lock
        drop(gone);
    }

    /// Adds the context of a question, and the variables that changed since the last message.
    pub(crate) fn write(
        &self,
        context: &Arc<Context>,
        to: &mut Map<String, Value>,
        writer: &mut Writer<'_>,
    ) {
        let (number, from) = self.number(context);
        to.insert("cx".to_owned(), number.into());
        if let Some(marker) = from
            && let Some(snapshot) = &marker.snapshot
        {
            to.insert("from".to_owned(), snapshot.number.into());
            writer.alive.push(Val::Object(marker));
        }
        self.write_changes(number, context, to, writer);
    }

    /// Adds the variables that changed since the last message.
    pub(crate) fn write_changes(
        &self,
        number: u64,
        context: &Context,
        to: &mut Map<String, Value>,
        writer: &mut Writer<'_>,
    ) {
        let now: HashMap<_, _> = context
            .all()
            .into_iter()
            .filter(|(name, _)| names::VARIABLES.iter().any(|(known, _)| known == name))
            .collect();
        let mut all = lock(&self.known);
        let Some(known) = all.get_mut(&number) else {
            return;
        };
        let old = mem::replace(&mut known.variables, now.clone());
        drop(all);
        let mut changed = Map::new();
        for (name, value) in &now {
            if !old.get(name).is_some_and(|old| is_same(old, value)) {
                changed.insert(name.clone(), writer.value(value));
            }
        }
        for name in old.keys().filter(|name| !now.contains_key(*name)) {
            changed.insert(name.clone(), unset());
        }
        if !changed.is_empty() {
            to.insert("vars".to_owned(), changed.into());
        }
    }

    /// What a message of Python says about a context.
    pub(crate) fn read(message: &mut Map<String, Value>, reader: &Reader<'_>) -> News {
        let Some(Value::Object(variables)) = message.remove("vars") else {
            return News {
                variables: Vec::new(),
                snapshot: message.get("snap").and_then(Value::as_u64),
            };
        };
        let variables = variables.into_iter().map(|(name, value)| {
            let value = (value != unset()).then(|| reader.value(value));
            (name, value)
        });
        News {
            variables: variables.collect(),
            snapshot: message.get("snap").and_then(Value::as_u64),
        }
    }

    /// Sets the variables that Python changed. `number` is the one of the context, if it is not a copy.
    pub(crate) fn take(
        &self,
        context: &Arc<Context>,
        number: Option<u64>,
        news: News,
        world: &World,
    ) {
        for (name, value) in news.variables {
            let Some(variable) = variable(&name, world) else {
                continue;
            };
            if let Some(known) = number
                && let Some(known) = lock(&self.known).get_mut(&known)
            {
                match &value {
                    Some(value) => drop(known.variables.insert(name, value.clone())),
                    None => drop(known.variables.remove(&name)),
                }
            }
            Arc::clone(context).sync_scope(|| match value {
                Some(value) => drop(variable.set(value)),
                None => variable.clear(),
            });
        }
        if let (Some(number), Some(_)) = (number, news.snapshot) {
            self.mark(context, number, news.snapshot);
        }
    }

    pub(crate) fn left(&self) -> (Vec<u64>, Vec<u64>) {
        (
            mem::take(&mut lock(&self.left)),
            mem::take(&mut lock(&self.left_snapshots)),
        )
    }
}

/// What changed in a context of Python.
#[derive(Default)]
pub(crate) struct News {
    variables: Vec<(String, Option<Val>)>,
    snapshot: Option<u64>,
}

fn is_same(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Object(a), Val::Object(b)) => Arc::ptr_eq(a, b),
        (Val::Object(_), _) | (_, Val::Object(_)) => false,
        _ => mem::discriminant(a) == mem::discriminant(b) && a.is_equal(b),
    }
}
