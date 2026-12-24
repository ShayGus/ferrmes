//! The environment, which is the same in both programs. The start of the `hermes` command in Python changes it too.
//! Also the few variables of modules that say which profile the process is for. Only Rust changes these.

use std::{collections::HashMap, sync::Mutex};

use ferrmes_objects::World;
use ferrmes_stdlib::environ;
use serde_json::{Map, Value};

use crate::objects::lock;

/// The variables of modules, and what they are when Python starts.
const GLOBALS: [(&str, Value); 3] = [
    ("agent.secret_scope:_AUTO_PINNED_HOME", Value::Null),
    ("agent.secret_scope:_MULTIPLEX_ACTIVE", Value::Bool(false)),
    ("hermes_constants:_PINNED_PROCESS_HERMES_HOME", Value::Null),
];

/// The variables as Python knows them.
pub(crate) struct Environ(Mutex<Known>);

struct Known {
    values: HashMap<String, String>,
    /// The number of changes in Rust until now.
    changes: u64,
    globals: [(&'static str, Value); GLOBALS.len()],
}

impl Environ {
    /// The environment of a program that starts now.
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Known {
            changes: environ::changes(),
            values: environ::all().into_iter().collect(),
            globals: GLOBALS,
        }))
    }

    /// The variables of modules that Rust changed since the last time.
    pub(crate) fn globals(&self, world: &World) -> Map<String, Value> {
        let mut news = Map::new();
        for (name, known) in &mut lock(&self.0).globals {
            let value = world.name(name).ok().and_then(|value| value.to_json());
            if let Some(value) = value.filter(|value| value != known) {
                news.insert((*name).to_owned(), value.clone());
                *known = value;
            }
        }
        news
    }

    /// What Rust changed since the last time.
    pub(crate) fn news(&self) -> Map<String, Value> {
        let mut known = lock(&self.0);
        let changes = environ::changes();
        if changes == known.changes {
            return Map::new();
        }
        let now: HashMap<_, _> = environ::all().into_iter().collect();
        let gone = known.values.keys().filter(|name| !now.contains_key(*name));
        let mut news: Map<_, _> = gone.map(|name| (name.clone(), Value::Null)).collect();
        for (name, value) in &now {
            if known.values.get(name) != Some(value) {
                news.insert(name.clone(), value.as_str().into());
            }
        }
        known.values = now;
        known.changes = changes;
        news
    }

    /// Takes over what Python changed. The first message has `all` variables.
    pub(crate) fn take(&self, all: Option<Map<String, Value>>, changed: Map<String, Value>) {
        let mut known = lock(&self.0);
        let mut set = |name: String, value: Option<&str>| {
            if known.values.get(&name).map(String::as_str) != value {
                environ::set(&name, value);
                match value {
                    Some(value) => drop(known.values.insert(name, value.to_owned())),
                    None => drop(known.values.remove(&name)),
                }
            }
        };
        if let Some(all) = all {
            for (name, _) in environ::all() {
                if !all.contains_key(&name) {
                    set(name, None);
                }
            }
            for (name, value) in &all {
                set(name.clone(), value.as_str());
            }
        }
        for (name, value) in changed {
            set(name, value.as_str());
        }
    }
}
