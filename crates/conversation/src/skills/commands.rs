//! `agent.skill_commands`: each skill has a command, such as `/my-skill`. The commands of a chat depend on the chat
//! app, the profile and the project, and they stay until a folder with skills changes.

use std::sync::LazyLock;

use ferrmes_commands::function;
use regex::Regex;
use serde_json::{Map, Value, json};

use super::folders::Fields;
use crate::{
    loose::to_text,
    python::{first_letters, pattern, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Set, Tuple, is_true},
    },
    step::{Step, except, log_error, new},
};

const MODULE: &str = "agent.skill_commands";
/// How many chats, each with its app, profile and project, keep their commands.
const MOST_KEPT: usize = 64;
/// How many of them the watcher of changes looks at.
const MOST_WATCHED: usize = 32;
/// The tier of the skills of a project.
const PROJECT: u8 = 0;

pub const RULES: &[Rule] = &[
    function!("agent.skill_commands:_skills_off", |call| {
        let near = near(&call);
        async {
            Ok(near
                .function::<bool>("agent.safe_worker_policy:safe_worker_enabled", ())
                .await?
                || !near
                    .function::<bool>("tools.context:host_feature_enabled", ["skills"])
                    .await?)
        }
        .await
    }),
    plain!(
        "agent.skill_commands:slugify_skill_name",
        &[],
        |call, name: String| { slug(&name) }
    ),
    function!(
        "agent.skill_commands:_resolve_skill_commands_platform",
        |call| { app(&near(&call)).await }
    ),
    function!(
        "agent.skill_commands:_resolve_skill_commands_home",
        |call| {
            let home = near(&call)
                .function::<HermesPath>("hermes_constants:get_hermes_home", ())
                .await;
            home.map(|home| home.path.to_string_lossy().into_owned())
        }
    ),
    function!(
        "agent.skill_commands:_resolve_skill_commands_project",
        |call| {
            let root = near(&call)
                .function::<Option<HermesPath>>("agent.skill_utils:find_project_root", ())
                .await;
            root.map(|root| root.map(|root| root.path.to_string_lossy().into_owned()))
        }
    ),
    function!(
        "agent.skill_commands:skill_command_collision_note",
        |call| {
            let name: String = call.get("name")?;
            collision(&near(&call), &name).await
        }
    ),
    function!("agent.skill_commands:_scan_skill_md", |call| {
        let path: HermesPath = call.get("skill_md")?;
        read_skill(&near(&call), &path).await
    }),
    function!("agent.skill_commands:_register_skill_command", |call| {
        let path: HermesPath = call.get("skill_md")?;
        let parsed: Option<Tuple<(Value, Value, Value)>> = call.get("parsed")?;
        match parsed {
            Some(parsed) => add_command(&near(&call), &path, parsed.items).await,
            None => Ok(()),
        }
    }),
    function!("agent.skill_commands:_profile_signature_from", |call| {
        of_profile(&near(&call)).await
    }),
    function!("agent.skill_commands:scan_skill_commands", |call| {
        scan(&near(&call)).await.map(|commands| json!(commands))
    }),
    function!("agent.skill_commands:_publish_scope", |call| {
        publish(&near(&call)).await
    }),
    function!("agent.skill_commands:_recent_watched_scopes", |call| {
        let scopes = watched(&near(&call)).await;
        scopes.map(|scopes| {
            scopes
                .into_iter()
                .map(|items| Tuple { items })
                .collect::<Vec<_>>()
        })
    }),
    function!(
        "agent.skill_commands:published_scope_baseline_differs",
        |call| {
            let (home, project): (Value, Value) = (call.get("home")?, call.get("project")?);
            has_changed(&near(&call), &home, &project).await
        }
    ),
    function!("agent.skill_commands:published_scopes_signature", |call| {
        signature_of_all(&near(&call))
            .await
            .map(|items| Tuple { items })
    }),
    function!("agent.skill_commands:_skill_dirs_signature", |call| {
        signature(&near(&call))
            .await
            .map(|signature| json!(signature))
    }),
    function!("agent.skill_commands:get_skill_commands", |call| {
        commands(&near(&call)).await.map(|commands| json!(commands))
    }),
    function!("agent.skill_commands:published_skill_signature", |call| {
        let near = near(&call);
        let work = own(&near, "_skill_commands_sig_by_key").make("get", [near.given("key")]);
        own(&near, "_publish_lock")
            .hold("", work)
            .await
            .map(|signature| json!(signature))
    }),
    function!(
        "agent.skill_commands:invalidate_plugin_skill_commands",
        |call| {
            let near = near(&call);
            let work = async {
                own(&near, "_plugin_skill_commands_by_home")
                    .call::<()>("clear", ())
                    .await?;
                let count: i64 = own(&near, "_reload_generation").field("").await?;
                own(&near, "__dict__")
                    .put("", "_reload_generation", count + 1)
                    .await
            };
            own(&near, "_publish_lock").hold("", work).await
        }
    ),
    function!("agent.skill_commands:get_plugin_skill_commands", |call| {
        of_plugins(&near(&call))
            .await
            .map(|commands| json!(commands))
    }),
    function!("agent.skill_commands:_scan_plugin_skill_commands", |call| {
        let tag: Value = call.get("tag")?;
        // The list belongs to the plugins, so it can be an object of the Python program.
        async {
            let metadata: Vec<Fields> = Live::argument(&call, "metadata").field("").await?;
            let commands = scan_plugins(&near(&call), &metadata, &tag).await?;
            Step::Ok(json!(commands))
        }
        .await
    }),
    function!(
        "agent.skill_commands:_merge_interactive_skill_commands",
        |call| {
            let files: Fields = call.get("filesystem_commands")?;
            let plugins: Fields = call.get("plugin_commands")?;
            merged(&near(&call), files, plugins).await
        }
    ),
    function!(
        "agent.skill_commands:get_interactive_skill_commands",
        |call| { interactive(&near(&call)).await }
    ),
    plain!(
        "agent.skill_commands:diff_command_snapshots",
        &[],
        |call, before: Fields, after: Fields| { difference(&before, &after) }
    ),
    plain!(
        "agent.skill_commands:command_snapshot",
        &[],
        |call, cmds: Fields| { snapshot(&cmds) }
    ),
    function!("agent.skill_commands:reload_skills", |call| {
        reload(&near(&call)).await
    }),
    function!("agent.skill_commands:resolve_skill_command_key", |call| {
        let command: Value = call.get("command")?;
        let table = if is_true(&call.get("interactive")?) {
            "get_interactive_skill_commands"
        } else {
            "get_skill_commands"
        };
        let near = near(&call);
        async {
            let table = own(&near, table).part_of("", ()).await?;
            own(&near, "resolve_slash_key")
                .call::<Option<String>>("", (command, table))
                .await
        }
        .await
    }),
    function!("agent.skill_commands:resolve_slash_key", |call| {
        let command: Option<String> = call.get("command")?;
        let table = Live::argument(&call, "table");
        let command = command.unwrap_or_default();
        async {
            if command.is_empty() {
                return Ok(None);
            }
            // Telegram has no `-` in a command.
            let small = command.to_lowercase();
            for key in [format!("/{small}"), format!("/{}", small.replace('_', "-"))] {
                if table.call::<bool>("__contains__", [&key]).await? {
                    return Ok(Some(key));
                }
            }
            Ok(None)
        }
        .await
    }),
];

