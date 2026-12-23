//! The queue of the messages in the database. It holds after a restart.

pub(super) mod batch;
pub(super) mod complete;
pub(super) mod hold;
pub(super) mod input;
pub(super) mod live_turn;
pub(super) mod notes;
pub(super) mod results;
pub(super) mod settle;
pub(super) mod steer;
pub(super) mod unattended;

use serde_json::Value;

use super::{Step, values};
use crate::gateway::rules::{Call, live::Live};

/// A message that the gateway took out of the queue for a turn. The row can have pictures and a long history, so it
/// stays in Python, and only the fields that a step needs come here.
#[derive(Clone)]
struct Claim<'a> {
    owner: Live<'a>,
    live: Live<'a>,
    near: Live<'a>,
    row: Live<'a>,
}

impl<'a> Claim<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            owner: Live::argument(call, "authority"),
            live: Live::argument(call, "live"),
            near: Live::argument(call, "ref"),
            row: Live::argument(call, "row"),
        }
    }

    /// The rows of all messages that the turn answers, with their ids.
    async fn rows(&self) -> Step<Vec<(Value, Live<'a>)>> {
        let id = self.row.call("__getitem__", ["admission_id"]).await?;
        let mut rows = vec![(id, self.row.clone())];
        if let Some(others) = self.row.make("get", ["batch_rows"]).await? {
            for index in 0..others.length().await? {
                let row = others.part_of("__getitem__", [index]).await?;
                let id = row.call("__getitem__", ["admission_id"]).await?;
                rows.push((id, row));
            }
        }
        Ok(rows)
    }
}

/// The ids of all messages that the turn answers. The first one gets the answer.
async fn ids(row: &Live<'_>) -> Step<Vec<Value>> {
    let [id, others]: [Value; 2] = values(row, &["admission_id", "batch_ids"]).await?;
    let mut ids = vec![id];
    ids.extend_from_slice(complete::items_of(&others));
    Ok(ids)
}
