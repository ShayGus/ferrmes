//! The list of all commands that a terminal can offer: those of Hermes, of the settings, of the plugins, and the skills.

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{dict, text, to_text},
        step::{Step, each, except, new},
    },
    slash::Skills,
};
use crate::gateway::{
    python::{class_name, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Record, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.command_discovery:_build_command_catalog",
        |call| {
            let list = Sources {
                settings: Live::argument(&call, "load_cfg"),
                modules: Live::argument(&call, "module_loader"),
            };
            let read = list.read().await;
            read.map(|items| json!(Tuple { items }))
        }
    ),
    function!("tui_gateway.command_discovery:_catalog_skills", |call| {
        let list = Live::argument(&call, "cat");
        let known = Live::argument(&call, "skills");
        let modules = Live::argument(&call, "module_loader");
        skills(&list, &known, &modules).await
    })
    .alone(),
];

/// The modes of `/verbose` that only a terminal has.
pub(super) const VERBOSE: [(&str, &str); 2] = [
    ("details", "Control agent detail visibility"),
    ("density", "Toggle compact display mode"),
];

/// Commands that only a terminal has, and commands that it does not show.
const EXTRA: [(&str, &str); 2] = [
    ("/logs", "Show recent gateway log lines"),
    (
        "/mouse",
        "Set mouse tracking preset [on|off|toggle|wheel|buttons|all]",
    ),
];
const HIDDEN: [&str; 4] = ["sethome", "set-home", "approve", "deny"];

/// The list while it grows.
#[derive(Default)]
struct List {
    /// Each command with its description.
    pairs: Vec<Value>,
    /// The command for each name in small letters, also for its other names.
    names: Map<String, Value>,
    /// What the desktop app must know about a command.
    commands: Map<String, Value>,
    groups: Map<String, Value>,
    of_plugins: Map<String, Value>,
    /// The commands of plugins that a person can use while the agent works.
    while_busy: Vec<Value>,
}

impl List {
    fn add(&mut self, command: &str, about: &str, group: &str) {
        let pair = json!([command, about]);
        self.names.insert(command.to_lowercase(), command.into());
        self.pairs.push(pair.clone());
        if let Value::Array(pairs) = self.group(group) {
            pairs.push(pair);
        }
    }

    fn group(&mut self, name: &str) -> &mut Value {
        self.groups.entry(name).or_insert_with(|| json!([]))
    }

    fn has(&self, command: &str) -> bool {
        self.names.contains_key(&command.to_lowercase())
    }
}

struct Sources<'a> {
    settings: Live<'a>,
    /// It gives the module of a name. A test gives its own.
    modules: Live<'a>,
}

/// A command in the list of Hermes.
#[derive(serde::Deserialize)]
struct Command {
    name: String,
    category: String,
    aliases: Tuple<Vec<String>>,
    gateway_only: Value,
}