pub fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.skill_commands:logger")
}

/// A name of the module.
pub fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

pub async fn are_off(near: &Live<'_>) -> Step<bool> {
    near.function("agent.skill_commands:_skills_off", ()).await
}

async fn dictionary<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    near.other("builtins:dict").part_of("", ()).await
}

fn slug(name: &str) -> String {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}_-]"));
    static LINES: LazyLock<Regex> = LazyLock::new(|| pattern("-{2,}"));
    let name = name.to_lowercase().replace([' ', '_'], "-");
    LINES
        .replace_all(&OTHER.replace_all(&name, ""), "-")
        .trim_matches('-')
        .to_owned()
}

async fn app(near: &Live<'_>) -> Step<Option<String>> {
    let work = async {
        let app: Option<String> = near
            .function("agent.skill_commands:os.getenv", ["HERMES_PLATFORM"])
            .await?;
        match app.filter(|app| !app.is_empty()) {
            Some(app) => Ok(Some(app)),
            None => {
                near.function(
                    "gateway.session_context:get_session_env",
                    ["HERMES_SESSION_PLATFORM"],
                )
                .await
            }
        }
    };
    let app: Option<String> = except(work.await)?.unwrap_or_default();
    Ok(app.filter(|app| !app.is_empty()))
}

/// The app, the profile and the project.
type Scope = Tuple<(Option<String>, String, Option<String>)>;

async fn scope(near: &Live<'_>) -> Step<Scope> {
    let app = near
        .function("agent.skill_commands:_resolve_skill_commands_platform", ())
        .await?;
    let home = near
        .function("agent.skill_commands:_resolve_skill_commands_home", ())
        .await?;
    let project = near
        .function("agent.skill_commands:_resolve_skill_commands_project", ())
        .await?;
    Ok(Tuple {
        items: (app, home, project),
    })
}

