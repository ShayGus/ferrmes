//! The routes: which conversation each chat is in. The gateway keeps them in memory, in the database and in a file, so
//! that a chat goes on after a restart.

mod changes;
pub(super) mod lifecycle;
pub(super) mod load;
pub(super) mod prune;
pub(super) mod recovery;
pub(super) mod save;
pub(super) mod state;
pub(super) mod store;
pub(super) mod stores;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::Step;
use crate::gateway::{
    delivery::objects::shown,
    python::is_true,
    rules::{
        live::Live,
        values::{Plain, Tuple},
    },
};

/// The rows of the routes, one for each chat.
type Rows = Map<String, Value>;

/// A name of one of the modules, such as `session_lifecycle`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, module: &str, name: &str) -> Live<'a> {
    any.other(&format!("gateway.{module}:{name}"))
}

/// The database that has the conversation of this chat.
async fn store_of<'a>(this: &Live<'a>, key: impl Serialize) -> Step<Option<Live<'a>>> {
    this.make("_persistence_for_key", [key]).await
}

/// The route of a chat.
async fn entry_of<'a>(this: &Live<'a>, key: &str) -> Step<Option<Live<'a>>> {
    this.make("_entries.get", [key]).await
}

/// Whether a conversation belongs to a helper agent, and no chat took it over.
async fn is_child(record: &Live<'_>) -> Step<bool> {
    let row = record.part_of("as_session_row", ()).await?;
    let is_child = "gateway.session_lifecycle:is_delegate_child_row";
    record.function(is_child, [row]).await
}

/// Writes all routes. `save` has the rows and the number of the write.
async fn persist(this: &Live<'_>, save: &Live<'_>) -> Step<Value> {
    let (Plain(rows), number): (Plain, i64) = save.field::<Tuple<_>>("").await?.items;
    this.call("_persist_routing_data", (rows, number)).await
}

/// The name of the profile that this program works for.
async fn active_profile(any: &Live<'_>) -> Step<String> {
    let find = "hermes_cli.profiles:get_active_profile_name";
    let name: Value = any.function(find, ()).await?;
    Ok(if is_true(&name) {
        shown(&name)
    } else {
        "default".to_owned()
    })
}

/// The rows of these conversations are in the database now.
async fn rows_ready(this: &Live<'_>, ids: &[String]) -> Step<()> {
    let work = async {
        for id in ids {
            this.call::<Value>("_rows_pending.discard", [id]).await?;
        }
        Ok(())
    };
    this.hold("_lock", work).await
}

/// A row with the number of its write.
type Numbered = Tuple<(i64, String)>;

/// The numbered rows of a dictionary.
#[derive(Default, Deserialize)]
#[serde(transparent)]
struct NumberedRows(BTreeMap<String, Numbered>);
