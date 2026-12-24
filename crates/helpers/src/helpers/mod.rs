//! The helpers of Hermes. Each module here is one or more modules of Hermes, and each function has a rule with the name
//! that the gateway calls.
//!
//! A rule here does the work of all functions that the original calls, so it is `alone`. What can change while the
//! program runs (a variable of the environment, the profile of a task) comes from the store.

pub(crate) mod env;
pub(crate) mod folders;
pub(crate) mod homes;
pub(crate) mod machine;
pub(crate) mod paths;
pub(crate) mod reasoning;
pub(crate) mod scope;
pub(crate) mod write;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    env::RULES,
    folders::RULES,
    homes::RULES,
    machine::RULES,
    reasoning::RULES,
    scope::RULES,
    write::RULES,
];