/// The note for a skill whose command is a command of Hermes, also an old one.
async fn collision(near: &Live<'_>, name: &str) -> Step<Option<String>> {
    let command = slug(name);
    if command.is_empty() {
        return Ok(None);
    }
    for find in ["resolve_command", "retired_command"] {
        if near
            .other(&format!("hermes_cli.commands:{find}"))
            .make("", [&command])
            .await?
            .is_some()
        {
            let note = format!(
                "slash command /{command} unavailable — name taken by built-in; use /skill {name}"
            );
            return Ok(Some(note));
        }
    }
    Ok(None)
}

/// Reads a `SKILL.md` and adds its command. The result is the head, the name and the text.
async fn read_skill(
    near: &Live<'_>,
    path: &HermesPath,
) -> Step<Option<Tuple<(Value, Value, Value)>>> {
    let skip = [".git", ".github", ".hub", ".archive", ".locks"];
    if path
        .path
        .iter()
        .any(|part| skip.iter().any(|name| part == *name))
    {
        return Ok(None);
    }
    let text = near.other("agent.skill_commands:Path.read_text");
    let text: String = text
        .call_named("", [path], json!({"encoding": "utf-8-sig"}))
        .await?;
    let parsed: Tuple<(Fields, String)> = near
        .function("tools.skills_tool:_parse_frontmatter", [text])
        .await?;
    let (head, body) = parsed.items;
    let mut about = head.get("description").cloned().unwrap_or_default();
    if !is_true(&about) {
        let mut lines = strip(&body).split('\n').map(strip);
        let line = lines.find(|line| !line.is_empty() && !line.starts_with('#'));
        about = first_letters(line.unwrap_or_default(), 80).into();
    }
    let folder = path.path.parent().and_then(|folder| folder.file_name());
    let name = head.get("name").cloned();
    let name = name.unwrap_or_else(|| {
        folder
            .map_or_default(|name| name.to_string_lossy().into_owned())
            .into()
    });
    let parsed = Tuple {
        items: (Value::Object(head), name, about),
    };
    let sets = ["disabled", "seen_names", "commands"].map(|name| json!(near.given(name)));
    let [disabled, seen, commands] = sets;
    own(near, "_register_skill_command")
        .call::<()>("", json!([path, parsed, disabled, seen, commands]))
        .await?;
    Ok(Some(parsed))
}

/// Adds the command of a skill, if it fits this computer and no other command has the name.
async fn add_command(
    near: &Live<'_>,
    path: &HermesPath,
    (head, name, about): (Value, Value, Value),
) -> Step<()> {
    for fits in [
        "skill_matches_platform",
        "skill_matches_environment",
        "skill_matches_apps",
    ] {
        if !near
            .function::<bool>(&format!("tools.skills_tool:{fits}"), [&head])
            .await?
        {
            return Ok(());
        }
    }
    let seen = near.given("seen_names");
    if seen.call::<bool>("__contains__", [&name]).await?
        || near
            .given("disabled")
            .call::<bool>("__contains__", [&name])
            .await?
    {
        return Ok(());
    }
    seen.call::<()>("add", [&name]).await?;
    let text = to_text(&name);
    let command = slug(&text);
    if command.is_empty() {
        return Ok(());
    }
    if own(near, "skill_command_collision_note")
        .make("", [&name])
        .await?
        .is_some()
    {
        let line = "Skill %r generates slash command '/%s' which collides with a core Hermes command; skipping \
                    auto-registration. Use '/skill %s' instead.";
        return near
            .call("warning", json!([line, name, command, name]))
            .await;
    }
    let commands = near.given("commands");
    let key = format!("/{command}");
    if let Some(first) = commands.make("get", [&key]).await? {
        let first: Value = first.call("get", ["name"]).await?;
        let line = "Skill %r maps to slash command %s already claimed by %r; keeping the first and skipping this one.";
        return near.call("warning", json!([line, name, key, first])).await;
    }
    let about = if is_true(&about) {
        about
    } else {
        format!("Invoke the {text} skill").into()
    };
    let entry = json!({
        "name": name, "description": about, "skill_md_path": path.path,
        "skill_dir": path.path.parent(),
    });
    commands.put("", key, entry).await
}

