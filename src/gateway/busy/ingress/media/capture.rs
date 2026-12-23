//! Takes a copy of the files of a message, and checks a copy before a turn uses it.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::{Value, json};

use super::{
    file_error,
    files::{self, Kept},
    invalid,
    lease::{name_of, touch},
    own, path_of, root_of, with_files,
};
use crate::gateway::{
    busy::{NONE, Step},
    commands::step::refusal,
    files::resolve,
    python::number,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Items},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_media:native_inputs_store",
        |call| async {
            let folder = "gateway.platforms.base:get_document_cache_dir";
            let folder: HermesPath = Live::name(call, folder).call("", ()).await?;
            Ok(HermesPath {
                path: folder.path.join("native-inputs"),
            })
        }
    ),
    flow!(
        "gateway.session_ingress_media:native_inputs_root",
        |call| async {
            let store = "gateway.session_ingress_media:native_inputs_store";
            let store: HermesPath = Live::name(call, store).call("", ()).await?;
            let path = with_files(move || resolve(&store.path)).await?;
            Ok(HermesPath { path })
        }
    ),
    flow!(
        "gateway.session_ingress_media:_sha256",
        |call, path: HermesPath| async {
            let sum = with_files(move || files::sha256(&path.path)).await?;
            sum.map_err(|error| file_error(&error))
        }
    ),
    flow!(
        "gateway.session_ingress_media:capture_native_media",
        |call| async {
            let near = Live::argument(call, "paths");
            let paths: Vec<Value> = near.function("builtins:list", [&near]).await?;
            capture(
                &near,
                paths.iter().map(|path| path_of(&name_of(path))).collect(),
            )
            .await
        }
    )
    .keeps(&["paths"]),
    flow!(
        "gateway.session_ingress_media:_capture_file",
        |call, path: HermesPath, limit: u64, total: u64| async {
            let kept = Live::argument(call, "references");
            let staged = Live::argument(call, "staged");
            capture_file(&kept, &staged, path.path, limit, total).await
        }
    )
    .keeps(&["references", "staged"]),
    flow!(
        "gateway.session_ingress_media:validate_media_batch_size",
        |call| async {
            let sizes = Live::argument(call, "sizes");
            let total: i64 = sizes.function("builtins:sum", [&sizes]).await?;
            let most = limit(&sizes).await?;
            if most > 0 && u64::try_from(total).is_ok_and(|total| total > most) {
                return Err(invalid());
            }
            Ok(())
        }
    )
    .keeps(&["sizes"]),
    flow!(
        "gateway.session_ingress_media:restore_native_media",
        |call, references: Value| async {
            // A check that fails always gives the same refusal, also for a list with a wrong form.
            let Ok(list) = serde_json::from_value::<Option<Items<Value>>>(references) else {
                return Err(refusal("storage_unavailable"));
            };
            let list = list.map_or_default(|list| list.0);
            if list.is_empty() {
                return Ok(Vec::new());
            }
            let root = root_of(&Live::argument(call, "references")).await?;
            let checked = with_files(move || {
                let check =
                    |item| files::check(&serde_json::from_value::<Kept>(item).ok()?, &root).ok();
                list.into_iter().map(check).collect::<Option<Vec<_>>>()
            });
            checked.await?.ok_or_else(|| refusal("storage_unavailable"))
        }
    ),
];

/// The most bytes that come in with one message. 0 is no limit.
async fn limit(near: &Live<'_>) -> Step<u64> {
    let most: Value = near
        .function("gateway.platforms.base:get_inbound_media_max_bytes", ())
        .await?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the setting is a whole number"
    )]
    let most = number(&most).unwrap_or_default().max(0.0) as u64;
    Ok(most)
}

/// The folder in the store must be a folder, and not a link to another place.
fn is_real(folder: Option<&Path>) -> bool {
    folder.is_some_and(|folder| resolve(folder) == folder)
}

fn is_there(path: &Path) -> bool {
    path.exists() || path.is_symlink()
}

