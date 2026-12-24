//! The files and the folders of a home, and how Hermes makes a new home. It is `hermes_cli.home_layout` and
//! `hermes_cli.config_home`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::backend::manager_of;
use crate::{
    files::is_deleted,
    helpers::{
        folders::{close, failed, given_folder, is_shared, living, make},
        homes::{active, has_identity, key, name_of, note_of, root_for},
        paths::{real, sent, text},
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Tuple},
    },
    step::{Step, new},
};

macro_rules! layout {
    ($name:literal) => {
        concat!("hermes_cli.home_layout:", $name)
    };
}

/// A path that is always at the same place in the home.
macro_rules! place {
    ($name:literal, $path:literal) => {
        flow!(
            concat!("hermes_cli.home_layout:HomeLayout.", $name),
            |call| async {
                let home = home_of(&Live::argument(call, "self")).await?;
                Ok::<_, HermesError>(sent(home.join($path)))
            }
        )
    };
}

/// A folder that older versions of Hermes had at another place.
macro_rules! folder {
    ($name:literal, $key:literal) => {
        flow!(
            concat!("hermes_cli.home_layout:HomeLayout.", $name),
            |call| async { folder_for(&Live::argument(call, "self"), $key).await }
        )
        .alone()
    };
}

pub(super) const RULES: &[Rule] =
    &[
        flow!(layout!("HomeLayout.__post_init__"), |call| async {
            let me = Live::argument(call, "self");
            for name in ["home", "_explicit_root"] {
                let given: Value = me.field(name).await?;
                if let Some(path) = given.as_str() {
                    let set = me.other("builtins:object.__setattr__");
                    set.call::<Value>("", (&me, name, sent(path.into())))
                        .await?;
                }
            }
            Ok::<_, HermesError>(())
        }),
        flow!(layout!("HomeLayout.active"), |call| async {
            let class = Live::argument(call, "cls");
            let home = active(&class).await?;
            class.make("", [sent(home)]).await
        })
        .alone(),
        flow!(
            layout!("HomeLayout.root"),
            |call, home: Option<AnyPath>| async move {
                let class = Live::argument(call, "cls");
                let root = root_for(&class, home.map(|home| text(&home.0))).await?;
                class
                    .make_named(
                        "",
                        [sent(root.clone())],
                        json!({"_explicit_root": sent(root)}),
                    )
                    .await
            }
        )
        .alone(),
        flow!(
            layout!("HomeLayout.for_home"),
            |call, home: AnyPath| async move {
                Live::argument(call, "cls").make("", [sent(home.0)]).await
            }
        ),
        flow!(layout!("HomeLayout.for_profile"), |call,
                                                  name: String,
                                                  root: Option<
            AnyPath,
        >| async move {
            let class = Live::argument(call, "cls");
            let home: HermesPath = class
                .function("hermes_cli.profiles:get_profile_dir", [&name])
                .await?;
            let Some(AnyPath(root)) = root else {
                return class.make("", [home]).await;
            };
            let name: String = class
                .function("hermes_cli.profiles:normalize_profile_name", [&name])
                .await?;
            let target = if name == "default" {
                root.clone()
            } else {
                root.join("profiles")
                    .join(home.path.file_name().unwrap_or_default())
            };
            class
                .make_named("", [sent(target)], json!({"_explicit_root": sent(root)}))
                .await
        }),
        flow!(layout!("HomeLayout.home_key"), |call| async {
            let me = Live::argument(call, "self");
            key(&me, &home_of(&me).await?).await
        })
        .alone(),
        flow!(layout!("HomeLayout.root_home"), |call| async {
            root_of(&Live::argument(call, "self")).await.map(sent)
        })
        .alone(),
        flow!(layout!("HomeLayout.profile_name"), |call| async {
            profile(&Live::argument(call, "self")).await
        })
        .alone(),
        flow!(layout!("HomeLayout.is_named_profile"), |call| async {
            let name = profile(&Live::argument(call, "self")).await?;
            Ok::<_, HermesError>(name.is_some_and(|name| name != "default"))
        })
        .alone(),
        flow!(layout!("HomeLayout.tombstone_file"), |call| async {
            let home = home_of(&Live::argument(call, "self")).await?;
            Ok::<_, HermesError>(sent(note_of(&home)))
        })
        .alone(),
        place!("config_file", "config.yaml"),
        place!("env_file", ".env"),
        place!("op_env_file", ".op.env"),
        place!("auth_file", "auth.json"),
        place!("soul_file", "SOUL.md"),
        flow!(layout!("HomeLayout.proxy_token_file"), |call| async {
            let me = Live::argument(call, "self");
            let name: String = me.other(layout!("PROXY_TOKEN_FILE")).field("").await?;
            Ok::<_, HermesError>(sent(home_of(&me).await?.join(name)))
        }),
        place!("backups_dir", "backups"),
        place!("config_backups_dir", "backups/config"),
        place!("vault_dir", "vault"),
        place!("mcp_tokens_dir", "mcp-tokens"),
        folder!("pairing_dir", "pairing"),
        folder!("whatsapp_session_dir", "whatsapp_session"),
        folder!("matrix_store_dir", "matrix_store"),
        place!("state_db", "state.db"),
        place!("sessions_dir", "sessions"),
        place!("memories_dir", "memories"),
        place!("skills_dir", "skills"),
        place!("plugins_dir", "plugins"),
        place!("skins_dir", "skins"),
        place!("hooks_dir", "hooks"),
        place!("cron_dir", "cron"),
        place!("webapp_dir", "webapp"),
        place!("browser_profile_dir", "browser-profile"),
        place!("sticker_cache_file", "sticker_cache.json"),
        place!("cache_dir", "cache"),
        flow!(
            layout!("HomeLayout.scratch_dir"),
            |call, prune: bool| async move {
                let me = Live::argument(call, "self");
                let home = home_of(&me).await?;
                if prune {
                    let make = me.other("hermes_constants:get_scratch_dir");
                    return make
                        .call_named("", [sent(home)], json!({"prune": true}))
                        .await;
                }
                Ok::<_, HermesError>(sent(home.join("cache/scratch")))
            }
        ),
        flow!(
            layout!("HomeLayout.dir_for"),
            |call, key: String| async move { folder_for(&Live::argument(call, "self"), &key).await }
        )
        .alone(),
        flow!(layout!("HomeLayout.media_cache_dirs"), |call| async {
            let me = Live::argument(call, "self");
            let mut items = Vec::new();
            for key in ["images", "audio", "videos", "documents", "screenshots"] {
                items.push(folder_for(&me, key).await?);
            }
            Ok::<_, HermesError>(Tuple { items })
        })
        .alone(),
        folder!("image_cache_dir", "images"),
        folder!("audio_cache_dir", "audio"),
        folder!("video_cache_dir", "videos"),
        folder!("document_cache_dir", "documents"),
        folder!("screenshot_cache_dir", "screenshots"),
        folder!("web_cache_dir", "web"),
        folder!("exec_cache_dir", "exec"),
        folder!("delegation_cache_dir", "delegation"),
        place!("logs_dir", "logs"),
        place!("curator_logs_dir", "logs/curator"),
        place!("runtime_dir", "runtime"),
        place!("connector_downloads_dir", "downloads/connectors"),
        flow!(layout!("HomeLayout.profiles_dir"), |call| async {
            let root = root_of(&Live::argument(call, "self")).await?;
            Ok::<_, HermesError>(sent(root.join("profiles")))
        })
        .alone(),
        flow!(layout!("HomeLayout.profile_state"), |call| async {
            let me = Live::argument(call, "self");
            let home = home_of(&me).await?;
            let is_named = profile(&me).await?.is_some_and(|name| name != "default");
            let state = match (home.is_dir(), is_named && is_deleted(&home)) {
                (true, false) if is_named && !has_identity(&home) => "shell",
                (true, false) => "live",
                (false, true) => "retired",
                (false, false) => "absent",
                (true, true) => {
                    let find = me.other("hermes_constants:named_profile_delete_incomplete");
                    if find.call("", [sent(home)]).await? {
                        "delete_incomplete"
                    } else {
                        "retired_shell"
                    }
                }
            };
            Ok::<_, HermesError>(new(layout!("ProfileState"), [state], json!({})))
        })
        .alone(),
        flow!(layout!("HomeLayout.initialize"), |call| async {
            let me = Live::argument(call, "self");
            let home = home_of(&me).await?;
            initialize(&me, &home, Live::optional(call, "ensured").as_ref()).await
        })
        .alone(),
        flow!(
            "hermes_cli.config_home:initialize_home",
            |call,
             home: AnyPath,
             subdirs: Tuple<Vec<String>>,
             managed_subdirs: Tuple<Vec<String>>| async move {
                let ensured = Live::argument(call, "ensured");
                build(&ensured, &home.0, &subdirs.items, &managed_subdirs.items).await?;
                note(&ensured, &home.0).await
            }
        )
        .alone(),
        flow!(
            "hermes_cli.config_home:_directory_links",
            |call, path: AnyPath| async move {
                Ok::<_, HermesError>(links(&path.0).into_iter().map(sent).collect::<Vec<_>>())
            }
        ),
        flow!(
            "hermes_cli.config_home:_ensure_directory",
            |call, path: AnyPath, create: bool, secure: bool, home: AnyPath| async move {
                let near = Live::name(call, "hermes_cli.config_home:_directory_links");
                folder(&near, &path.0, create, secure, &home.0).await
            }
        )
        .alone(),
        flow!("hermes_cli.config_home:config_load_issue", |call| async {
            let error = Live::argument(call, "exc");
            let kinds = [NO_HOME, "builtins:OSError"];
            let args = if error.is_one_of(&kinds).await? {
                let text: String = error.function("builtins:str", [&error]).await?;
                json!([
                    "error",
                    format!("Hermes storage is unavailable: {text}"),
                    "Check the reported path, link target, mount and permissions; keep config.yaml unchanged."
                ])
            } else {
                json!([
                    "error",
                    "Could not load config.yaml",
                    "Run 'hermes setup' to create a valid config"
                ])
            };
            Ok::<_, HermesError>(new("hermes_cli.config_issues:ConfigIssue", args, json!({})))
        }),
        flow!(
            "hermes_cli.config:_ensure_default_soul_md",
            |call, home: AnyPath| async move { soul(&Live::name(call, SOUL), &home.0).await }
        )
        .alone(),
        flow!(
            "hermes_cli.config:_secure_file",
            |call, path: AnyPath| async move { close_file(&Live::name(call, SOUL), &path.0).await }
        )
        .alone(),
    ];