/// The part of a signature for the profile alone, without the folders of a project.
async fn of_profile(near: &Live<'_>) -> Step<Option<Value>> {
    let signature: Value = near.given("signature").field("").await?;
    let parts = signature["$tuple"]
        .as_array()
        .filter(|parts| parts.len() == 3);
    let Some((parts, folders)) =
        parts.and_then(|parts| Some((parts, parts[0]["$tuple"].as_array()?)))
    else {
        return Ok(None);
    };
    let found = near.function::<Tuple<(Vec<Tuple<(Value, Value)>>, Value)>>(
        "tools.skills_tool:skill_search_dirs",
        (),
    );
    let roots = match except(found.await)? {
        Ok(found) => found.items.0,
        Err(error) if crate::step::is_a(near, &error, &["builtins:OSError"]).await? => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    if roots.len() != folders.len() {
        return Ok(None);
    }
    let own = roots
        .iter()
        .zip(folders)
        .filter(|(root, _)| root.items.0 != PROJECT);
    let items: Vec<_> = own.map(|(_, folder)| folder).collect();
    Ok(Some(json!(Tuple {
        items: (Tuple { items }, &parts[1], &parts[2])
    })))
}

async fn equal(a: &Live<'_>, b: &impl serde::Serialize) -> Step<bool> {
    a.function("operator:eq", (a, b)).await
}

/// Reads all skills and keeps their commands. Skills of the profile that did not change are not read again.
async fn scan<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    if are_off(near).await? {
        return dictionary(near).await;
    }
    let scope = scope(near).await?;
    let profile = Tuple {
        items: (scope.items.0.clone(), scope.items.1.clone()),
    };
    // The signature comes first. When a skill arrives in the middle, the next look reads all again.
    let signature = own(near, "_skill_dirs_signature").make("", ()).await?;
    let own_signature = own(near, "_profile_signature_from")
        .make("", [&signature])
        .await?;
    let lock = own(near, "_publish_lock");
    let slots = own(near, "_profile_skill_commands_by_key");
    let signatures = own(near, "_skill_commands_sig_by_key");
    let work = async {
        let Some(own_signature) = &own_signature else {
            return Ok(None);
        };
        let is_known: bool = own(near, "_skill_commands_by_key")
            .call("__contains__", [&scope])
            .await?;
        let old = signatures.make("get", [&scope]).await?;
        // A second scan with nothing new means that somebody wants to read all again.
        if is_known && near.function("operator:eq", (old, &signature)).await? {
            return Ok(None);
        }
        let Some(slot) = slots.make("get", [&profile]).await? else {
            return Ok(None);
        };
        let (Some(at), Some(parsed)) = (slot.item(0).await?, slot.item(1).await?) else {
            return Ok(None);
        };
        if !equal(&at, own_signature).await? {
            return Ok(None);
        }
        slots.make("pop", (&profile, Value::Null)).await?;
        slots.put("", &profile, &slot).await?;
        near.other("builtins:dict").make("", [parsed]).await
    };
    let known = lock.hold("", work).await?;
    let commands = dictionary(near).await?;
    let fresh = dictionary(near).await?;
    let has_profile = own_signature.is_some();
    let work = read_all(
        near,
        &commands,
        known.as_ref().filter(|_| has_profile),
        has_profile.then_some(&fresh),
    );
    let is_good = match except(work.await)? {
        Ok(()) => true,
        Err(error) => {
            log_error(near, MODULE, "debug", "Skill command scan failed", &error).await?;
            false
        }
    };
    let work = async {
        if let Some(own_signature) = own_signature.as_ref().filter(|_| is_good)
            && (known.is_none() || fresh.length().await? > 0)
        {
            let all = dictionary(near).await?;
            if let Some(slot) = slots.make("get", [&profile]).await?
                && let (Some(at), Some(parsed)) = (slot.item(0).await?, slot.item(1).await?)
                && equal(&at, own_signature).await?
            {
                all.call::<()>("update", [parsed]).await?;
            }
            all.call::<()>("update", [&fresh]).await?;
            slots.make("pop", (&profile, Value::Null)).await?;
            slots
                .put(
                    "",
                    &profile,
                    Tuple {
                        items: (own_signature, &all),
                    },
                )
                .await?;
            drop_oldest(&slots).await?;
        }
        signatures.put("", &scope, &signature).await?;
        let table = own(near, "_skill_commands_by_key");
        own(near, "_publish_scope")
            .call::<()>("", json!([table, scope, commands]))
            .await
    };
    lock.hold("", work).await?;
    Ok(commands)
}

