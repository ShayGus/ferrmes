//! What happens to a message while the chat has a turn.

mod ack;
mod agent;
mod answer;
mod carry;
mod chats;
mod closes;
mod cold_review;
mod command;
mod confirm;
mod controls;
mod dispatch;
mod entry;
mod envelope;
mod events;
mod fifo;
mod handles;
mod idle;
mod ingress;
mod lease;
mod owner;
mod policy;
mod queue;
mod reply;
mod resume;
mod retire;
mod routes;
mod running;
mod settings;
mod slots;
mod turn_fields;
mod turns;
mod viewer;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::rules::{HermesError, Rule, live::Live, values::Tuple};
use crate::gateway::rules::values::NEW;

pub(super) const RULES: &[&[Rule]] = &[
    ack::RULES,
    agent::RULES,
    answer::RULES,
    carry::RULES,
    chats::RULES,
    closes::RULES,
    cold_review::RULES,
    command::RULES,
    confirm::RULES,
    controls::RULES,
    dispatch::RULES,
    entry::RULES,
    envelope::RULES,
    events::RULES,
    fifo::RULES,
    handles::RULES,
    idle::RULES,
    ingress::arrive::RULES,
    ingress::burst::RULES,
    ingress::busy::RULES,
    ingress::context::RULES,
    ingress::deliver::RULES,
    ingress::marker::RULES,
    ingress::media::admit::RULES,
    ingress::media::capture::RULES,
    ingress::media::lease::RULES,
    ingress::media::release::RULES,
    ingress::media::retry::RULES,
    ingress::producer::RULES,
    ingress::run::RULES,
    lease::RULES,
    owner::admit::RULES,
    owner::drain::RULES,
    owner::end::RULES,
    owner::gate::RULES,
    owner::join::RULES,
    owner::publish::RULES,
    owner::start::RULES,
    owner::state::RULES,
    owner::stop::RULES,
    policy::create::RULES,
    policy::keys::RULES,
    policy::read::RULES,
    policy::refresh::RULES,
    policy::restore::RULES,
    policy::route::RULES,
    policy::secrets::RULES,
    policy::tools::RULES,
    policy::turn::RULES,
    queue::batch::RULES,
    queue::complete::RULES,
    queue::hold::RULES,
    queue::input::RULES,
    queue::live_turn::RULES,
    queue::notes::RULES,
    queue::results::RULES,
    queue::settle::RULES,
    queue::steer::RULES,
    queue::unattended::RULES,
    reply::RULES,
    resume::RULES,
    retire::RULES,
    routes::lifecycle::RULES,
    routes::load::RULES,
    routes::prune::RULES,
    routes::recovery::RULES,
    routes::save::RULES,
    routes::state::RULES,
    routes::store::RULES,
    routes::stores::RULES,
    running::RULES,
    settings::RULES,
    slots::RULES,
    turn_fields::RULES,
    turns::RULES,
    viewer::automation::RULES,
    viewer::cards::RULES,
    viewer::connect::RULES,
    viewer::hello::RULES,
    viewer::hello::IN_THREAD,
    viewer::hooks::RULES,
    viewer::inbox::RULES,
    viewer::labels::RULES,
    viewer::presence::RULES,
    viewer::requests::RULES,
    viewer::side::control::RULES,
    viewer::side::file::RULES,
    viewer::side::programs::RULES,
    viewer::side::read::RULES,
    viewer::side::roster::RULES,
    viewer::side::tools::RULES,
];

/// The result of a step that Python can break.
type Step<T> = Result<T, HermesError>;

/// The values for these keys of a dictionary, with one look at Python. A key that is not there gives a null.
pub(super) async fn values<T: DeserializeOwned>(of: &Live<'_>, keys: &[&str]) -> Step<T> {
    let get = made("operator:attrgetter", &["get"]);
    let get = made("operator:call", &(get, of));
    of.function("builtins:list", [made("builtins:map", &(get, keys))])
        .await
}

/// Whether Python takes each of these fields for true, with one look at Python.
async fn truths(of: &Live<'_>, names: &[&str]) -> Step<Vec<bool>> {
    let get = made("operator:attrgetter", &names);
    let all = made("operator:call", &(get, of));
    let all = made("builtins:map", &(of.other("builtins:bool"), all));
    of.function("builtins:list", [all]).await
}

/// The arguments of a function that takes none.
pub(super) const NONE: [Value; 0] = [];

/// The result of a function that Python calls when it gets this value. `args` is a list, and [`NONE`] is an empty one.
pub(super) fn made(function: &str, args: &impl Serialize) -> Value {
    json!({(NEW.as_str()): function, "args": args, "named": {}})
}

/// The id of the chat in a `SessionRef`.
async fn session_of(near: &Live<'_>) -> Step<Value> {
    near.field("session_id").await
}

/// The state of a chat that is open in this gateway.
async fn live_chat<'a>(owner: &Live<'a>, near: &Live<'_>) -> Step<Option<Live<'a>>> {
    owner.make("sessions.get", [session_of(near).await?]).await
}

/// The database of the profile that this `SessionAuthority` serves.
pub(super) async fn storage<'a>(owner: &Live<'a>) -> Step<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    owner.other(find).part_of("", [owner]).await
}

/// One row of the queue in the database.
async fn admission<'a>(store: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let named = json!({"admission_id": id});
    store.make_named("admissions.get", (), named).await
}

/// `functools.partial(function, *args, **named)`.
pub(super) async fn partial<'a>(
    any: &Live<'a>,
    args: impl Serialize,
    named: Value,
) -> Step<Live<'a>> {
    let partial = any.other("functools:partial");
    partial.part_of_named("", args, named).await
}

/// Writes to the database in another thread, in a task that ends also when the caller goes away. `named` says what
/// follows.
async fn tracked_write<T: DeserializeOwned>(
    owner: &Live<'_>,
    write: impl Serialize,
    named: Value,
) -> Step<T> {
    let run = owner.other("gateway.session_runtime_workers:tracked_write");
    run.call_named("", (owner, write), named).await
}

/// Counts one more in a field.
async fn add_to(object: &Live<'_>, field: &str) -> Step<()> {
    let number: i64 = object.field(field).await?;
    object.set(field, number + 1).await
}

/// More than one field of an object, with one look at Python. `T` is a Rust tuple or a `Vec`.
pub(super) async fn fields<T: DeserializeOwned>(of: &Live<'_>, names: &[&str]) -> Step<T> {
    let getter = of.other("operator:attrgetter").part_of("", names).await?;
    let values: Tuple<T> = getter.call("", [of]).await?;
    Ok(values.items)
}
