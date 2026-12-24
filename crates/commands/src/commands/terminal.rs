//! What a terminal and the desktop app ask the gateway for, apart from the messages of a chat: settings, folders,
//! pictures, a command of the computer, and what the program costs.

mod approval;
mod change;
mod checkpoints;
mod context;
mod discovery;
mod display;
mod folders;
mod handoff;
mod images;
mod inventory;
mod keep;
mod meter;
mod onboarding;
mod oneshot;
mod place;
mod plugins;
mod prompts;
mod reactions;
mod refine;
mod secrets;
mod settings;
mod setup;
mod shell;
mod side;
mod spent;
mod window;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::step::{Step, new, refusal};
use crate::rules::{Rule, live::Live};

pub(super) const OF_APPROVAL: &[Rule] = approval::RULES;
pub(super) const OF_CHANGE: &[Rule] = change::RULES;
pub(super) const OF_CHECKPOINTS: &[Rule] = checkpoints::RULES;
pub(super) const OF_CONTEXT: &[Rule] = context::RULES;
pub(super) const OF_DISCOVERY: &[Rule] = discovery::RULES;
pub(super) const OF_DISPLAY: &[Rule] = display::RULES;
pub(super) const OF_FOLDERS: &[Rule] = folders::RULES;
pub(super) const OF_HANDOFF: &[Rule] = handoff::RULES;
pub(super) const OF_IMAGES: &[Rule] = images::RULES;
pub(super) const OF_INVENTORY: &[Rule] = inventory::RULES;
pub(super) const OF_INVENTORY_KEPT: &[Rule] = inventory::KEPT;
pub(super) const OF_INVENTORY_POLICY: &[Rule] = inventory::OF_POLICY;
pub(super) const OF_KEEP: &[Rule] = keep::RULES;
pub(super) const OF_METER: &[Rule] = meter::RULES;
pub(super) const OF_ONBOARDING: &[Rule] = onboarding::RULES;
pub(super) const OF_ONESHOT: &[Rule] = oneshot::RULES;
pub(super) const OF_PLACE: &[Rule] = place::RULES;
pub(super) const OF_PLUGINS: &[Rule] = plugins::RULES;
pub(super) const OF_PROMPTS: &[Rule] = prompts::RULES;
pub(super) const OF_REACTIONS: &[Rule] = reactions::RULES;
pub(super) const OF_REFINE: &[Rule] = refine::RULES;
pub(super) const OF_SECRETS: &[Rule] = secrets::RULES;
pub(super) const OF_SETTINGS: &[Rule] = settings::RULES;
pub(super) const OF_SETUP: &[Rule] = setup::RULES;
pub(super) const OF_SHELL: &[Rule] = shell::RULES;
pub(super) const OF_SIDE: &[Rule] = side::RULES;
pub(super) const OF_SPENT: &[Rule] = spent::RULES;
pub(super) const OF_WINDOW: &[Rule] = window::RULES;

/// The parameters of a request.
type Params = Map<String, Value>;

/// The function for each request, with the connection of the client in it.
fn bound(client: &Live<'_>, all: &[(&str, &str)]) -> Value {
    let bind = |name: &str| new("functools:partial", (client.other(name), client), json!({}));
    let all = all
        .iter()
        .map(|(method, name)| ((*method).to_owned(), bind(name)));
    all.collect::<Params>().into()
}

/// Refuses a request that has another parameter than these.
fn check_names(params: &Params, names: &[&str]) -> Step<()> {
    if params.keys().any(|name| !names.contains(&name.as_str())) {
        return Err(refusal("invalid_params"));
    }
    Ok(())
}

/// The id of the chat of a request. A request without one is refused.
async fn chat_id(chat: &Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    if id.as_str().is_none_or(str::is_empty) {
        return Err(refusal("invalid_params"));
    }
    Ok(id)
}

/// Whether the client may do this with the chat. A chat that is not open is refused too.
async fn authorize(
    client: &Live<'_>,
    chat: &Live<'_>,
    params: &Params,
    capability: &str,
) -> Step<()> {
    let check = "gateway.session_busy_controls:authorize";
    let checked = client.function::<Value>(check, (client, chat, params, capability));
    checked.await.map(|_| ())
}

/// What a function gives that runs on another thread. The first argument is the function.
async fn in_thread<T: serde::de::DeserializeOwned>(
    any: &Live<'_>,
    args: impl Serialize,
) -> Step<T> {
    any.function("asyncio:to_thread", args).await
}

/// Does the work with the settings and the secrets of the profile of the client.
async fn in_profile<T>(authority: &Live<'_>, work: impl Future<Output = Step<T>>) -> Step<T> {
    let home = home(authority).await?;
    let scope = authority.other("gateway.run:_profile_runtime_scope");
    scope.within("", [home], work).await
}

/// The folder of the profile, as a path of Python.
async fn home(authority: &Live<'_>) -> Step<Value> {
    let profile: Value = authority.field("profile_id").await?;
    Ok(new("pathlib:Path", [profile], json!({})))
}

/// A file in the folder of the profile.
async fn file(authority: &Live<'_>, name: &str) -> Step<Value> {
    let home = home(authority).await?;
    Ok(new("operator:truediv", (home, name), json!({})))
}