/// Adds the commands of all skills that only one file has. `fresh` gets what the profile can keep.
async fn read_all<'a>(
    near: &Live<'a>,
    commands: &Live<'a>,
    known: Option<&Live<'a>>,
    fresh: Option<&Live<'a>>,
) -> Step<()> {
    let disabled = near
        .other("tools.skills_tool:_get_disabled_skill_names")
        .part_of("", ())
        .await?;
    let seen = near.other("builtins:set").part_of("", ()).await?;
    let skills: Vec<Value> = near
        .function("tools.skills_tool:_skill_catalog", ())
        .await?;
    for skill in skills.iter().filter(|skill| skill["status"] == "unique") {
        let path = &skill["path"];
        let text = path["$path"]
            .as_str()
            .map_or_else(|| to_text(path), str::to_owned);
        let path = HermesPath {
            path: text.clone().into(),
        };
        let fresh = fresh.filter(|_| skill["tier"] != PROJECT);
        let work = async {
            if let Some(known) = known.filter(|_| fresh.is_some())
                && known.call::<bool>("__contains__", [&text]).await?
            {
                let parsed = known.make("get", [&text]).await?;
                let add = own(near, "_register_skill_command");
                return add
                    .call("", json!([path, parsed, disabled, seen, commands]))
                    .await;
            }
            let read = own(near, "_scan_skill_md");
            let parsed = read
                .make("", json!([path, disabled, seen, commands]))
                .await?;
            match fresh {
                Some(fresh) => fresh.put("", &text, parsed).await,
                None => Ok(()),
            }
        };
        if let Err(error) = except(work.await)? {
            let line = format!("Skipping skill {text} during command scan");
            log_error(near, MODULE, "debug", &line, &error).await?;
        }
    }
    Ok(())
}

async fn drop_oldest(table: &Live<'_>) -> Step<()> {
    let count = table.length().await?;
    if count > MOST_KEPT {
        let keys: Vec<Value> = table.function("builtins:list", [table]).await?;
        for key in keys.into_iter().take(count - MOST_KEPT) {
            table.make("pop", (key, Value::Null)).await?;
        }
    }
    Ok(())
}

/// Puts the commands of a chat into a table. The chat that nobody used for the longest time leaves all tables.
async fn publish(near: &Live<'_>) -> Step<()> {
    let key: Value = near.given("key").field("").await?;
    if let Some(table) = near.given_or_none("table") {
        table.put("", &key, near.given("value")).await?;
    }
    let order = own(near, "_scope_recency");
    order.make("pop", (&key, Value::Null)).await?;
    order.put("", &key, Value::Null).await?;
    let count = order.length().await?;
    if count <= MOST_KEPT {
        return Ok(());
    }
    let keys: Vec<Value> = near.function("builtins:list", [&order]).await?;
    for old in keys.into_iter().take(count - MOST_KEPT) {
        let tables = [
            "_scope_recency",
            "_skill_commands_by_key",
            "_skill_commands_sig_by_key",
            "_last_interactive_skill_commands_by_key",
        ];
        for table in tables {
            own(near, table).make("pop", (&old, Value::Null)).await?;
        }
    }
    Ok(())
}

/// The profiles and projects of the chats that people used last.
async fn watched(near: &Live<'_>) -> Step<Vec<(String, Option<String>)>> {
    let work = async {
        let known: Vec<Scope> = near
            .function("builtins:list", [own(near, "_skill_commands_by_key")])
            .await?;
        let order: Vec<Scope> = near
            .function("builtins:list", [own(near, "_scope_recency")])
            .await?;
        Ok((known, order))
    };
    let (known, order) = own(near, "_publish_lock").hold("", work).await?;
    let is_known = |scope: &&Scope| known.iter().any(|other| other.items == scope.items);
    let last = order.iter().rev().filter(is_known);
    let others = known
        .iter()
        .filter(|scope| !order.iter().any(|other| other.items == scope.items));
    let mut chosen = Vec::new();
    for scope in last.chain(others) {
        let (_, home, project) = &scope.items;
        let place = (home.clone(), project.clone());
        if !home.is_empty() && !chosen.contains(&place) && chosen.len() < MOST_WATCHED {
            chosen.push(place);
        }
    }
    chosen.sort_by(|a, b| {
        let key = |place: &(String, Option<String>)| {
            (place.0.clone(), place.1.clone().unwrap_or_default())
        };
        key(a).cmp(&key(b))
    });
    Ok(chosen)
}

