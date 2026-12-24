//! `hermes_cli.commands`: the list of the slash commands. It finds a command from its name, and it writes `/help`.

use ferrmes_commands::function;
use regex::{Regex, escape};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    loose::{text, to_text},
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{Record, Set, Tuple, is_true},
    },
    step::{Step, except},
};

pub(super) const RULES: &[Rule] = &[
    function!("hermes_cli.commands:_localized", |call| {
        let (key, default): (String, String) = (call.get("key")?, call.get("default")?);
        localized(&near(&call), &key, default).await
    }),
    function!("hermes_cli.commands:category_label", |call| {
        let category: String = call.get("category")?;
        category_label(&near(&call), category).await
    }),
    function!("hermes_cli.commands:CommandDef.describe", |call| {
        let command: Record<Command> = call.get("self")?;
        command.fields.describe(&near(&call)).await
    }),
    plain!(
        "hermes_cli.commands:infer_argument_mode",
        &[],
        |call, cmd: Record<Command>| { cmd.fields.argument_mode() }
    ),
    plain!(
        "hermes_cli.commands:command_desktop_meta",
        &[],
        |call, cmd: Record<Command>| {
            let Command {
                desktop,
                desktop_subcommands,
                ..
            } = &cmd.fields;
            let mut meta = json!({"argument_mode": cmd.fields.argument_mode(), "desktop": desktop});
            if let Some(Tuple { items }) = desktop_subcommands {
                meta["desktop_subcommands"] = json!(items);
            }
            meta
        }
    ),
    function!("hermes_cli.commands:desktop_surface_registry", |call| {
        all(&near(&call)).await.map(|commands| {
            let pairs = commands.iter().flat_map(|command| {
                let place = command.desktop.as_ref().filter(|text| !text.is_empty());
                command
                    .names()
                    .map(move |name| (format!("/{name}"), json!(place)))
            });
            pairs.collect::<Map<_, _>>()
        })
    }),
    plain!(
        "hermes_cli.commands:normalize_command_name",
        &[],
        |call, name: String| normal(&name)
    ),
    function!("hermes_cli.commands:resolve_command", |call| {
        let name: String = call.get("name")?;
        find(&near(&call), &name).await
    }),
    function!("hermes_cli.commands:registered_command_key", |call| {
        let name: String = call.get("name")?;
        let names = near(&call).function("builtins:list", [Live::argument(&call, "names")]);
        names
            .await
            .map(|names: Vec<Value>| registered_key(&names, &name).map(str::to_owned))
    }),
    function!("hermes_cli.commands:retired_command", |call| {
        let name: Option<String> = call.get("name")?;
        retired(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:retired_command_notice", |call| {
        let name: Option<String> = call.get("name")?;
        retired_notice(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:retired_command_notices", |call| {
        retired_notices(&near(&call)).await
    }),
    function!("hermes_cli.commands:_build_description", |call| {
        let command: Record<Command> = call.get("cmd")?;
        command.fields.with_usage(&near(&call)).await
    }),
    function!("hermes_cli.commands:build_commands_by_category", |call| {
        by_category(&near(&call)).await
    }),
    function!("hermes_cli.commands:build_commands", |call| {
        by_category(&near(&call)).await.map(|groups| {
            let entries = groups.into_iter().filter_map(|(_, entries)| match entries {
                Value::Object(entries) => Some(entries),
                _ => None,
            });
            entries.flatten().collect::<Map<_, _>>()
        })
    }),
    function!("hermes_cli.commands:is_gateway_known_command", |call| {
        let name: Option<String> = call.get("name")?;
        is_known(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:is_command_on_input", |call| {
        let name: Option<String> = call.get("name")?;
        is_on_input(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:is_interrupt_then_dispatch", |call| {
        let name: Option<String> = call.get("command_name")?;
        ends_work(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:should_bypass_active_session", |call| {
        let name: Option<String> = call.get("command_name")?;
        goes_through(&near(&call), name.as_deref()).await
    }),
    function!("hermes_cli.commands:_resolve_config_gates", |call| {
        open_gates(&near(&call)).await.map(|items| Set {
            items,
            is_frozen: false,
        })
    }),
    function!("hermes_cli.commands:_is_gateway_available", |call| {
        let command: Record<Command> = call.get("cmd")?;
        let open: Option<Set<String>> = call.get("config_overrides")?;
        command
            .fields
            .is_available(&near(&call), open.map(|open| open.items).as_deref())
            .await
    }),
    plain!(
        "hermes_cli.commands:_hint_for",
        &[],
        |call, cmd: Record<Command>, allowed_set: Option<Set<String>>| {
            cmd.fields
                .hint(allowed_set.map(|allowed| allowed.items).as_deref())
        }
    ),
    function!("hermes_cli.commands:gateway_help_lines", |call| {
        let near = near(&call);
        help_lines(&near, Live::optional(&call, "allowed")).await
    }),
    function!("hermes_cli.commands:_iter_plugin_command_entries", |call| {
        let entries = of_plugins(&near(&call)).await;
        entries.map(|entries| {
            entries
                .into_iter()
                .map(|items| Tuple { items })
                .collect::<Vec<_>>()
        })
    }),
];

pub(super) fn near(call: &Call) -> Live<'_> {
    Live::name(call, "hermes_cli.commands:_COMMAND_LOOKUP")
}

/// A line of the list.
#[derive(Deserialize)]
pub(super) struct Command {
    pub(super) name: String,
    description: String,
    category: String,
    pub(super) aliases: Tuple<Vec<String>>,
    pub(super) args_hint: String,
    folded_hints: Tuple<Vec<Tuple<(String, String)>>>,
    subcommands: Tuple<Vec<String>>,
    pub(super) cli_only: bool,
    gateway_only: bool,
    pub(super) gateway_config_gate: Option<String>,
    argument_mode: Option<String>,
    desktop: Option<String>,
    desktop_subcommands: Option<Tuple<Vec<String>>>,
}

impl Command {
    /// Its name and its other names.
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        let others = self.aliases.items.iter().map(String::as_str);
        [self.name.as_str()].into_iter().chain(others)
    }

    pub(super) async fn describe(&self, near: &Live<'_>) -> Step<String> {
        let key = format!("slash.{}.description", self.name);
        localized(near, &key, self.description.clone()).await
    }

    async fn with_usage(&self, near: &Live<'_>) -> Step<String> {
        let description = self.describe(near).await?;
        if self.args_hint.is_empty() {
            return Ok(description);
        }
        let named =
            json!({"description": description, "name": self.name, "args_hint": self.args_hint});
        translated(near, "slash.shared.usage_suffix", named).await
    }

    fn argument_mode(&self) -> Option<&str> {
        let mode = self.argument_mode.as_deref();
        if matches!(mode, Some("options" | "text" | "mixed")) {
            return mode;
        }
        let hint = strip(&self.args_hint).to_lowercase();
        if self.subcommands.items.is_empty() {
            return (!hint.is_empty()).then_some("text");
        }
        let prose = ["<prompt>", "[text", "instructions", "[interval]", "<what"];
        let has_prose = prose.iter().any(|word| hint.contains(word));
        Some(if has_prose { "mixed" } else { "options" })
    }

    /// Whether a chat app offers it. `open` has the commands whose setting is on.
    pub(super) async fn is_available(
        &self,
        near: &Live<'_>,
        open: Option<&[String]>,
    ) -> Step<bool> {
        if !self.cli_only {
            return Ok(true);
        }
        if self
            .gateway_config_gate
            .as_ref()
            .is_none_or(String::is_empty)
        {
            return Ok(false);
        }
        Ok(match open {
            Some(open) => open.contains(&self.name),
            None => open_gates(near).await?.contains(&self.name),
        })
    }

    /// The text for its arguments, without the forms that a person has no right to use.
    fn hint(&self, allowed: Option<&[String]>) -> String {
        let mut hint = self.args_hint.clone();
        for Tuple { items: (key, form) } in &self.folded_hints.items {
            if allowed.is_some_and(|allowed| !allowed.contains(key)) {
                hint = without_form(&hint, form);
            }
        }
        hint
    }
}

/// The first place of `form` in the hint goes away, together with the `|` next to it. This is the pattern of Hermes,
/// `(?<![^\s\[|])form\s*\|\s*|\s*\|\s*form(?![^\s\]|])`, for a crate that has no look at the letters around.
fn without_form(hint: &str, form: &str) -> String {
    let form = escape(form);
    let after = Regex::new(&format!(r"(^|[\s\[|])({form}\s*\|\s*)")).ok();
    let before = Regex::new(&format!(r"(\s*\|\s*{form})($|[\s\]|])")).ok();
    let place = |pattern: Option<Regex>, group: usize| {
        let found = pattern?.captures(hint)?.get(group)?;
        Some(found.range())
    };
    let places = [place(after, 2), place(before, 1)];
    match places.into_iter().flatten().min_by_key(|place| place.start) {
        Some(place) => format!("{}{}", &hint[..place.start], &hint[place.end..]),
        None => hint.to_owned(),
    }
}

/// `agent.i18n:t`, which answers in the language of the chat.
pub(super) async fn translated(near: &Live<'_>, key: &str, named: Value) -> Step<String> {
    near.other("hermes_cli.commands:t")
        .call_named("", [key], named)
        .await
}

async fn localized(near: &Live<'_>, key: &str, default: String) -> Step<String> {
    let value = translated(near, key, json!({})).await?;
    Ok(if value == key { default } else { value })
}

async fn category_label(near: &Live<'_>, category: String) -> Step<String> {
    let slugs = near.other("hermes_cli.commands:_CATEGORY_SLUGS");
    let slug: Option<String> = slugs.call("get", [&category]).await?;
    match slug.filter(|slug| !slug.is_empty()) {
        Some(slug) => localized(near, &format!("slash.category.{slug}"), category).await,
        None => Ok(category),
    }
}

/// The whole list, in its order.
pub(super) async fn all(near: &Live<'_>) -> Step<Vec<Command>> {
    let list = near.other("hermes_cli.commands:COMMAND_REGISTRY");
    let list: Vec<Record<Command>> = list.field("").await?;
    Ok(list.into_iter().map(|command| command.fields).collect())
}

/// The key of a name that a person typed. Telegram cannot send `-`, so `_` means the same.
fn normal(name: &str) -> String {
    let name = strip(name).trim_start_matches('/');
    name.to_lowercase().replace('_', "-")
}

async fn find<'a>(near: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    let table = near.other("hermes_cli.commands:_COMMAND_LOOKUP");
    table.make("get", [normal(name)]).await
}

fn registered_key<'a>(names: &'a [Value], name: &str) -> Option<&'a str> {
    let bare = strip(name).trim_start_matches('/');
    let keys = || names.iter().filter_map(Value::as_str);
    if let Some(same) = keys().find(|key| *key == bare) {
        return Some(same);
    }
    let hyphen = normal(bare);
    let folded: Vec<_> = keys().filter(|key| normal(key) == hyphen).collect();
    let spelled = |text: &str| folded.iter().find(|key| key.to_lowercase() == text);
    let same = spelled(&bare.to_lowercase()).or_else(|| spelled(&hyphen));
    same.or(folded.first()).copied()
}

