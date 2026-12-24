//! The objects that one program has and the other one uses.

use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use ferrmes_objects::{Args, Error, Form, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use crate::{line::Line, names};

/// The field of an error that has the same error of Python.
pub(crate) const IN_PYTHON: &str = "__python__";

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What each side knows of the objects of the other one.
pub(crate) struct Objects {
    line: Weak<Line>,
    /// The objects of Rust that Python has.
    own: Mutex<Own>,
    /// The objects of Python that Rust has.
    remote: Mutex<HashMap<u64, Weak<Remote>>>,
    /// Those that Rust does not have any more, each with the number of times that it came.
    gone: Mutex<Vec<(u64, u64)>>,
    /// The classes of Python, each with what Python told about it.
    classes: Mutex<HashMap<String, Arc<About>>>,
    /// The classes of Rust that Python knows.
    told: Mutex<HashSet<String>>,
}

#[derive(Default)]
struct Own {
    next: u64,
    /// Each object with the number of times that it went to Python.
    objects: HashMap<u64, (Arc<dyn Object>, u64)>,
    /// The number of an object by its place.
    numbers: HashMap<usize, u64>,
}

/// What Python told about a class.
#[derive(Default)]
struct About {
    bases: Vec<String>,
    methods: HashSet<String>,
}

fn place_of(object: &Arc<dyn Object>) -> usize {
    Arc::as_ptr(object).cast::<()>().addr()
}

impl Objects {
    pub(crate) fn new(line: Weak<Line>) -> Self {
        Self {
            line,
            own: Mutex::default(),
            remote: Mutex::default(),
            gone: Mutex::default(),
            classes: Mutex::default(),
            told: Mutex::default(),
        }
    }

    /// The number for an object of Rust that goes to Python.
    pub(crate) fn give(&self, object: &Arc<dyn Object>) -> u64 {
        let mut own = lock(&self.own);
        let own = &mut *own;
        let number = *own.numbers.entry(place_of(object)).or_insert_with(|| {
            own.next += 1;
            own.next
        });
        let entry = own.objects.entry(number);
        entry.or_insert_with(|| (Arc::clone(object), 0)).1 += 1;
        number
    }

    /// An object of Rust that comes back.
    pub(crate) fn own(&self, number: u64) -> Option<Val> {
        let own = lock(&self.own);
        let (object, _) = own.objects.get(&number)?;
        Some(Val::Object(Arc::clone(object)))
    }

    /// Python does not have these objects any more.
    pub(crate) fn drop_own(&self, gone: &[(u64, u64)]) {
        let mut ended = Vec::new(); // the end of an object can need this lock
        let mut own = lock(&self.own);
        for (number, count) in gone {
            let Some((_, left)) = own.objects.get_mut(number) else {
                continue;
            };
            *left = left.saturating_sub(*count);
            if *left == 0
                && let Some((object, _)) = own.objects.remove(number)
            {
                own.numbers.remove(&place_of(&object));
                ended.push(object);
            }
        }
        drop(own);
    }

    /// An object of Python that comes. The same object of Python is always the same one here.
    pub(crate) fn take(
        &self,
        number: u64,
        class: Option<&str>,
        is_async: bool,
        value: Option<Val>,
    ) -> Val {
        let mut remote = lock(&self.remote);
        let known = remote.get(&number).and_then(Weak::upgrade);
        let object = known.unwrap_or_else(|| {
            let object = Arc::new(Remote {
                line: Weak::clone(&self.line),
                number,
                class: class.unwrap_or("builtins:object").to_owned(),
                about: class.and_then(|class| lock(&self.classes).get(class).cloned()),
                is_async,
                value: Mutex::default(),
                count: AtomicU64::new(0),
            });
            remote.insert(number, Arc::downgrade(&object));
            object
        });
        drop(remote);
        object.count.fetch_add(1, Ordering::Relaxed);
        if value.is_some() {
            *lock(&object.value) = value;
        }
        Val::Object(object)
    }

    /// The objects of Python that Rust does not have any more.
    pub(crate) fn dropped(&self) -> Vec<(u64, u64)> {
        mem::take(&mut lock(&self.gone))
    }

    pub(crate) fn learn(&self, classes: Map<String, Value>) {
        let mut known = lock(&self.classes);
        for (name, mut parts) in classes {
            let mut names = |part: &str| {
                let names = parts.get_mut(part).map(Value::take);
                serde_json::from_value::<Vec<String>>(names.unwrap_or_default()).unwrap_or_default()
            };
            let bases = names("bases");
            let methods = names("methods").into_iter().collect();
            known.insert(name, Arc::new(About { bases, methods }));
        }
    }

    pub(crate) fn bases(&self, class: &str) -> Vec<String> {
        lock(&self.classes)
            .get(class)
            .map_or_default(|about| about.bases.clone())
    }

    /// Whether Python hears of this class of Rust for the first time.
    pub(crate) fn is_new_class(&self, class: &str) -> bool {
        lock(&self.told).insert(class.to_owned())
    }

    /// The name of one of the objects that Hermes compares with `is`.
    pub(crate) fn mark(&self, value: &Val, world: &World) -> Option<&'static str> {
        let is_it = |name: &&&str| world.name(name).is_ok_and(|mark| mark.is_equal(value));
        (world.class_of(value) == "builtins:object")
            .then(|| names::MARKS.iter().find(is_it).copied())
            .flatten()
    }
}

