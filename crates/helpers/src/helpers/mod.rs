//! The helpers of Hermes. Each module here is one or more modules of Hermes, and each function has a rule with the name
//! that the gateway calls.
//!
//! A rule here does the work of all functions that the original calls, so it is `alone`. What can change while the
//! program runs (a variable of the environment, the profile of a task) comes from the store.

mod env;
mod folders;
mod homes;
mod machine;
mod paths;
mod reasoning;
mod scope;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    env::RULES,
    folders::RULES,
    homes::RULES,
    machine::RULES,
    reasoning::RULES,
    scope::RULES,
];
