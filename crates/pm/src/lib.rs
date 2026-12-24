//! The package tool of Hermes (`pm/`), as far as the gateway does its work itself.
//!
//! Hermes keeps the programs that it needs, such as Node.js, in a store, and its Python packages in an environment.
//! The gateway reads what is there. When something is missing, it asks a worker program of Hermes (`pm/worker.py`),
//! which downloads and unpacks. That worker stays a program of Hermes: it makes environments for the Python agent.

mod client;
mod environments;
mod facts;
mod generations;
mod homes;
mod index;
mod installed;
mod locks;
mod near;
mod network;
mod packages;
mod receipt;
mod runtime;
mod target;
#[cfg(test)]
mod tests;
mod user_facing;
mod worker;

use ferrmes_base::{files, python, rules, time};
use rules::{HermesError, Rule};

/// The functions of `pm` that Rust has.
pub static RULES: &[&[Rule]] = &[
    client::RULES,
    environments::RULES,
    facts::RULES,
    generations::RULES,
    homes::RULES,
    index::RULES,
    installed::RULES,
    network::RULES,
    packages::RULES,
    receipt::RULES,
    runtime::RULES,
    target::RULES,
    user_facing::RULES,
];

type Step<T> = Result<T, HermesError>;
