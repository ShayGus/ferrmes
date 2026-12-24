//! The Python program with the agent, and what the tests ask there.
use std::{collections::BTreeMap, env, sync::Mutex};

use ferrmes_agent::{Agent, launch};
use ferrmes_objects::{Args, Form, Outside, Result, Val, World};
use futures_util::future::BoxFuture;

/// Hermes answers for what Rust does not have, such as the agent, as it does behind the gateway.
pub(crate) const PYTHON: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-kit/venv/bin/python"
);
const HERMES_COMMAND: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-kit/venv/bin/hermes"
);

/// How often a test asked for each name. With `HERMES_ASKED`, each question is a line of the output too.
pub(crate) static ASKED: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

pub(crate) struct Python(Agent);

impl Python {
    pub(crate) fn new() -> Self {
        Self(Agent::new(|| {
            Ok(launch::run_script(PYTHON, HERMES_COMMAND.as_ref()))
        }))
    }
}

impl Outside for Python {
    fn ask<'a>(
        &'a self,
        on: Option<&'a Val>,
        path: &'a str,
        args: Option<Args>,
        form: Form,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if on.is_none() {
                *ASKED.lock().unwrap().entry(path.to_owned()).or_default() += 1;
            }
            let answer = self.0.ask(on, path, args, form, world).await;
            if env::var_os("HERMES_ASKED").is_some() {
                let on = on.map_or_default(|on| world.class_of(on));
                let answer = match &answer {
                    Ok(value) => value.repr(),
                    Err(error) => format!("{}: {}", error.class(), error.text()),
                };
                println!("    asked {on} {path}: {answer:.200}");
            }
            answer
        })
    }

    fn bases(&self, class: &str) -> Vec<String> {
        self.0.bases(class)
    }

    fn log(&self, logger: &str, level: &str, text: &str) {
        self.0.log(logger, level, text);
    }

    fn end_thread(&self, number: u64) {
        self.0.end_thread(number);
    }
}