const NO_HOME: &str = "hermes_cli.config_home:HomeInitializationError";
const SOUL: &str = "hermes_cli.config:DEFAULT_SOUL_MD";

const FOLDERS: [&str; 10] = [
    "cron",
    "sessions",
    "logs",
    "logs/curator",
    "memories",
    "pairing",
    "hooks",
    "image_cache",
    "audio_cache",
    "skills",
];

/// The administrator must make these when another program has the files of the home in its hands.
const FOLDERS_OF_MANAGER: [&str; 4] = ["cron", "sessions", "logs", "memories"];

async fn home_of(me: &Live<'_>) -> Step<PathBuf> {
    me.field::<HermesPath>("home").await.map(|home| home.path)
}

async fn root_of(me: &Live<'_>) -> Step<PathBuf> {
    match me.field::<Option<HermesPath>>("_explicit_root").await? {
        Some(root) => Ok(root.path),
        None => root_for(me, Some(text(&home_of(me).await?))).await,
    }
}

async fn profile(me: &Live<'_>) -> Step<Option<String>> {
    let home = home_of(me).await?;
    if let Some(root) = me.field::<Option<HermesPath>>("_explicit_root").await?
        && key(me, &home).await? == key(me, &root.path).await?
    {
        return Ok(Some("default".to_owned()));
    }
    name_of(me, &text(&home)).await
}

