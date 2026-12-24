//! The chats of the clients of this computer, such as the terminal and the desktop app. The gateway keeps them, so that
//! a client can close and another one can go on.

mod adapter;
mod adoption;
mod create;
mod info;
mod messages;
mod old;
mod open;
mod prune;
mod restore;
mod route;
mod settings;
mod startup;
mod suggestion;
mod title;

pub(super) use create::parse;

use super::step::{Step, except};
use crate::gateway::rules::{HermesError, Rule, live::Live};

pub(super) const OF_ADAPTER: &[Rule] = adapter::RULES;
pub(super) const OF_CREATE: &[Rule] = create::RULES;
pub(super) const OF_INFO: &[Rule] = info::RULES;
pub(super) const OF_ADOPTION: &[Rule] = adoption::RULES;
pub(super) const OF_MESSAGES: &[Rule] = messages::RULES;
pub(super) const OF_OLD: &[Rule] = old::RULES;
pub(super) const OF_OPEN: &[Rule] = open::RULES;
pub(super) const OF_PRUNE: &[Rule] = prune::RULES;
pub(super) const OF_RESTORE: &[Rule] = restore::RULES;
pub(super) const OF_ROUTE: &[Rule] = route::RULES;
pub(super) const OF_STARTUP: &[Rule] = startup::RULES;
pub(super) const OF_SUGGESTION: &[Rule] = suggestion::RULES;
pub(super) const OF_TITLE: &[Rule] = title::RULES;
pub(super) const RULES: &[Rule] = settings::RULES;

/// What the work gives, or nothing after an error that says nothing to a person. A cancel goes on.
async fn if_known<T: Default>(work: impl Future<Output = Step<T>>) -> Step<T> {
    Ok(except(work.await)?.unwrap_or_default())
}

/// The database of this owner of the chats. Without one, the error is the one of `None.bindings`: some steps go on
/// after it.
async fn storage<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    let store = authority.made_by(find, [authority]).await?;
    store.ok_or_else(|| {
        let text = "'NoneType' object has no attribute 'bindings'";
        HermesError::new("builtins:AttributeError", text)
    })
}
