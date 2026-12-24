//! What Hermes reads when it loads the bot: its entry in the list of chat apps, and the programs for sound.

use std::path::Path;

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, tasks::log};
use crate::{
    commands::{
        function,
        step::{Step, except, is_a},
    },
    python::strip,
    rules::{Rule, live::Live, macros::for_python, values::Object},
};

const FOLDER: &str = "plugins.platforms.discord";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:check_discord_requirements",
        |call| {
            let is_there = Live::name(&call, &format!("{HERE}DISCORD_AVAILABLE"));
            async {
                // The Python package can come while the program runs. Then Python has to load it.
                if is_there.is_true().await? {
                    Ok(true)
                } else {
                    Err(for_python())
                }
            }
            .await
        }
    ),
    function!("plugins.platforms.discord.adapter:register", |call| {
        list(&Live::argument(&call, "ctx")).await
    }),
    function!(
        "plugins.platforms.discord.adapter:_voice_mixer_module",
        |call| {
            // The folder of the bot can be in the path of Python.
            let load = Live::name(&call, "importlib:import_module");
            async {
                let find = async {
                    let own = load.part_of("", ["voice_mixer"]).await?;
                    // Without the Python gateway, a missing module shows only when a part of it is needed.
                    own.part("VoiceMixer").await?;
                    Step::Ok(own)
                };
                let module = match find.await {
                    Err(error) if is_a(&load, &error, &["builtins:ImportError"]).await? => {
                        let name = format!("{FOLDER}.voice_mixer");
                        load.part_of("", [name]).await?
                    }
                    module => module?,
                };
                Step::Ok(json!(module))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_opus:load_opus_codec",
        |call| load_opus(&Live::name(&call, "importlib:import_module")).await
    ),
    function!(
        "plugins.platforms.discord.ffmpeg_utils:_shared_find_ffmpeg",
        |call| {
            let find = "speech.transcription.audio:_find_ffmpeg_binary";
            let find = Live::name(&call, find);
            async { find.call::<Option<String>>("", ()).await }.await
        }
    ),
    function!(
        "plugins.platforms.discord.ffmpeg_utils:resolve_ffmpeg_executable",
        |call| ffmpeg(&Live::name(&call, "os:getenv")).await
    ),
];

/// Puts Discord into the list of the chat apps.
async fn list(plugins: &Live<'_>) -> Step<()> {
    let mut named = serde_json::Map::new();
    for more in [
        "send_targets:SEND_ENTRY_KWARGS",
        "dashboard_card:DASHBOARD_CARD",
        "gateway_env:AUTHZ",
    ] {
        let more = plugins.other(&format!("{FOLDER}.{more}"));
        let names: Vec<String> = plugins.function("builtins:list", [&more]).await?;
        for name in names {
            named.insert(
                name.clone(),
                json!(more.part_of("__getitem__", [&name]).await?),
            );
        }
    }
    let here = |name: &str| json!(Object::name(&format!("{HERE}{name}")));
    let other = |name: &str| json!(Object::name(&format!("{FOLDER}.{name}")));
    let rows = json!({
        "name": "discord",
        "label": "Discord",
        "adapter_factory": here("DiscordAdapter"),
        "check_fn": here("discord_deps_present"),
        "ensure_deps_fn": here("check_discord_requirements"),
        "is_connected": here("_is_connected"),
        "required_env": ["DISCORD_BOT_TOKEN"],
        "install_hint": "Run `hermes setup` to install Discord support.",
        "setup_fn": other("onboarding:interactive_setup"),
        "apply_yaml_config_fn": here("_apply_yaml_config"),
        "cron_deliver_env_var": "DISCORD_HOME_CHANNEL",
        "standalone_sender_fn": here("_standalone_send"),
        "max_message_length": 2000,
        "emoji": "🎮",
        "allow_update_command": true,
        "platform_hint": other("adapter_hint:PLATFORM_HINT"),
        "display_tier": "high",
        "display_overrides": {"reasoning_style": "subtext"},
        "env_overrides": other("gateway_env:ENV_OVERRIDES"),
        "env_enable_credentials": other("gateway_env:ENV_ENABLE_CREDENTIALS"),
    });
    if let Value::Object(rows) = rows {
        named.extend(rows);
    }
    plugins
        .call_named::<IgnoredAny>("register_platform", (), named.into())
        .await
        .map(drop)
}

/// Looks for the library that plays sound, one time for each program. The Rust client has it in itself.
async fn load_opus(any: &Live<'_>) -> Step<()> {
    let own = |name: &str| any.other(&format!("{FOLDER}.adapter_opus:{name}"));
    let is_loaded = async || {
        let loaded = any.other("discord:opus.is_loaded");
        let loaded = loaded.part_of("", ()).await?;
        loaded.is_true().await
    };
    let work = async {
        if own("_probed").is_true().await? || is_loaded().await? {
            return Ok(());
        }
        let module = any.other("importlib:import_module");
        let module = module
            .part_of("", [format!("{FOLDER}.adapter_opus")])
            .await?;
        module.set("_probed", true).await?;
        for path in opus_files(any).await? {
            let load = any.other("discord:opus.load_opus");
            match except(load.call::<IgnoredAny>("", [&path]).await)? {
                Ok(_) if is_loaded().await? => break,
                Ok(_) => {}
                Err(error) => {
                    let text = format!("Opus codec found at {path} but failed to load");
                    log(any, "warning", &text, &error).await?;
                }
            }
        }
        if !is_loaded().await? {
            tracing::warn!("Opus codec not found — voice channel playback disabled");
        }
        Step::Ok(())
    };
    own("_probe_lock").hold("", work).await
}

/// The places where the library can be. `find_library` does not see the ones of Homebrew on a Mac.
async fn opus_files(any: &Live<'_>) -> Step<Vec<String>> {
    let mut files = Vec::new();
    if cfg!(windows) {
        let module = any.other("discord:opus.__file__");
        let module: Option<String> = module.field("").await?;
        let size = if cfg!(target_pointer_width = "64") {
            "x64"
        } else {
            "x86"
        };
        let file = module.as_deref().map(Path::new).and_then(Path::parent);
        let file = file.map(|folder| folder.join("bin").join(format!("libopus-0.{size}.dll")));
        files.extend(
            file.filter(|file| file.is_file())
                .map(|file| file.to_string_lossy().into_owned()),
        );
    }
    let found: Option<String> = any.function("ctypes.util:find_library", ["opus"]).await?;
    if let Some(found) = found {
        files.push(found);
    } else if cfg!(target_os = "macos") {
        let known = [
            "/opt/homebrew/lib/libopus.dylib",
            "/usr/local/lib/libopus.dylib",
        ];
        let known = known.into_iter().find(|file| Path::new(file).is_file());
        files.extend(known.map(str::to_owned));
    }
    Ok(files)
}

/// The program that changes one kind of sound into another. `FFMPEG_PATH` wins.
async fn ffmpeg(any: &Live<'_>) -> Step<String> {
    let set: Option<String> = any.function("os:getenv", ["FFMPEG_PATH"]).await?;
    if let Some(set) = set.as_deref().map(strip).filter(|set| !set.is_empty()) {
        let path: String = any.function("os.path:expanduser", [set]).await?;
        return any.function("os.path:expandvars", [path]).await;
    }
    let find = format!("{FOLDER}.ffmpeg_utils:_shared_find_ffmpeg");
    let found: Option<String> = any.function(&find, ()).await?;
    if let Some(found) = found.filter(|found| !found.is_empty()) {
        return Ok(found);
    }
    let local: Option<String> = any.function("os:getenv", ["LOCALAPPDATA"]).await?;
    let local = local.filter(|local| !local.is_empty());
    let found = local.and_then(|local| of_winget(Path::new(&local)));
    Ok(found.unwrap_or_else(|| "ffmpeg".to_owned()))
}

/// The newest program that `winget` of Windows installed.
fn of_winget(local: &Path) -> Option<String> {
    let folder = local.join("Microsoft/WinGet/Packages");
    let inside = |folder: &Path| {
        let entries = folder.read_dir().into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    let is_ours = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("Gyan.FFmpeg_")
    };
    let packages = inside(&folder).into_iter().filter(|path| is_ours(path));
    let versions = packages.flat_map(|package| inside(&package));
    let programs = versions.map(|version| version.join("bin/ffmpeg.exe"));
    let newest = programs.filter(|program| program.is_file()).max()?;
    Some(newest.to_string_lossy().into_owned())
}