impl<'a> Sources<'a> {
    async fn module(&self, name: &str) -> Step<Live<'a>> {
        self.modules.part_of("", [name]).await
    }

    /// The list, and whether a part of it is missing. An error in one source does not hide the others.
    async fn read(self) -> Step<(Value, bool)> {
        let mut list = List::default();
        let commands = self.module("hermes_cli.commands").await?;
        self.of_hermes(&commands, &mut list).await?;
        let (mut note, mut of_plugins) = (String::new(), String::new());
        let mut is_incomplete = false;
        let mut failed = |what: &str, error: &HermesError| {
            is_incomplete = true;
            tracing::debug!("{what} discovery failed: {}", error.text());
            format!("{what} discovery unavailable: {}", error.text())
        };
        if let Err(error) = except(self.of_settings(&mut list).await)? {
            note = failed("quick_commands", &error);
        }
        if let Err(error) = except(self.of_plugins(&mut list).await)? {
            let why = failed("plugin command", &error);
            if note.is_empty() {
                note = why;
            }
            of_plugins = error.text();
            if of_plugins.is_empty() {
                error.class_name().clone_into(&mut of_plugins);
            }
        }
        // Tests put their own function in the place of this one.
        let class = "tui_gateway.command_discovery:_Catalog";
        let found = self.modules.other(class).part_of("", ()).await?;
        let skills = self.modules.other("builtins:dict").part_of("", ()).await?;
        let read = self
            .modules
            .other("tui_gateway.command_discovery:_catalog_skills");
        match except(read.call("", (&found, &skills, &self.modules)).await)? {
            Ok(names_in_use) => {
                if note.is_empty() {
                    note = names_in_use;
                }
            }
            Err(error) => note = failed("skill", &error),
        }
        let mut pairs: Vec<Value> = found.field("pairs").await?;
        list.pairs.append(&mut pairs);
        let skills: Map<String, Value> = skills.field("").await?;
        let groups = list.groups.into_iter();
        let groups = groups.map(|(name, pairs)| json!({"name": name, "pairs": pairs}));
        let shown = json!({
            "pairs": list.pairs,
            "sub": commands.field::<Value>("SUBCOMMANDS").await?,
            "canon": list.names,
            "commands": list.commands,
            "categories": groups.collect::<Value>(),
            "skill_count": skills.len(),
            "skills": skills,
            "warning": note,
            "plugin_discovery_error": of_plugins,
            "plugin_commands": list.of_plugins,
            "plugin_busy_commands": list.while_busy,
            // The new names of old commands.
            "retired": commands.call::<Value>("retired_command_notices", ()).await?,
        });
        Ok((shown, is_incomplete))
    }

    /// It is `tui_gateway.command_discovery:_catalog_registry` of Hermes.
    async fn of_hermes(&self, commands: &Live<'a>, list: &mut List) -> Step<()> {
        let all = commands.part("COMMAND_REGISTRY").await?;
        let known: Vec<Record<Command>> = all.field("").await?;
        let names: Vec<_> = known.iter().map(|command| &command.fields.name).collect();
        let more = commands.part("command_desktop_meta").await?;
        let more: Vec<Map<String, Value>> = each(&more, &all).await?.field("").await?;
        let about = commands.part("_build_description").await?;
        let about: Vec<String> = each(&about, &all).await?.field("").await?;
        let verdict = self.module("gateway.session_commands").await?;
        let verdict = verdict.part("command_verdict").await?;
        let verdicts: Vec<String> = each(&verdict, names).await?.field("").await?;
        let known = known.into_iter().zip(more).zip(about).zip(verdicts);
        for (((command, mut more), about), verdict) in known {
            let command = command.fields;
            // The gateway can run the command for a terminal.
            more.insert("slash_exec".into(), (verdict != "refused").into());
            let name = format!("/{}", command.name);
            let others = command.aliases.items.iter().map(|name| format!("/{name}"));
            for name in [name.clone()].into_iter().chain(others.clone()) {
                list.commands.insert(name, more.clone().into());
            }
            if HIDDEN.contains(&command.name.as_str()) || is_true(&command.gateway_only) {
                continue;
            }
            list.add(&name, &about, &command.category);
            for other in others {
                list.names.insert(other.to_lowercase(), name.clone().into());
            }
        }
        for (name, about) in EXTRA {
            if !list.has(name) {
                list.add(name, about, "TUI");
            }
        }
        Ok(())
    }

    /// It is `tui_gateway.command_discovery:_catalog_quick_commands` of Hermes.
    async fn of_settings(&self, list: &mut List) -> Step<()> {
        let settings = self.settings.part_of("", ()).await?;
        let known: Value = settings.call("get", ("quick_commands", json!({}))).await?;
        let Some(known) = dict(&known).filter(|known| !known.is_empty()) else {
            return Ok(());
        };
        list.group("User commands");
        for (name, command) in in_order(known) {
            let Some(command) = dict(command) else {
                continue;
            };
            let field = |name: &str| command.get(name).map_or_default(to_text);
            let kind = command.get("type").unwrap_or(&Value::Null);
            let about = command.get("description").map_or_default(text);
            if about.is_empty() && (kind.is_array() || kind.is_object()) {
                let class = class_name(kind);
                let why =
                    format!("cannot use '{class}' as a dict key (unhashable type: '{class}')");
                return Err(HermesError::new("builtins:TypeError", why));
            }
            let kind = text(kind);
            let about = match (about.is_empty(), kind.as_str()) {
                (false, _) => about,
                (true, "exec") => format!("exec: {}", field("command")),
                (true, "alias") => format!("alias → {}", field("target")),
                (true, "") => "quick command".to_owned(),
                (true, _) => kind,
            };
            list.add(&format!("/{name}"), &about, "User commands");
        }
        Ok(())
    }

    /// It is `tui_gateway.command_discovery:_catalog_plugin_commands` of Hermes.
    async fn of_plugins(&self, list: &mut List) -> Step<()> {
        let plugins = self.module("hermes_cli.plugins").await?;
        let known: Option<Map<String, Value>> = plugins.call("get_plugin_commands", ()).await?;
        let Some(known) = known.filter(|known| !known.is_empty()) else {
            return Ok(());
        };
        list.group("Plugin commands");
        for (name, command) in in_order(&known) {
            let Some(command) = dict(command) else {
                continue;
            };
            let about = command.get("description").map_or_default(text);
            let about = if about.is_empty() {
                "Plugin command".to_owned()
            } else {
                about
            };
            list.of_plugins.insert(name.clone(), about.as_str().into());
            if command
                .get("busy_policy")
                .is_some_and(|when| when == "dispatch")
            {
                list.while_busy.push(name.as_str().into());
            }
            let shown = format!("/{name}");
            if list.has(&shown) {
                continue;
            }
            list.add(&shown, &about, "Plugin commands");
            let mode = command.get("argument_mode").and_then(Value::as_str);
            let mode = mode.filter(|mode| ["options", "text", "mixed"].contains(mode));
            let hint = command.get("args_hint").map_or_default(text);
            let mode = mode.or_else(|| (!strip(&hint).is_empty()).then_some("text"));
            let for_desktop = json!({"argument_mode": mode, "desktop": null});
            list.commands.insert(shown, for_desktop);
        }
        Ok(())
    }
}