/// What a person must type in place of an old command.
async fn retired(near: &Live<'_>, name: Option<&str>) -> Step<Option<String>> {
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let table = near.other("hermes_cli.commands:RETIRED_COMMANDS");
    table.call("get", [normal(name)]).await
}

async fn retired_notice(near: &Live<'_>, name: Option<&str>) -> Step<Option<String>> {
    let Some(new) = retired(near, name).await? else {
        return Ok(None);
    };
    let old = normal(name.unwrap_or_default());
    translated(near, "commands.retired", json!({"old": old, "new": new}))
        .await
        .map(Some)
}

async fn retired_notices(near: &Live<'_>) -> Step<Map<String, Value>> {
    let table = near.other("hermes_cli.commands:RETIRED_COMMANDS");
    let mut notices = Map::new();
    for (old, new) in table.field::<Map<String, Value>>("").await? {
        let notice = translated(near, "commands.retired", json!({"old": old, "new": new})).await?;
        notices.insert(format!("/{old}"), notice.into());
    }
    Ok(notices)
}

/// The commands of the terminal with their texts, for each group.
async fn by_category(near: &Live<'_>) -> Step<Map<String, Value>> {
    let mut groups = Map::new();
    for command in all(near).await? {
        if command.gateway_only {
            continue;
        }
        let mut entries = Map::new();
        let text = command.with_usage(near).await?;
        entries.insert(format!("/{}", command.name), text.into());
        for alias in &command.aliases.items {
            let named = json!({"description": command.describe(near).await?, "name": command.name});
            let text = translated(near, "slash.shared.alias_for", named).await?;
            entries.insert(format!("/{alias}"), text.into());
        }
        let group = groups.entry(command.category).or_insert_with(|| json!({}));
        if let Value::Object(group) = group {
            group.extend(entries);
        }
    }
    Ok(groups)
}