async fn folder_for(me: &Live<'_>, key: &str) -> Step<HermesPath> {
    let (now, before) = match key {
        "images" => ("cache/images", "image_cache"),
        "audio" => ("cache/audio", "audio_cache"),
        "videos" => ("cache/videos", "video_cache"),
        "documents" => ("cache/documents", "document_cache"),
        "screenshots" => ("cache/screenshots", "browser_screenshots"),
        "web" => ("cache/web", "web_cache"),
        "exec" => ("cache/exec", "exec_spill"),
        "delegation" => ("cache/delegation", "delegation_cache"),
        "piper_voices" => ("cache/piper-voices", "piper_voices_cache"),
        "pairing" => ("platforms/pairing", "pairing"),
        "whatsapp_session" => ("platforms/whatsapp/session", "whatsapp/session"),
        "whatsapp_cloud_media" => ("platforms/whatsapp_cloud/media", "whatsapp_cloud/media"),
        "matrix_store" => ("platforms/matrix/store", "matrix/store"),
        _ => return Err(HermesError::new("builtins:KeyError", key)),
    };
    Ok(given_folder(&home_of(me).await?, now, before))
}

/// Closes a file for all other users.
pub(crate) async fn close_file(near: &Live<'_>, path: &Path) -> Step<()> {
    use std::os::unix::fs::PermissionsExt;
    if manager_of(near, path).await?.is_none() && !is_shared(near).await? && path.exists() {
        // The rights are a wish: a disk can have none.
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).ok();
    }
    Ok(())
}

/// Makes the folders of the home that are not there. `ensured` has the homes that are ready.
pub(crate) async fn initialize(
    near: &Live<'_>,
    home: &Path,
    ensured: Option<&Live<'_>>,
) -> Step<()> {
    living(near, home).await?;
    if let Some(ensured) = ensured
        && ensured.call("__contains__", [text(home)]).await?
        && home.is_dir()
    {
        return Ok(());
    }
    build(
        near,
        home,
        &FOLDERS.map(str::to_owned),
        &FOLDERS_OF_MANAGER.map(str::to_owned),
    )
    .await?;
    match ensured {
        Some(ensured) => note(ensured, home).await,
        None => Ok(()),
    }
}