/// Whether the folders are different from the time when a chat got its commands.
async fn has_changed(near: &Live<'_>, home: &Value, project: &Value) -> Step<bool> {
    let now: Value = near.given("live").field("").await?;
    let app: Value = near
        .function("agent.skill_commands:_resolve_skill_commands_platform", ())
        .await?;
    let read = async {
        let items = own(near, "_skill_commands_sig_by_key")
            .part_of("items", ())
            .await?;
        near.function::<Vec<Tuple<(Tuple<(Value, Value, Value)>, Value)>>>("builtins:list", [items])
            .await
    };
    let all = own(near, "_publish_lock").hold("", read).await?;
    let mut is_new = true;
    for (scope, old) in all.into_iter().map(|entry| entry.items) {
        let (of_app, of_home, of_project) = scope.items;
        if of_home != *home || of_project != *project || old.is_null() {
            continue;
        }
        is_new = false;
        let parts = |value: &Value| {
            value["$tuple"]
                .as_array()
                .filter(|parts| parts.len() == 3)
                .cloned()
        };
        // Another chat app has its own list of skills that are off, so only the folders count there.
        let is_same = if of_app == app {
            old == now
        } else {
            let parts = parts(&old).zip(parts(&now));
            parts.is_some_and(|(old, now)| old[0] == now[0] && old[2] == now[2])
        };
        if is_same {
            return Ok(false);
        }
    }
    Ok(!is_new)
}

async fn signature_of_all(near: &Live<'_>) -> Step<Vec<Value>> {
    let scopes: Vec<Tuple<(String, Option<String>)>> = near
        .function("agent.skill_commands:_recent_watched_scopes", ())
        .await?;
    let work = async {
        let sign = own(near, "_skill_dirs_signature");
        let mut rows = vec![json!(Tuple {
            items: ("", Value::Null, sign.make("", ()).await?)
        })];
        for (home, project) in scopes.into_iter().map(|scope| scope.items) {
            let set = near
                .other("hermes_constants:set_hermes_home_override")
                .part_of("", [&home])
                .await?;
            // Without a project the place is `/`. It has no project in it.
            let place = project
                .as_deref()
                .filter(|project| !project.is_empty())
                .unwrap_or("/");
            let work = async {
                let set = near
                    .other("agent.runtime_cwd:set_session_cwd")
                    .part_of("", [place])
                    .await?;
                let row = sign.make("", ()).await;
                near.function::<Value>("agent.runtime_cwd:reset_session_cwd", [set])
                    .await?;
                row
            };
            let row = work.await;
            near.function::<Value>("hermes_constants:reset_hermes_home_override", [set])
                .await?;
            rows.push(json!(Tuple {
                items: (home, project, row?)
            }));
        }
        Ok(rows)
    };
    near.other("tools.skills_tool:root_signature_memo")
        .within("", (), work)
        .await
}

/// A value that changes when a folder with skills changes. It is `None` when a folder cannot be read.
async fn signature<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let work = async {
        let found: Tuple<(Vec<Tuple<(Value, Value)>>, Value)> = near
            .function("tools.skills_tool:skill_search_dirs", ())
            .await?;
        let folders: Vec<_> = found.items.0.into_iter().map(|root| root.items.1).collect();
        let disabled = near
            .other("tools.skills_tool:_get_disabled_skill_names")
            .part_of("", ())
            .await?;
        near.other("tools.skills_tool:_skills_scan_signature")
            .make("", (folders, disabled))
            .await
    };
    match except(work.await)? {
        Err(error) if crate::step::is_a(near, &error, &["builtins:OSError"]).await? => {
            log_error(near, MODULE, "debug", "Skill dir signature failed", &error).await?;
            Ok(None)
        }
        done => done,
    }
}

/// The commands of this chat, as they are or after a new scan.
async fn commands<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    if are_off(near).await? {
        return dictionary(near).await;
    }
    let scope = scope(near).await?;
    let work = async {
        let found = own(near, "_skill_commands_by_key")
            .make("get", [&scope])
            .await?;
        let at = own(near, "_skill_commands_sig_by_key")
            .make("get", [&scope])
            .await?;
        if found.is_some() {
            own(near, "_publish_scope")
                .call::<()>("", (Value::Null, &scope))
                .await?;
        }
        Ok((found, at))
    };
    let (found, at) = own(near, "_publish_lock").hold("", work).await?;
    if let Some(found) = found {
        let now = own(near, "_skill_dirs_signature").make("", ()).await?;
        let is_same = match (&now, &at) {
            (Some(now), Some(at)) => equal(now, at).await?,
            _ => true,
        };
        if is_same {
            return Ok(found);
        }
    }
    own(near, "scan_skill_commands").part_of("", ()).await
}

