//! The files of a task that is done go to the chat.

use std::path::Path;

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::made,
    rules::{
        live::Live,
        values::{Object, Tuple, is_true, members},
    },
    turn::tools::attributes,
};

const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
const FILMS: [&str; 6] = ["mp4", "mov", "avi", "mkv", "webm", "3gp"];

/// The task names its files. Its summary and its result can name more of them. A missing file is no error.
pub(super) async fn send(
    app: &Live<'_>,
    chat: &Value,
    payload: &Value,
    task: Option<Live<'_>>,
) -> Done<()> {
    let payload = Dictionary::or_empty(Some(payload));
    let artifacts = payload.value("artifacts");
    let artifacts = members(&artifacts).into_iter().flatten();
    let texts = artifacts.filter_map(|item| item.as_str().map(str::to_owned));
    let mut paths: Vec<String> = texts.collect();
    let mut named = Vec::new();
    if let Some(summary) = payload
        .some("summary")
        .filter(|summary| summary.is_string())
    {
        named.extend(files_in(app, summary.clone()).await?);
    }
    if let Some(task) = task {
        let [result] = attributes(&task, ["result"]).await?;
        if is_true(&result) {
            named.extend(files_in(app, made("builtins:str", &[result])).await?);
        }
    }
    // The task keeps a copy of each file. The text can name the first one, and it must not go out two times.
    let copies: Vec<_> = paths.iter().map(|path| name_of(path).to_owned()).collect();
    named.retain(|path| !copies.iter().any(|copy| copy == name_of(path)));
    paths.extend(named);
    let mut found: Vec<String> = Vec::new();
    for path in paths.iter().filter(|path| !path.is_empty()) {
        let path: String = app.function("os.path:expanduser", [path]).await?;
        if !path.is_empty()
            && !found.contains(&path)
            && app.function("os.path:isfile", [&path]).await?
        {
            found.push(path);
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let may = "gateway.platforms.base:BasePlatformAdapter.filter_local_delivery_paths";
    let found: Vec<String> = app.function(may, [found]).await?;
    let (pictures, others): (Vec<_>, Vec<_>) =
        found.into_iter().partition(|path| has_end(path, &PICTURES));
    let metadata = Object::argument("metadata");
    if !pictures.is_empty() {
        let mut rows = Vec::new();
        for path in &pictures {
            let path: String = app.function("urllib.parse:quote", [path]).await?;
            rows.push(Tuple {
                items: (format!("file://{path}"), ""),
            });
        }
        let named = json!({"chat_id": chat, "images": rows, "metadata": metadata});
        let sent = app.make_named("send_multiple_images", (), named).await;
        if let Err(error) = except(sent)? {
            let text = error.text();
            tracing::warn!("kanban notifier: image batch upload failed: {text}");
        }
    }
    for path in others {
        let (method, field) = if has_end(&path, &FILMS) {
            ("send_video", "video_path")
        } else {
            ("send_document", "file_path")
        };
        let named = json!({"chat_id": chat, field: path, "metadata": metadata});
        if let Err(error) = except(app.make_named(method, (), named).await)? {
            let text = error.text();
            tracing::warn!("kanban notifier: artifact upload ({path}) failed: {text}");
        }
    }
    Ok(())
}

/// The files that a text names.
async fn files_in(app: &Live<'_>, text: Value) -> Done<Vec<String>> {
    let found = app.part_of("extract_local_files", [text]).await?;
    found.value(0).await
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn has_end(path: &str, ends: &[&str]) -> bool {
    let end = Path::new(path).extension().and_then(|end| end.to_str());
    end.is_some_and(|end| ends.contains(&end.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::{FILMS, PICTURES, has_end, name_of};

    #[test]
    fn the_end_of_a_name_says_what_a_file_is() {
        assert!(has_end("/tmp/A.PNG", &PICTURES));
        assert!(has_end("/tmp/a.b.mp4", &FILMS));
        assert!(!has_end("/tmp/png", &PICTURES));
        assert!(!has_end("/tmp/.png", &PICTURES));
        assert_eq!(name_of("/tmp/a.png"), "a.png");
    }
}
