//! Runs a script of `libraries.py` with the Rust names in place of the Python libraries. It reads one step as JSON from
//! each line, and prints what came of it.

mod script;

use std::error::Error;

use ferrmes_objects::{Error as Problem, Val, World};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, BufReader, stdin},
    runtime::Runtime,
};

use crate::script::{NAMES, Script};

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let names = [
        ferrmes_google_chat::NAMES,
        ferrmes_matrix::NAMES,
        ferrmes_teams::NAMES,
    ]
    .concat();
    let world = World::new(
        names
            .into_iter()
            .chain(ferrmes_web_objects::names())
            .chain([NAMES]),
    );
    let mut script = Script::new(world.clone());
    let work = async move {
        let wrong = |error: &dyn Error| Problem::new("script:Error", error.to_string());
        let mut lines = BufReader::new(stdin()).lines();
        while let Some(line) = lines.next_line().await.map_err(|error| wrong(&error))? {
            let step: Value = serde_json::from_str(&line).map_err(|error| wrong(&error))?;
            println!("{}", script.step(&step).await);
        }
        Ok(Val::None)
    };
    world
        .block_on(&Runtime::new()?, work)
        .map_err(|error| error.to_string())?;
    Ok(())
}