/// The commands of the skills that plugins bring. Only a terminal has them.
async fn of_plugins(near: &Live<'_>) -> Step<Value> {
    near.function::<Value>("hermes_cli.plugins:discover_plugins", ())
        .await?;
    let manager = near
        .other("hermes_cli.plugins:get_plugin_manager")
        .part_of("", ())
        .await?;
    let metadata = manager.part_of("list_plugin_skill_metadata", ()).await?;
    let home: HermesPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let entries: Vec<Fields> = metadata.field("").await?;
    let names: Vec<_> = entries
        .iter()
        .map(|entry| crate::loose::text(&entry["name"]))
        .collect();
    let tag = json!(Tuple {
        items: (&home.path, Tuple { items: names })
    });
    let slots = own(near, "_plugin_skill_commands_by_home");
    let work = async {
        let Some(slot) = slots.make("get", [&home.path]).await? else {
            return Ok(None);
        };
        if slot.value::<Value>(0).await? != tag {
            return Ok(None);
        }
        slots.make("pop", (&home.path, Value::Null)).await?;
        slots.put("", &home.path, &slot).await?;
        slot.item(1).await
    };
    let commands = match own(near, "_publish_lock").hold("", work).await? {
        Some(commands) => commands,
        None => {
            own(near, "_scan_plugin_skill_commands")
                .part_of("", (&manager, &metadata, &tag))
                .await?
        }
    };
    let off: Set<String> = near
        .function("agent.skill_utils:get_disabled_skill_names", ())
        .await?;
    let off_plugins: Set<String> = near
        .function("hermes_cli.plugins_discovery:_get_disabled_plugins", ())
        .await?;
    if off.items.is_empty() && off_plugins.items.is_empty() {
        return Ok(json!(commands));
    }
    let mut kept = Map::new();
    for (key, info) in commands.field::<Fields>("").await? {
        let name = info["name"].as_str().unwrap_or_default();
        let short = name.split_once(':').map_or(name, |(_, short)| short);
        if off.items.iter().any(|off| off == name || off == short) {
            continue;
        }
        let owners: Set<String> = near
            .function(
                "hermes_cli.plugins_content:plugin_skill_owners",
                (&manager, name),
            )
            .await?;
        if !owners
            .items
            .iter()
            .any(|owner| off_plugins.items.contains(owner))
        {
            kept.insert(key, info);
        }
    }
    Ok(kept.into())
}

async fn scan_plugins<'a>(near: &Live<'a>, metadata: &[Fields], tag: &Value) -> Step<Live<'a>> {
    let mut found = Map::new();
    for entry in metadata {
        let name = crate::loose::text(entry.get("name").unwrap_or(&Value::Null));
        let name = strip(&name);
        if !name.contains(':') {
            continue;
        }
        let path: Option<HermesPath> = near
            .given("manager")
            .call("find_plugin_skill", [name])
            .await?;
        let Some(path) = path.filter(|path| path.path.is_file()) else {
            continue;
        };
        let Ok(text) = std::fs::read(&path.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&text);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let parsed: Tuple<(Fields, Value)> = near
            .function("tools.skills_tool:_parse_frontmatter", [text])
            .await?;
        let head = parsed.items.0;
        let mut is_good = true;
        for fits in [
            "skill_matches_platform",
            "skill_matches_environment",
            "skill_matches_apps",
        ] {
            is_good = is_good
                && near
                    .function(&format!("tools.skills_tool:{fits}"), [&head])
                    .await?;
        }
        if !is_good {
            continue;
        }
        let key = format!("/{}", name.to_lowercase());
        let is_taken = own(near, "skill_command_collision_note")
            .make("", [name])
            .await?
            .is_some();
        if is_taken || found.contains_key(&key) {
            let line = "Plugin skill %r collides with an existing slash command; skipping";
            near.call::<()>("warning", [line, name]).await?;
            continue;
        }
        let about = [head.get("description"), entry.get("description")]
            .into_iter()
            .flatten()
            .find(|text| is_true(text));
        let about = about.map_or_else(|| format!("Invoke the {name} plugin skill"), to_text);
        let info = json!({
            "name": name, "description": strip(&about), "skill_identifier": name, "skill_md_path": path.path,
            "skill_dir": path.path.parent(), "source": "plugin",
        });
        found.insert(key, info);
    }
    let commands = near.other("builtins:dict").part_of("", [found]).await?;
    let home = &tag["$tuple"][0];
    let slots = own(near, "_plugin_skill_commands_by_home");
    let work = async {
        slots.make("pop", (home, Value::Null)).await?;
        slots
            .put(
                "",
                home,
                Tuple {
                    items: (tag, &commands),
                },
            )
            .await?;
        drop_oldest(&slots).await
    };
    own(near, "_publish_lock").hold("", work).await?;
    Ok(commands)
}