/// An object of Python.
pub(crate) struct Remote {
    line: Weak<Line>,
    number: u64,
    class: String,
    about: Option<Arc<About>>,
    /// Whether it is an `async` function.
    is_async: bool,
    /// The plain value of an object that has one, as it was when the object came for the last time.
    value: Mutex<Option<Val>>,
    /// How many times it came.
    count: AtomicU64,
}

impl Remote {
    pub(crate) const fn number(&self) -> u64 {
        self.number
    }

    fn line(&self) -> Result<Arc<Line>> {
        let ended = || Error::new("builtins:RuntimeError", "the agent program has ended");
        self.line.upgrade().ok_or_else(ended)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        let Some(line) = self.line.upgrade() else {
            return;
        };
        let mut remote = lock(&line.objects.remote);
        // A new one can have the same number already.
        if remote
            .get(&self.number)
            .is_some_and(|known| known.strong_count() == 0)
        {
            remote.remove(&self.number);
        }
        drop(remote);
        let count = *self.count.get_mut();
        lock(&line.objects.gone).push((self.number, count));
    }
}

impl Object for Remote {
    fn class(&self) -> &str {
        &self.class
    }

    fn is_outside(&self) -> bool {
        true
    }

    fn has(&self, name: &str) -> bool {
        match &self.about {
            Some(about) => about.methods.contains(name),
            None => false,
        }
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if name == "__is_async__" {
                return Ok(Some(self.is_async.into()));
            }
            let line = self.line()?;
            match line
                .ask(Some(&Val::Object(self)), name, None, Form::Value, world)
                .await
            {
                Ok(value) => Ok(Some(value)),
                Err(error) if error.class() == "builtins:AttributeError" => Ok(None),
                Err(error) => Err(error),
            }
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let line = self.line()?;
            let on = Val::Object(self);
            if name == "__await__" {
                let own = world.clone();
                return Ok(world.later_to_its_end(async move { line.wait(&on, &own).await }));
            }
            line.ask(Some(&on), name, Some(args), Form::Later, world)
                .await
        })
    }

    fn plain(&self) -> Option<Val> {
        lock(&self.value).clone()
    }

    /// A text or a number whose class is in Python is equal to the same text or number.
    fn key(&self) -> Option<Val> {
        let value = lock(&self.value).clone()?;
        matches!(value, Val::Text(_) | Val::Int(_) | Val::Bytes(_)).then_some(value)
    }

    fn text(&self) -> Option<String> {
        self.key().map(|value| value.to_text())
    }
}
