//! The JSON files of the gateway that name a chat by its place or by its key.

use std::{
    fs,
    path::{Path, PathBuf},
};

use ferrmes_types::{Json, JsonError, JsonObject};

use super::{Counts, WriteFile};
use crate::{StoreError, hermes_format::utf8_error};

pub(super) fn voice_modes(home: &Path) -> PathBuf {
    home.join("gateway_voice_mode.json")
}

/// A copy of the routes. An older gateway used only this file.
pub(super) fn mirror(home: &Path) -> PathBuf {
    home.join("sessions").join("sessions.json")
}

/// The members of the file. A file that is missing or damaged has none.
pub(super) fn members(path: &Path) -> Result<JsonObject, StoreError> {
    match read(path) {
        Ok(json) => Ok(json.to_object().unwrap_or_default()),
        Err(StoreError::File { .. } | StoreError::Json(JsonError::Syntax { .. })) => {
            Ok(JsonObject::default())
        }
        Err(error) => Err(error),
    }
}

/// The names in the order of Python. A name with half of a surrogate pair is an error, because nobody can print it.
pub(super) fn sorted_names(members: &JsonObject) -> Result<Vec<String>, StoreError> {
    let names = members.iter().map(|(name, _)| {
        let name = name.as_str().map_err(|_| StoreError::HalfCharacter)?;
        Ok(name.to_owned())
    });
    let mut names = names.collect::<Result<Vec<_>, StoreError>>()?;
    names.sort_unstable();
    Ok(names)
}

/// Gives an entry the profile of its bot. An entry that has the new name already stays.
pub(super) fn rekey_voice_mode(
    path: &Path,
    name: &str,
    owner: &str,
    write: WriteFile<'_>,
) -> Result<Counts, StoreError> {
    let mut members = read_object(path)?;
    let Some(mode) = members.remove(name) else {
        return Ok(Vec::new());
    };
    let new_name = format!("{owner}:{name}");
    if members.get(&new_name).is_none() {
        members.insert(&new_name, mode);
    }
    save(path, &members, false, write)?;
    Ok(vec![("voice_rekeyed", 1)])
}

pub(super) fn drop_from_mirror(
    path: &Path,
    name: &str,
    write: WriteFile<'_>,
) -> Result<Counts, StoreError> {
    let mut members = read_object(path)?;
    if members.remove(name).is_none() {
        return Ok(Vec::new());
    }
    save(path, &members, true, write)?;
    Ok(vec![("sessions_json_dropped", 1)])
}

fn save(
    path: &Path,
    members: &JsonObject,
    is_private: bool,
    write: WriteFile<'_>,
) -> Result<(), StoreError> {
    let text = Json::from(members).to_pretty_text();
    write(path, &text, is_private).map_err(|source| StoreError::File {
        path: path.to_owned(),
        source,
    })
}

fn read_object(path: &Path) -> Result<JsonObject, StoreError> {
    let wrong = || StoreError::WrongType(format!("{} is no JSON object", path.display()));
    read(path)?.to_object().ok_or_else(wrong)
}

fn read(path: &Path) -> Result<Json, StoreError> {
    let bytes = fs::read(path).map_err(|source| StoreError::File {
        path: path.to_owned(),
        source,
    })?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let text =
        str::from_utf8(bytes).map_err(|error| StoreError::WrongType(utf8_error(bytes, error)))?;
    Ok(Json::parse(text)?)
}