async fn merged(near: &Live<'_>, files: Fields, plugins: Fields) -> Step<Fields> {
    let mut all = files;
    for (command, info) in plugins {
        if let Some(first) = all.get(&command) {
            let line = "Plugin skill %r collides with %r; keeping the first";
            near.call::<()>("warning", json!([line, command, first["name"]]))
                .await?;
        } else {
            all.insert(command, info);
        }
    }
    Ok(all)
}

/// The commands for a terminal: those of the files, and those of the plugins.
async fn interactive(near: &Live<'_>) -> Step<Value> {
    if are_off(near).await? {
        return Ok(json!({}));
    }
    let scope = scope(near).await?;
    let files = own(near, "get_skill_commands").part_of("", ()).await?;
    let plugins = own(near, "get_plugin_skill_commands")
        .part_of("", ())
        .await?;
    let all = own(near, "_merge_interactive_skill_commands")
        .part_of("", (files, plugins))
        .await?;
    keep_last(near, &scope, new("builtins:dict", [&all], json!({}))).await?;
    Ok(json!(all))
}

async fn keep_last(near: &Live<'_>, scope: &Scope, commands: impl serde::Serialize) -> Step<()> {
    let table = own(near, "_last_interactive_skill_commands_by_key");
    let work = own(near, "_publish_scope").call("", json!([table, scope, commands]));
    own(near, "_publish_lock").hold("", work).await
}

fn difference(before: &Fields, after: &Fields) -> Value {
    let only = |some: &Fields, others: &Fields| {
        let mut names: Vec<_> = some
            .keys()
            .filter(|name| !others.contains_key(*name))
            .collect();
        names.sort();
        let entries = names
            .into_iter()
            .map(|name| json!({"name": name, "description": some[name]}));
        entries.collect::<Vec<_>>()
    };
    let mut same: Vec<_> = after
        .keys()
        .filter(|name| before.contains_key(*name))
        .collect();
    same.sort();
    json!({"added": only(after, before), "removed": only(before, after), "unchanged": same, "total": after.len()})
}

/// The text of each command, by its name without `/`.
fn snapshot(commands: &Fields) -> Fields {
    let text = |info: &Value| {
        Some(&info["description"])
            .filter(|text| is_true(text))
            .cloned()
    };
    let entries = commands.iter().map(|(key, info)| {
        (
            key.trim_start_matches('/').to_owned(),
            text(info).unwrap_or_else(|| "".into()),
        )
    });
    entries.collect()
}

/// Reads all skills again and says what is new and what is gone.
async fn reload(near: &Live<'_>) -> Step<Value> {
    let scope = scope(near).await?;
    let work = async {
        let last = own(near, "_last_interactive_skill_commands_by_key")
            .call("get", [&scope])
            .await?;
        own(near, "_publish_scope")
            .call::<()>("", (Value::Null, &scope))
            .await?;
        if let Some(last) = last {
            return Ok(last);
        }
        let known: Option<Fields> = own(near, "_skill_commands_by_key")
            .call("get", [&scope])
            .await?;
        let mut known = known.unwrap_or_default();
        let plugins = own(near, "_plugin_skill_commands_by_home")
            .make("get", [&scope.items.1])
            .await?;
        if let Some(plugins) = plugins {
            for (command, info) in plugins.value::<Fields>(1).await? {
                known.entry(command).or_insert(info);
            }
        }
        Ok(known)
    };
    let lock = own(near, "_publish_lock");
    let before: Fields = lock.hold("", work).await?;
    let work = async {
        for table in [
            "_skill_commands_by_key",
            "_skill_commands_sig_by_key",
            "_profile_skill_commands_by_key",
        ] {
            own(near, table).call::<()>("clear", ()).await?;
        }
        Ok(())
    };
    lock.hold("", work).await?;
    near.function::<Value>("tools.skills_tool:clear_skills_cache", ())
        .await?;
    near.function::<Value>("agent.skill_commands:invalidate_plugin_skill_commands", ())
        .await?;
    let files = own(near, "scan_skill_commands").part_of("", ()).await?;
    let plugins = own(near, "get_plugin_skill_commands")
        .part_of("", ())
        .await?;
    let after = own(near, "_merge_interactive_skill_commands")
        .part_of("", (files, plugins))
        .await?;
    let now: Fields = after.field("").await?;
    let mut changes = difference(&snapshot(&before), &snapshot(&now));
    keep_last(near, &scope, &after).await?;
    changes["commands"] = now.len().into();
    Ok(changes)
}
