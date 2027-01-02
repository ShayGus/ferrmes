//! The files of a chat that somebody deleted.
//!
//! Hermes: `after_sessions_removed` in `session_retention.py` and `SessionArtifacts` in `persistence/core/artifacts.py`
//! (MIT, see test-kit/HERMES-LICENSE).

use std::{collections::HashSet, fs, io, path::Path};

use ferrmes_storage::{LeftFile, MediaRef, archives_in};
use ferrmes_tools::json_fmt::json_to_value;
use tokio::task::spawn_blocking;
use tracing::warn;

use crate::gateway::{Gateway, chat_apps::release_unheld_media, storage::StorageError};

const SPILLOVER: &str = "cache/spillover";
const PRUNED: &str = "cache/pruned";

/// Removes what only the deleted chats needed. The notes in `state.db` can name files of earlier deletes too. An error
/// is one for the log.
pub(super) async fn after_removal(gateway: &Gateway, chats: &[String]) -> Result<(), String> {
    let collected = async {
        remove_archives(gateway).await?;
        remove_media(gateway).await
    }
    .await;
    if !chats.is_empty() {
        let folder = gateway.home.path().join("sessions");
        let ids: HashSet<String> = chats.iter().cloned().collect();
        match spawn_blocking(move || remove_transcripts(&folder, &ids)).await {
            Ok(removed) => removed.map_err(|problem| problem.to_string())?,
            Err(problem) => warn!("The files of a deleted chat stay: {problem}"),
        }
        for chat in chats {
            gateway.remove_session(&chat.clone().into());
        }
    }
    collected.map_err(|problem| problem.log_message())
}

/// Removes the long outputs that no message names any more (`collect_retired_spillover`).
async fn remove_archives(gateway: &Gateway) -> Result<(), StorageError> {
    let left = gateway.storage.read(|db| {
        let files = db.left_archives()?;
        if files.is_empty() {
            return Ok(None);
        }
        let mut named = HashSet::new();
        // Without this answer, each file can be a file that somebody needs.
        let is_known = db.each_text_with_archive(|text| named.extend(archives_in(text)));
        Ok(is_known.is_ok().then_some((files, named)))
    });
    let Some((files, named)) = left.await? else {
        return Ok(());
    };
    let home = gateway.home.path().to_owned();
    let done = spawn_blocking(move || {
        let is_done = |file: &LeftFile| {
            let name = file
                .value
                .to_text()
                .and_then(|name| name.into_string().ok());
            let Some(name) = name else { return false };
            let name = if name.starts_with(&format!("{PRUNED}/")) {
                name
            } else {
                format!("{SPILLOVER}/{name}")
            };
            named.contains(&name) || is_gone(fs::remove_file(home.join(name)))
        };
        files.into_iter().filter(is_done).collect::<Vec<_>>()
    });
    forget(gateway, done.await?).await
}

/// Removes the files that came with requests and that nobody needs any more (`collect_retired_media`).
async fn remove_media(gateway: &Gateway) -> Result<(), StorageError> {
    let files = gateway
        .storage
        .read(ferrmes_storage::Reader::left_media)
        .await?;
    let media: Vec<_> = files.iter().filter_map(media_of).collect();
    if files.is_empty() {
        return Ok(());
    }
    release_unheld_media(gateway, &media, true).await;
    let gone = spawn_blocking(move || {
        let is_gone =
            |file: &LeftFile| media_of(file).is_some_and(|m| !Path::new(&m.path).exists());
        files.into_iter().filter(is_gone).collect::<Vec<_>>()
    });
    forget(gateway, gone.await?).await
}

fn media_of(file: &LeftFile) -> Option<MediaRef> {
    let file = json_to_value(&file.value);
    Some(MediaRef {
        path: file["path"].as_str()?.to_owned(),
        sha256: file["sha256"].as_str()?.to_owned(),
        size: file["size"].as_u64()?,
    })
}

async fn forget(gateway: &Gateway, files: Vec<LeftFile>) -> Result<(), StorageError> {
    if files.is_empty() {
        return Ok(());
    }
    let forget = gateway
        .storage
        .write(move |db| db.forget_left_files(&files));
    forget.await
}

fn is_gone(removed: io::Result<()>) -> bool {
    removed.map_or_else(
        |problem| problem.kind() == io::ErrorKind::NotFound,
        |()| true,
    )
}

/// Removes the texts that older versions of Hermes wrote beside `state.db`, because they can have secrets.
/// The only error is a name of a chat that no file can have.
fn remove_transcripts(folder: &Path, chats: &HashSet<String>) -> io::Result<()> {
    let mut files = Vec::new();
    for chat in chats {
        let names = [
            format!("{chat}.json"),
            format!("{chat}.jsonl"),
            format!("session_{chat}.json"),
        ];
        files.extend(names.map(|name| folder.join(name)));
    }
    let listed = fs::read_dir(folder).into_iter().flatten().flatten();
    files.extend(
        listed
            .filter(|file| {
                file.file_name()
                    .to_str()
                    .is_some_and(|name| is_dump_of(name, chats))
            })
            .map(|file| file.path()),
    );
    for file in files {
        // A file that does not go away must not stop the delete.
        match fs::remove_file(file) {
            Err(problem) if problem.kind() == io::ErrorKind::InvalidInput => return Err(problem),
            _ => {}
        }
    }
    Ok(())
}

/// `request_dump_<chat>_<time>.json`. The name of a chat can have `_` too.
fn is_dump_of(name: &str, chats: &HashSet<String>) -> bool {
    let body = name.strip_prefix("request_dump_");
    let body = body.and_then(|body| body.strip_suffix(".json"));
    body.is_some_and(|body| {
        body.match_indices('_')
            .any(|(end, _)| chats.contains(&body[..end]))
    })
}
