//! Files with YAML that many functions read: the value of a file stays in the memory until the file changes.

use std::path::Path;

use serde_json::Value;

use super::{backend::read_file, files::version};
use crate::{
    helpers::{folders::failed, paths::text},
    rules::{HermesError, live::Live, values::Tuple},
    step::Step,
};

const CACHE: &str = "utils.files:_YAML_FILE_CACHE";

/// The value of a file. Two calls give the same object, so nobody may change it.
pub(super) async fn read<'a>(near: &Live<'a>, path: &Path) -> Step<Option<Live<'a>>> {
    let version = version(path, false).map_err(|error| failed(&error, path))?;
    let (table, name) = (near.other(CACHE), text(path));
    let of_file = async || match table.make("get", [&name]).await? {
        Some(row) if row.value::<Tuple<Vec<Value>>>(0).await?.items == version => Ok(Some(row)),
        _ => Ok::<_, HermesError>(None),
    };
    let row = match of_file().await? {
        Some(row) => Some(row),
        None => {
            let value: Value = read_file(near, path).await?;
            let version = Tuple {
                items: version.clone(),
            };
            table
                .put(
                    "",
                    &name,
                    Tuple {
                        items: (version, value),
                    },
                )
                .await?;
            of_file().await?
        }
    };
    match row {
        Some(row) => row.item(1).await,
        None => Ok(None),
    }
}