async fn note(ensured: &Live<'_>, home: &Path) -> Step<()> {
    let names = Tuple {
        items: (text(home), text(&real(home))),
    };
    ensured.call::<Value>("update", [names]).await.map(drop)
}

async fn build(
    near: &Live<'_>,
    home: &Path,
    folders: &[String],
    of_manager: &[String],
) -> Step<()> {
    let is_managed = super::manager(near).await?.is_some();
    let work = async {
        folder(near, home, !is_managed, !is_managed, home).await?;
        for name in if is_managed { of_manager } else { folders } {
            folder(near, &home.join(name), !is_managed, !is_managed, home).await?;
        }
        if is_managed {
            folder(near, &home.join("logs/curator"), true, false, home).await?;
        }
        match soul(near, home).await {
            Err(error) if super::backend::is_os(near, &error).await? => {
                let line = format!(
                    "Cannot initialize Hermes home {}: {}. Check storage availability and access permissions.",
                    text(home),
                    error.text()
                );
                Err(HermesError::new(NO_HOME, line).because(&error))
            }
            done => done,
        }
    };
    if !is_managed {
        return work.await;
    }
    let umask = near.other("os:umask");
    let old: i64 = umask.call("", [7]).await?;
    let done = work.await;
    umask.call::<i64>("", [old]).await?;
    done
}

/// The parts of the path that lead to another place.
fn links(path: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = path
        .ancestors()
        .filter(|part| part.is_symlink())
        .map(Path::to_owned)
        .collect();
    all.reverse();
    all
}

async fn folder(near: &Live<'_>, path: &Path, create: bool, secure: bool, home: &Path) -> Step<()> {
    let links = links(path);
    let shown = links.iter().map(|link| {
        let target = fs::read_link(link).unwrap_or_default();
        format!("{} -> {}", text(link), text(&target))
    });
    let shown = shown.collect::<Vec<_>>().join("; ");
    let missing = |line: String| HermesError::new("builtins:FileNotFoundError", line);
    let work = async {
        if let Some(link) = links.iter().find(|link| !link.is_dir()) {
            return Err(missing(format!(
                "Directory link is unavailable: {}",
                text(link)
            )));
        }
        if create {
            make(near, path).await?;
        } else if !path.is_dir() {
            return Err(missing(format!(
                "Required directory does not exist: {}",
                text(path)
            )));
        }
        // The user made a link in the home, so the folder behind it has the rights that the user wants.
        if secure && !links.iter().any(|link| link.starts_with(home)) {
            close(near, path, None).await?;
        }
        Ok(())
    };
    match work.await {
        Err(error) if super::backend::is_os(near, &error).await? => {
            let detail = if shown.is_empty() {
                String::new()
            } else {
                format!("Directory links: {shown}. ")
            };
            let line = format!(
                "Cannot initialize Hermes directory {}: {}. {detail}Check the directory/link target, mount availability and access permissions; restore the mount or repair the link before retrying. Hermes has not replaced the link or created its missing target.",
                text(path),
                error.text()
            );
            Err(HermesError::new(NO_HOME, line).because(&error))
        }
        done => done,
    }
}

/// Writes the first `SOUL.md`. The one of a user stays.
async fn soul(near: &Live<'_>, home: &Path) -> Step<()> {
    let path = home.join("SOUL.md");
    if path.exists() {
        let known = fs::read_to_string(&path);
        let Ok(known) = known else { return Ok(()) };
        let known = known.strip_prefix('\u{feff}').unwrap_or(&known);
        let is_old = near.other("hermes_cli.default_soul:is_legacy_template_soul");
        if !is_old.call::<bool>("", [known]).await? {
            return Ok(());
        }
    }
    let content: String = near.other(SOUL).field("").await?;
    if let Err(error) = fs::write(&path, &content) {
        if !path.is_symlink() {
            return Err(failed(&error, &path));
        }
        // The link leads to nothing, so a new file takes its place.
        beside(home, &path, &content).map_err(|error| failed(&error, &path))?;
    }
    close_file(near, &path).await
}

fn beside(home: &Path, path: &Path, content: &str) -> io::Result<()> {
    let file = tempfile::Builder::new()
        .prefix(".SOUL.md.")
        .suffix(".seed")
        .tempfile_in(home)?;
    fs::write(file.path(), content)?;
    file.persist(path)?;
    Ok(())
}