/// Copies one file next to its last place. The queue gets it only when all files of the message are good.
async fn capture_file(
    kept: &Live<'_>,
    staged: &Live<'_>,
    path: PathBuf,
    limit: u64,
    total: u64,
) -> Step<()> {
    let name = path.file_name().unwrap_or_default().to_owned();
    let source = with_files(move || files::open(&path)).await?;
    let source = source.map_err(|_| invalid())?;
    let root = root_of(kept).await?;
    let is_real_root = {
        let root = root.clone();
        with_files(move || is_real(Some(&root))).await?
    };
    if !is_real_root {
        return Err(invalid());
    }
    let store: HermesPath = own(kept, "native_inputs_store").call("", ()).await?;
    let named = json!({"mode": 0o700, "parents": true, "exist_ok": true});
    own(kept, "make_user_dir")
        .call_named::<Value>("", [store], named)
        .await?;
    let folder = root.clone();
    let made = with_files(move || files::new_file(&folder)).await?;
    let (file, temporary) = made.map_err(|error| file_error(&error))?;
    staged
        .call::<()>("append", [HermesPath { path: temporary }])
        .await?;
    let most = (limit > 0).then(|| limit.saturating_sub(total));
    let copied = with_files(move || files::copy(source, file, most)).await?;
    let (sha256, size) = copied.map_err(|error| match file_error(&error) {
        error if error.is("builtins:ValueError") => invalid(),
        error => error,
    })?;
    let target = root.join(&sha256).join(name);
    let path = target.to_string_lossy().into_owned();
    let (is_good, is_old) =
        with_files(move || (is_real(target.parent()), is_there(&target))).await?;
    if !is_good {
        return Err(invalid());
    }
    let file = Kept { path, sha256, size };
    if is_old {
        own(kept, "restore_native_media")
            .call::<Value>("", [[&file]])
            .await?;
    }
    kept.call("append", [file]).await
}

/// Copies the files of a message into the store. The answer is the list that the row of the queue keeps.
pub(super) async fn capture(near: &Live<'_>, paths: Vec<PathBuf>) -> Step<Vec<Value>> {
    let limit = limit(near).await?;
    let list = near.other("builtins:list");
    let (kept, staged) = (list.part_of("", NONE).await?, list.part_of("", NONE).await?);
    let work = async {
        let mut total = 0;
        for path in paths {
            // The limit is for all files of the message together.
            let path = HermesPath { path };
            let args = (path, limit, total, &kept, &staged);
            own(near, "_capture_file").call::<Value>("", args).await?;
            let files: Vec<Kept> = kept.field("").await?;
            total = files.iter().map(|file| file.size).sum();
        }
        let files: Vec<Kept> = kept.field("").await?;
        let copies: Vec<HermesPath> = staged.field("").await?;
        for (copy, file) in copies.into_iter().zip(&files) {
            publish(near, copy.path, file).await?;
        }
        Ok(files.into_iter().map(|file| json!(file)).collect())
    };
    let done: Step<Vec<Value>> = work.await;
    let copies: Vec<HermesPath> = staged.field("").await?;
    with_files(move || {
        for copy in copies {
            // After a good end the copy has its new name already.
            fs::remove_file(copy.path).ok();
        }
    })
    .await?;
    done
}

/// Gives a copy its last name. A file with the same bytes and the same name stays.
async fn publish(near: &Live<'_>, copy: PathBuf, file: &Kept) -> Step<()> {
    let target = PathBuf::from(&file.path);
    let folder = target.parent().unwrap_or(&target).to_path_buf();
    let is_good = {
        let folder = folder.clone();
        with_files(move || is_real(Some(&folder))).await?
    };
    if !is_good {
        return Err(invalid());
    }
    let HermesPath { path: store } = own(near, "native_inputs_store").call("", ()).await?;
    let path = store.join(folder.file_name().unwrap_or_default());
    let named = json!({"mode": 0o700, "exist_ok": true});
    own(near, "make_user_dir")
        .call_named::<Value>("", [HermesPath { path }], named)
        .await?;
    let work = async {
        if let Some(scope) = own(near, "_lease_scope").make("get", ()).await? {
            scope.call::<()>("append", [&file.path]).await?;
            let leases = own(near, "_leases");
            let count: i64 = leases.call("__getitem__", [&file.path]).await?;
            leases.put("", &file.path, count + 1).await?;
        }
        touch(near, &file.path).await?;
        let there = target.clone();
        if !with_files(move || is_there(&there)).await? {
            let moved = with_files(move || fs::rename(copy, target)).await?;
            return moved.map_err(|error| file_error(&error));
        }
        own(near, "restore_native_media")
            .call::<Value>("", [[file]])
            .await?;
        // The age of the file starts again.
        let set = with_files(move || fs::File::open(target)?.set_modified(SystemTime::now()));
        set.await?.map_err(|error| file_error(&error))
    };
    own(near, "_lease_lock").hold("", work).await?;
    // A test of Hermes looks at a disk that fails here.
    let sync = own(near, "fsync_directory");
    for path in folder.ancestors().take(5) {
        let path = path.to_path_buf();
        sync.call::<Value>("", [HermesPath { path }]).await?;
    }
    Ok(())
}
