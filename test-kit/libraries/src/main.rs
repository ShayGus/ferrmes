//! Runs a script of `libraries.py` with the Rust names in place of the Python libraries. It reads one step as JSON from
//! each line, and prints what came of it.

mod script;

use std::{error::Error, io::stdin};

use ferrmes_objects::World;
use serde_json::Value;

use crate::script::{NAMES, Script};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let names = [
        ferrmes_google_chat::NAMES,
        ferrmes_matrix::NAMES,
        ferrmes_teams::NAMES,
    ]
    .concat();
    let mut script = Script::new(World::new(
        names
            .into_iter()
            .chain(ferrmes_web_objects::names())
            .chain([NAMES]),
    ));
    for line in stdin().lines() {
        let step: Value = serde_json::from_str(&line?)?;
        println!("{}", script.step(&step).await);
    }
    Ok(())
}