async fn is_known(near: &Live<'_>, name: Option<&str>) -> Step<bool> {
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Ok(false);
    };
    let known = near.other("hermes_cli.commands:GATEWAY_KNOWN_COMMANDS");
    if known.call("__contains__", [name]).await? {
        return Ok(true);
    }
    let of_plugins: Vec<Tuple<(String, String, String)>> = near
        .function("hermes_cli.commands:_iter_plugin_command_entries", ())
        .await?;
    Ok(of_plugins.iter().any(|Tuple { items }| items.0 == name))
}

async fn is_on_input(near: &Live<'_>, name: Option<&str>) -> Step<bool> {
    let is_known: bool = near
        .function("hermes_cli.commands:is_gateway_known_command", [name])
        .await?;
    Ok(is_known || retired(near, name).await?.is_some())
}

async fn ends_work(near: &Live<'_>, name: Option<&str>) -> Step<bool> {
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Ok(false);
    };
    let Some(command) = find(near, name).await? else {
        return Ok(false);
    };
    let policy: String = command.field("busy_policy").await?;
    Ok(policy == "interrupt_then_dispatch")
}

/// A command never waits in the queue of a chat that works: the text of a queued command would be thrown away.
async fn goes_through(near: &Live<'_>, name: Option<&str>) -> Step<bool> {
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Ok(false);
    };
    Ok(find(near, name).await?.is_some() || retired(near, Some(name)).await?.is_some())
}