/// The pairs in the order of their names.
fn in_order(pairs: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut pairs: Vec<_> = pairs.iter().collect();
    pairs.sort_by_key(|(name, _)| *name);
    pairs
}

/// Adds the skills to the list. The result is a note about skills that have the name of a command of Hermes.
async fn skills(list: &Live<'_>, known: &Live<'_>, modules: &Live<'_>) -> Step<String> {
    let use_of_skills = Skills::read(list).await?;
    let source = modules.part_of("", ["agent.skill_commands"]).await?;
    let read = "get_interactive_skill_commands";
    let found: Map<String, Value> = source.call(read, ()).await?;
    let (mut pairs, mut more) = (Vec::new(), Map::new());
    for (command, skill) in in_order(&found) {
        let about = skill.get("description").map_or("Skill".into(), to_text);
        pairs.push(json!([command, about]));
        let name = skill.get("name").map_or_default(text);
        let name = if name.is_empty() {
            command.trim_start_matches('/')
        } else {
            &name
        };
        let more_of_one = json!({
            "usage": use_of_skills.uses(name), "origin": use_of_skills.origin(name),
        });
        more.insert(command.clone(), more_of_one);
    }
    list.call::<Value>("pairs.extend", [pairs]).await?;
    known.call::<Value>("update", [more]).await?;
    let note = list.other("builtins:getattr");
    let note = note.make("", (&source, "skill_command_collision_note", Value::Null));
    let Some(note) = note.await? else {
        return Ok(String::new());
    };
    let tools = modules.part_of("", ["tools.skills_tool"]).await?;
    let all = tools.part_of("find_all_skills", ()).await?;
    let name = new("operator:itemgetter", ["name"], json!({}));
    let names = new("builtins:map", (name, all), json!({}));
    let mut names: Vec<String> = list.function("builtins:list", [names]).await?;
    names.sort();
    let notes: Vec<Value> = each(&note, names).await?.field("").await?;
    let notes: Vec<_> = notes.iter().map(text).collect();
    let notes: Vec<_> = notes.into_iter().filter(|note| !note.is_empty()).collect();
    Ok(notes.join("; "))
}
