//! The environment, which is the same in both programs. The start of the `hermes` command in Python changes it too.

use std::{collections::HashMap, sync::Mutex};

use ferrmes_stdlib::environ;
use serde_json::{Map, Value};

use crate::objects::lock;

/// The variables as Python knows them.
pub(crate) struct Environ(Mutex<Known>);

struct Known {
    values: HashMap<String, String>,
    /// The number of changes in Rust until now.
    changes: u64,
}

impl Environ {
    /// The environment of a program that starts now.
    pub(crate) fn new() -> Self {
        Self(Mutex::new(Known {
            changes: environ::changes(),
            values: environ::all().into_iter().collect(),
        }))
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
        *known = Known {
            values: now,
            changes,
        };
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