/// The commands that a setting of `config.yaml` opens for the chat apps. Without a readable file there are none.
pub(super) async fn open_gates(near: &Live<'_>) -> Step<Vec<String>> {
    let mut gated = all(near).await?;
    gated.retain(|command| {
        command
            .gateway_config_gate
            .as_ref()
            .is_some_and(|gate| !gate.is_empty())
    });
    if gated.is_empty() {
        return Ok(Vec::new());
    }
    let config = near.function::<Value>("hermes_cli.config:read_raw_config", ());
    let Ok(config) = except(config.await)? else {
        return Ok(Vec::new());
    };
    let is_on = near.other("hermes_cli.commands:is_truthy_value");
    let mut open = Vec::new();
    for command in gated {
        let mut path = command
            .gateway_config_gate
            .as_deref()
            .unwrap_or_default()
            .split('.');
        let value = path.try_fold(&config, |value, name| value.get(name));
        if is_on
            .call_named("", [value], json!({"default": false}))
            .await?
        {
            open.push(command.name);
        }
    }
    Ok(open)
}

async fn help_lines(near: &Live<'_>, allowed: Option<Live<'_>>) -> Step<Vec<String>> {
    let open = near.function("hermes_cli.commands:_resolve_config_gates", ());
    let Set { items: open, .. } = open.await?;
    let allowed: Option<Vec<String>> = match allowed {
        Some(allowed) => Some(near.function("builtins:list", [allowed]).await?),
        None => None,
    };
    let may = |name: &String| {
        allowed
            .as_ref()
            .is_none_or(|allowed| allowed.contains(name))
    };
    let mut lines = Vec::new();
    for command in all(near).await? {
        if !command.is_available(near, Some(&open)).await? || !may(&command.name) {
            continue;
        }
        let hint = command.hint(allowed.as_deref());
        let space = if hint.is_empty() { "" } else { " " };
        let description = command.describe(near).await?;
        let aliases: Vec<_> = command
            .aliases
            .items
            .iter()
            .map(|name| format!("`/{name}`"))
            .collect();
        let note = if aliases.is_empty() {
            String::new()
        } else {
            translated(
                near,
                "slash.shared.alias_note",
                json!({"aliases": aliases.join(", ")}),
            )
            .await?
        };
        lines.push(format!(
            "`/{}{space}{hint}` -- {description}{note}",
            command.name
        ));
    }
    let Some(allowed) = allowed else {
        return Ok(lines);
    };
    let forms = near.other("hermes_cli.commands:FOLDED_PERMISSION_FORMS");
    for (key, form) in forms.field::<Map<String, Value>>("").await? {
        if allowed.contains(&key) {
            let home: String = near
                .function("hermes_cli.commands:display_hermes_home", ())
                .await?;
            let text =
                translated(near, &format!("slash.folded.{key}"), json!({"home": home})).await?;
            lines.push(format!("`{}` -- {text}", to_text(&form)));
        }
    }
    Ok(lines)
}

/// The name, the text and the hint of each command of a plugin.
pub(super) async fn of_plugins(near: &Live<'_>) -> Step<Vec<(String, String, String)>> {
    let commands = near.function("hermes_cli.plugins:get_plugin_commands", ());
    let Ok(commands) = except(commands.await)? else {
        return Ok(Vec::new());
    };
    let Value::Object(commands) = commands else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for (name, about) in commands {
        if about
            .as_object()
            .is_none_or(|about| about.contains_key("$ref"))
        {
            continue;
        }
        let description = match &about["description"] {
            text if is_true(text) => to_text(text),
            _ => {
                translated(
                    near,
                    "slash.shared.plugin_default_desc",
                    json!({"name": name}),
                )
                .await?
            }
        };
        let hint = strip(&text(&about["args_hint"])).to_owned();
        entries.push((name, description, hint));
    }
    Ok(entries)
}
