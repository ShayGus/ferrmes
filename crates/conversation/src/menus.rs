//! `hermes_cli.commands_platforms`: the commands that Telegram, Discord and Slack show in their menus.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use ferrmes_commands::function;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use crate::{
    commands::{Command, all, translated},
    loose::{text, to_text, whole},
    python::{first_letters, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{inner, plain},
        values::{HermesPath, Items, Record, Set, Tuple, is_true},
    },
    step::{Step, except, log_error, new},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "hermes_cli.commands_platforms:_gateway_available_commands",
        |call| { offered(&near(&call)).await }
    ),
    function!("hermes_cli.commands_platforms:_gateway_bundles", |call| {
        let bundles = scanned_bundles(&near(&call)).await;
        bundles.map(tuples)
    }),
    inner!(
        "hermes_cli.commands_platforms:_iter_gateway_skills",
        |call, platform: String| async {
            let skills = eligible(&near(call), &platform).await?;
            call.give_all(skills).await
        }
    ),
    function!(
        "hermes_cli.commands_platforms:_collect_gateway_skill_entries",
        |call| {
            let (app, letters) = (call.get("platform")?, call.get("desc_limit")?);
            collected(&near(&call), app, letters, call.get("max_slots")?).await
        }
    ),
    plain!(
        "hermes_cli.commands_platforms:_sanitized_rank",
        &[],
        |call, raw_names: Items<Value>| {
            let ranks = ranks(raw_names.0.iter().map(to_text)).into_iter();
            ranks
                .map(|(name, rank)| (name, json!(rank)))
                .collect::<Map<_, _>>()
        }
    ),
    plain!(
        "hermes_cli.commands_platforms:_requires_argument",
        &[],
        |call, args_hint: String| { needs_argument(&args_hint) }
    ),
    plain!(
        "hermes_cli.commands_platforms:_sanitize_telegram_name",
        &[],
        |call, raw: String| { telegram_name(&raw) }
    ),
    plain!(
        "hermes_cli.commands_platforms:_normalize_telegram_desc",
        &[],
        |call, desc: String| { telegram_text(&desc) }
    ),
    plain!(
        "hermes_cli.commands_platforms:_truncate_desc",
        &[],
        |call, desc: String, limit: usize| { short(&desc, limit) }
    ),
    plain!(
        "hermes_cli.commands_platforms:_clamp_command_names",
        &[],
        |call, entries: Vec<Items<Value>>, reserved: Set<String>| {
            let used = reserved.items.into_iter().collect();
            let named = entries.into_iter().filter_map(|Items(mut entry)| {
                let rest = entry.split_off(1);
                Some((entry.pop()?.as_str()?.to_owned(), rest))
            });
            let entries = clamped(named, used).into_iter().map(|(name, rest)| Tuple {
                items: [Value::from(name)]
                    .into_iter()
                    .chain(rest)
                    .collect::<Vec<_>>(),
            });
            entries.collect::<Vec<_>>()
        }
    ),
    function!(
        "hermes_cli.commands_platforms:telegram_bot_commands",
        |call| {
            telegram_commands(&near(&call), call.get("include_plugins")?)
                .await
                .map(tuples)
        }
    ),
    function!(
        "hermes_cli.commands_platforms:_telegram_command_menu_config",
        |call| { Menu::read(&near(&call)).await }
    ),
    function!(
        "hermes_cli.commands_platforms:telegram_menu_max_commands",
        |call| {
            let menu: Step<Menu> = ask(&near(&call), "_telegram_command_menu_config", ()).await;
            menu.map(|menu| menu.max_commands)
        }
    ),
    function!(
        "hermes_cli.commands_platforms:_prioritize_telegram_menu_candidates",
        |call| {
            let candidates: Vec<Tuple<Candidate>> = call.get("candidates")?;
            let candidates = candidates
                .into_iter()
                .map(|candidate| candidate.items)
                .collect();
            let sorted = sorted(&near(&call), candidates).await;
            sorted.map(tuples)
        }
    ),
    function!(
        "hermes_cli.commands_platforms:telegram_menu_commands",
        |call| {
            let limit: i64 = call.get("max_commands")?;
            let menu = telegram_menu(&near(&call), limit).await;
            menu.map(|(menu, hidden)| Tuple {
                items: (tuples(menu), hidden),
            })
        }
    ),
    function!(
        "hermes_cli.commands_platforms:discord_skill_commands_by_category",
        |call| {
            let reserved: Set<String> = call.get("reserved_names")?;
            discord_skills(&near(&call), reserved.items).await
        }
    ),
    plain!(
        "hermes_cli.commands_platforms:_sanitize_slack_name",
        &[],
        |call, raw: String| { slack_name(&raw) }
    ),
    function!(
        "hermes_cli.commands_platforms:slack_native_slashes",
        |call| {
            let slashes = slack_slashes(&near(&call)).await;
            slashes.map(tuples)
        }
    ),
    function!("hermes_cli.commands_platforms:slack_app_manifest", |call| {
        slack_manifest(&near(&call), call.get("request_url")?).await
    }),
    function!(
        "hermes_cli.commands_platforms:slack_subcommand_map",
        |call| { slack_names(&near(&call)).await }
    ),
];

/// The most letters of a command in Telegram and in Discord.
const NAME_LIMIT: usize = 32;

/// A line of the menu of Telegram: its name, its text, where it comes from, and the name before it was cut.
type Candidate = (String, String, String, String);

/// A command of a plugin or of a skill: its name, its text, its key, and the name before it was cut.
type Entry = (String, String, String, String);

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "hermes_cli.commands_platforms:COMMAND_REGISTRY")
}

fn tuples<T>(rows: impl IntoIterator<Item = T>) -> Vec<Tuple<T>> {
    rows.into_iter().map(|items| Tuple { items }).collect()
}

/// The commands of the list that a chat app offers. The settings are read one time.
async fn offered<'a>(near: &Live<'a>) -> Step<Vec<Option<Live<'a>>>> {
    let list = near.other("hermes_cli.commands_platforms:COMMAND_REGISTRY");
    let Set { items: open, .. } = ask(near, "_resolve_config_gates", ()).await?;
    let mut found = Vec::new();
    for (index, command) in all(near).await?.iter().enumerate() {
        if command.is_available(near, Some(&open)).await? {
            found.push(list.item(index).await?);
        }
    }
    Ok(found)
}

/// The commands of plugins, bundles and skills, and how many have no place. Those of plugins always have one.
async fn collected(
    near: &Live<'_>,
    app: String,
    letters: usize,
    places: Option<i64>,
) -> Step<Value> {
    let names = near.given("reserved_names");
    let reserved: Set<String> = names.field("").await?;
    let form = Names::of(near.given_or_none("sanitize_name")).await?;
    let want = Wanted {
        app,
        letters,
        names: form,
    };
    let mut found = entries(near, &want, reserved.items.into_iter().collect()).await?;
    names.call::<()>("update", [&found.reserved]).await?;
    let mut hidden = 0;
    if let Some(places) = places {
        let places = usize::try_from(places).unwrap_or_default();
        let free = places.saturating_sub(found.plugins.len());
        hidden = found.others.len().saturating_sub(free);
        found.others.truncate(free);
        found.plugins.truncate(places);
    }
    let all = found.plugins.into_iter().chain(found.others);
    Ok(json!(Tuple {
        items: (tuples(all), hidden)
    }))
}

/// What a function of this module gives. A test of Hermes can replace it.
async fn ask<T: DeserializeOwned>(near: &Live<'_>, name: &str, args: impl Serialize) -> Step<T> {
    near.function(&format!("hermes_cli.commands_platforms:{name}"), args)
        .await
}

/// The things that a generator of this module gives.
async fn ask_each<T: DeserializeOwned>(
    near: &Live<'_>,
    name: &str,
    args: impl Serialize,
) -> Step<Vec<T>> {
    let given = new(
        &format!("hermes_cli.commands_platforms:{name}"),
        args,
        json!({}),
    );
    let given: Vec<Tuple<T>> = near.function("builtins:list", [given]).await?;
    Ok(given.into_iter().map(|given| given.items).collect())
}

/// The commands of the list that a chat app offers.
async fn available(near: &Live<'_>) -> Step<Vec<Command>> {
    let commands: Vec<Record<Command>> = ask(near, "_gateway_available_commands", ()).await?;
    Ok(commands.into_iter().map(|command| command.fields).collect())
}

async fn of_plugins(near: &Live<'_>) -> Step<Vec<(String, String, String)>> {
    ask_each(near, "_iter_plugin_command_entries", ()).await
}

/// Whether the command says too little without a text after it.
fn needs_argument(hint: &str) -> bool {
    strip(hint).starts_with('<')
}

/// Telegram takes only `a-z`, `0-9` and `_`. A name that would lose letters is left out, because the short name would
/// not lead back to the command.
fn telegram_name(raw: &str) -> String {
    let lowered = raw.to_lowercase().replace('-', "_");
    let is_good = |letter: &char| matches!(letter, 'a'..='z' | '0'..='9' | '_');
    if lowered
        .chars()
        .any(|letter| !is_good(&letter) && letter.is_alphanumeric())
    {
        return String::new();
    }
    let parts = lowered
        .split('_')
        .map(|part| part.chars().filter(is_good).collect::<String>());
    parts
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// Telegram refuses a text with a long dash.
fn telegram_text(text: &str) -> String {
    text.replace(
        ['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}', '\u{2212}'],
        "-",
    )
}

fn short(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_owned()
    } else {
        format!("{}...", first_letters(text, limit.saturating_sub(3)))
    }
}

/// Cuts each name to 32 letters. When a name is there already, it gets a digit at its end, or it goes away.
fn clamped<T>(
    entries: impl IntoIterator<Item = (String, T)>,
    mut used: HashSet<String>,
) -> Vec<(String, T)> {
    let mut found = Vec::new();
    for (mut name, rest) in entries {
        if name.chars().count() > NAME_LIMIT {
            let cut = first_letters(&name, NAME_LIMIT).to_owned();
            let start = first_letters(&name, NAME_LIMIT - 1);
            let with_digit = (0..10).map(|digit| format!("{start}{digit}"));
            let Some(free) = [cut]
                .into_iter()
                .chain(with_digit)
                .find(|name| !used.contains(name))
            else {
                continue;
            };
            name = free;
        }
        if used.insert(name.clone()) {
            found.push((name, rest));
        }
    }
    found
}

async fn telegram_commands(near: &Live<'_>, with_plugins: bool) -> Step<Vec<(String, String)>> {
    let mut commands = Vec::new();
    for command in available(near).await? {
        let text = command.describe(near).await?;
        commands.push((command.name, text));
    }
    if with_plugins {
        let all = of_plugins(near).await?.into_iter();
        let all = all.filter(|(_, _, hint)| !needs_argument(hint));
        commands.extend(all.map(|(name, text, _)| (name, text)));
    }
    let named = commands
        .into_iter()
        .map(|(name, text)| (telegram_name(&name), telegram_text(&text)));
    Ok(named.filter(|(name, _)| !name.is_empty()).collect())
}

/// The settings `platforms.telegram.extra.command_menu`.
#[derive(Serialize, Deserialize)]
struct Menu {
    max_commands: i64,
    priority_mode: String,
    /// The commands that a person wants at the top.
    priority: Vec<String>,
}

impl Menu {
    async fn read(near: &Live<'_>) -> Step<Self> {
        let config = near.function::<Value>("hermes_cli.config:read_raw_config", ());
        let config = except(config.await)?.unwrap_or_default();
        let path = ["platforms", "telegram", "extra", "command_menu"];
        let menu = path.iter().try_fold(&config, |value, name| value.get(name));
        let menu = menu.unwrap_or(&Value::Null);
        let standard =
            near.other("hermes_cli.commands_platforms:_DEFAULT_TELEGRAM_MENU_MAX_COMMANDS");
        let size = match &menu["max_commands"] {
            size @ (Value::Bool(_) | Value::Number(_)) => whole(size),
            Value::String(size) if crate::python::integer(size).is_some() => {
                whole(&menu["max_commands"])
            }
            _ => standard.field("").await?,
        };
        let mode = text(&menu["priority_mode"]);
        let mode = strip(&mode).to_lowercase();
        let is_known = matches!(mode.as_str(), "prepend" | "append" | "replace");
        let first = match &menu["priority"] {
            Value::Array(names) => names.iter().map(to_text).collect(),
            Value::String(name) => vec![name.clone()],
            _ => Vec::new(),
        };
        Ok(Self {
            max_commands: size.clamp(1, 100),
            priority_mode: if is_known { mode } else { "prepend".to_owned() },
            priority: first
                .into_iter()
                .filter(|name| !strip(name).is_empty())
                .collect(),
        })
    }
}

fn ranks(names: impl IntoIterator<Item = String>) -> IndexMap<String, usize> {
    let mut ranks = IndexMap::new();
    for name in names {
        let name = telegram_name(&name);
        let next = ranks.len();
        if !name.is_empty() {
            ranks.entry(name).or_insert(next);
        }
    }
    ranks
}

/// Puts the commands that a person named, and the ones that Hermes finds important, to the top of the menu.
async fn sorted(near: &Live<'_>, mut candidates: Vec<Candidate>) -> Step<Vec<Candidate>> {
    let menu: Menu = ask(near, "_telegram_command_menu_config", ()).await?;
    let important = near.other("hermes_cli.commands_platforms:_TELEGRAM_MENU_PRIORITY");
    let important: Tuple<Vec<String>> = important.field("").await?;
    let (own, important) = (ranks(menu.priority), ranks(important.items));
    candidates.sort_by_cached_key(|(name, _, source, raw)| {
        let own = own.get(raw).or_else(|| own.get(name));
        let important = important.get(name).filter(|_| source == "core");
        let tiers = match menu.priority_mode.as_str() {
            "append" => [important, own],
            "replace" => [own, None],
            _ => [own, important],
        };
        let place = tiers
            .into_iter()
            .enumerate()
            .find_map(|(tier, rank)| Some((tier, *rank?)));
        place.unwrap_or((tiers.len(), 0))
    });
    Ok(candidates)
}

/// A skill that a chat app can offer: its key, what `get_skill_commands` says about it, and its folders below the
/// place of the skills.
type Skill = (String, Value, Tuple<Vec<String>>);

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

async fn eligible(near: &Live<'_>, app: &str) -> Step<Vec<Tuple<Skill>>> {
    let home: HermesPath = near.function("tools.skills_tool:_skills_dir", ()).await?;
    let disabled = near.other("agent.skill_utils:get_disabled_skill_names");
    let disabled = disabled.call_named("", (), json!({"platform": app}));
    let disabled = except(disabled.await)?.map_or_default(|names: Set<String>| names.items);
    let hub = resolved(&home.path.join(".hub"));
    let mut roots = vec![resolved(&home.path)];
    for name in [
        "agent.skill_utils:get_external_skills_dirs",
        "agent.skill_utils:get_project_skills_dirs",
    ] {
        let folders = except(
            near.function::<Vec<crate::rules::values::AnyPath>>(name, ())
                .await,
        )?;
        roots.extend(
            folders
                .into_iter()
                .flatten()
                .map(|folder| resolved(&folder.0)),
        );
    }
    let known: Map<String, Value> = near
        .function("agent.skill_commands:get_skill_commands", ())
        .await?;
    let mut known: Vec<_> = known.into_iter().collect();
    known.sort_by(|a, b| a.0.cmp(&b.0));
    let mut found = Vec::new();
    for (key, about) in known {
        let Some(file) = about["skill_md_path"]
            .as_str()
            .filter(|path| !path.is_empty())
        else {
            continue;
        };
        let file = resolved(Path::new(file));
        if file.starts_with(&hub) {
            continue;
        }
        let Some(root) = roots.iter().find(|root| file.starts_with(root)) else {
            continue;
        };
        let name = about["name"].as_str().unwrap_or_default();
        if disabled.iter().any(|disabled| disabled == name) {
            continue;
        }
        let folder = file
            .parent()
            .and_then(|folder| folder.strip_prefix(root).ok());
        let folders = folder.into_iter().flatten();
        let items = folders
            .map(|part| part.to_string_lossy().into_owned())
            .collect();
        found.push(Tuple {
            items: (key, about, Tuple { items }),
        });
    }
    Ok(found)
}

/// The bundles of skills in the order of their names. A folder that nobody can read must not hide the other commands.
async fn scanned_bundles(near: &Live<'_>) -> Step<Vec<(String, Value)>> {
    let bundles = near.function::<Map<String, Value>>("agent.skill_bundles:get_skill_bundles", ());
    match except(bundles.await)? {
        Ok(bundles) => {
            let mut bundles: Vec<_> = bundles.into_iter().collect();
            bundles.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(bundles)
        }
        Err(error) => {
            let text = "Skill bundles could not be scanned; omitting them from the command catalog";
            log_error(
                near,
                "hermes_cli.commands_platforms",
                "warning",
                text,
                &error,
            )
            .await?;
            Ok(Vec::new())
        }
    }
}

async fn bundles(near: &Live<'_>) -> Step<Vec<(String, Value)>> {
    let bundles: Vec<Tuple<_>> = ask(near, "_gateway_bundles", ()).await?;
    Ok(bundles.into_iter().map(|bundle| bundle.items).collect())
}

/// How the names of a menu get their form.
enum Names<'a> {
    Plain,
    Telegram,
    /// A function of the caller.
    Other(Live<'a>),
}

impl<'a> Names<'a> {
    async fn of(function: Option<Live<'a>>) -> Step<Self> {
        let Some(function) = function else {
            return Ok(Self::Plain);
        };
        let telegram = function.other("hermes_cli.commands_platforms:_sanitize_telegram_name");
        let is_telegram = function.same(&telegram).await?;
        Ok(if is_telegram {
            Self::Telegram
        } else {
            Self::Other(function)
        })
    }

    async fn form(&self, raw: String) -> Step<String> {
        match self {
            Self::Plain => Ok(raw),
            Self::Telegram => Ok(telegram_name(&raw)),
            Self::Other(function) => function.call("", [raw]).await,
        }
    }
}

/// What a menu needs from the commands of plugins, bundles and skills.
struct Wanted<'a> {
    app: String,
    /// The most letters of a text.
    letters: usize,
    names: Names<'a>,
}

/// The commands of plugins, and those of bundles and skills. `reserved` has the names of the plugins and bundles too.
struct Entries {
    plugins: Vec<Entry>,
    others: Vec<Entry>,
    reserved: Set<String>,
}

impl Wanted<'_> {
    /// The first row that is wrong ends the list, as in Hermes.
    async fn entries(
        &self,
        rows: impl Iterator<Item = (String, Value, String)>,
        reserved: &HashSet<String>,
    ) -> Vec<Entry> {
        let mut named = Vec::new();
        for (raw, about, key) in rows {
            let (Ok(name), Some(about)) = (self.names.form(raw).await, about.as_str()) else {
                break;
            };
            if !name.is_empty() {
                named.push((name.clone(), (short(about, self.letters), key, name)));
            }
        }
        let entries = clamped(named, reserved.clone()).into_iter();
        entries
            .map(|(name, (about, key, raw))| (name, about, key, raw))
            .collect()
    }
}

/// The row of a skill or of a bundle.
fn row(key: String, about: &Value) -> (String, Value, String) {
    let name = key.trim_start_matches('/').to_owned();
    let text = about.get("description");
    (name, text.cloned().unwrap_or_else(|| "".into()), key)
}

async fn entries(
    near: &Live<'_>,
    want: &Wanted<'_>,
    mut reserved: HashSet<String>,
) -> Step<Entries> {
    let commands =
        near.function::<Map<String, Value>>("hermes_cli.plugins:get_plugin_commands", ());
    let mut commands: Vec<_> = except(commands.await)?.into_iter().flatten().collect();
    commands.sort_by(|a, b| a.0.cmp(&b.0));
    let mut of_plugins = Vec::new();
    for (name, about) in commands {
        if want.app == "telegram" && needs_argument(&text(&about["args_hint"])) {
            continue;
        }
        let about = match &about["description"] {
            about if is_true(about) => about.clone(),
            _ => translated(near, "slash.shared.plugin_command_desc", json!({}))
                .await?
                .into(),
        };
        of_plugins.push((name, about, String::new()));
    }
    let plugins = want.entries(of_plugins.into_iter(), &reserved).await;
    reserved.extend(plugins.iter().map(|entry| entry.0.clone()));
    let bundles: Map<_, _> = bundles(near).await?.into_iter().collect();
    let of_bundles = bundles.iter().map(|(key, about)| row(key.clone(), about));
    let mut others = Vec::new();
    for entry in want.entries(of_bundles, &reserved).await {
        // The app sends the name of the menu. Only a name that leads back to its bundle may be there.
        let find = near.function(
            "agent.skill_commands:resolve_slash_key",
            (&entry.0, &bundles),
        );
        if find
            .await
            .is_ok_and(|key: Option<String>| key.as_ref() == Some(&entry.2))
        {
            others.push(entry);
        }
    }
    reserved.extend(others.iter().map(|entry| entry.0.clone()));
    let skills = except(ask_each::<Skill>(near, "_iter_gateway_skills", [&want.app]).await)?;
    let of_skills = skills
        .into_iter()
        .flatten()
        .map(|(key, about, _)| row(key, &about));
    others.extend(want.entries(of_skills, &reserved).await);
    let reserved = Set {
        items: reserved.into_iter().collect(),
        is_frozen: false,
    };
    Ok(Entries {
        plugins,
        others,
        reserved,
    })
}

/// The menu of Telegram, and how many commands have no place in it.
async fn telegram_menu(near: &Live<'_>, limit: i64) -> Step<(Vec<(String, String)>, usize)> {
    let own = near.other("hermes_cli.commands_platforms:telegram_bot_commands");
    let own = own.call_named("", (), json!({"include_plugins": false}));
    let own: Vec<Tuple<(String, String)>> = own.await?;
    let mut reserved: HashSet<_> = own.iter().map(|command| command.items.0.clone()).collect();
    let retired = near.other("hermes_cli.commands_platforms:RETIRED_COMMANDS");
    let retired: Map<String, Value> = retired.field("").await?;
    reserved.extend(retired.iter().map(|(name, _)| telegram_name(name)));
    for command in all(near).await? {
        if !command.cli_only
            || command
                .gateway_config_gate
                .is_some_and(|gate| !gate.is_empty())
        {
            reserved.extend(command.aliases.items.iter().map(|name| telegram_name(name)));
        }
    }
    let want = Wanted {
        app: "telegram".to_owned(),
        letters: 40,
        names: Names::Telegram,
    };
    let entries = entries(near, &want, reserved).await?;
    let own = own.into_iter().map(
        |Tuple {
             items: (name, text),
         }| { (name.clone(), text, "core".to_owned(), name) },
    );
    let others = entries
        .plugins
        .into_iter()
        .chain(entries.others)
        .map(|(name, text, key, raw)| {
            let source = if key.is_empty() { "plugin" } else { "skill" };
            (name, text, source.to_owned(), raw)
        });
    let mut menu = sorted(near, own.chain(others).collect()).await?;
    let hidden = menu.split_off(menu.len().min(usize::try_from(limit).unwrap_or_default()));
    let menu = menu
        .into_iter()
        .map(|(name, text, ..)| (name, telegram_text(&text)));
    Ok((menu.collect(), hidden.len()))
}

/// The skills for the command `/skill` of Discord: those in a folder with other skills, the others, and how many have
/// a name that is there already.
async fn discord_skills(near: &Live<'_>, reserved: Vec<String>) -> Step<Value> {
    let mut used: HashMap<String, Option<String>> =
        reserved.into_iter().map(|name| (name, None)).collect();
    let (mut groups, mut others, mut hidden) = (Map::new(), Vec::new(), 0);
    let none = || Tuple { items: Vec::new() };
    let bundles = bundles(near).await?.into_iter();
    let bundles = bundles.map(|(key, about)| (key, about, none()));
    let skills = except(ask_each::<Skill>(near, "_iter_gateway_skills", ["discord"]).await)?;
    let logger = near.other("hermes_cli.commands_platforms:logger");
    for (key, about, Tuple { items: folders }) in bundles.chain(skills.into_iter().flatten()) {
        let name = first_letters(key.trim_start_matches('/'), NAME_LIMIT).to_owned();
        match used.get(&name) {
            Some(None) => {
                let text = "Discord /skill: %r (from %r) collides on its 32-char clamp with a reserved gateway \
                            command name %r — the skill will not appear in the /skill autocomplete. Rename the \
                            skill's frontmatter ``name:`` to differ in its first 32 chars.";
                logger
                    .call::<()>("warning", (text, &name, &key, &name))
                    .await?;
                hidden += 1;
                continue;
            }
            Some(Some(prior)) => {
                let text = "Discord /skill: %r and %r both clamp to %r on Discord's 32-char command-name limit — \
                            only %r will appear in the /skill autocomplete. Rename one skill's frontmatter \
                            ``name:`` to differ in its first 32 chars.";
                logger
                    .call::<()>("warning", (text, prior, &key, &name, prior))
                    .await?;
                hidden += 1;
                continue;
            }
            None => {}
        }
        used.insert(name.clone(), Some(key.clone()));
        let Some(text) = about.get("description").map_or(Some(""), Value::as_str) else {
            break;
        };
        let text = short(text, 100);
        let entry = json!(Tuple {
            items: (name, text, key)
        });
        match folders.first().filter(|_| folders.len() >= 2) {
            Some(group) => {
                let group = groups.entry(group).or_insert_with(|| json!([]));
                if let Value::Array(group) = group {
                    group.push(entry);
                }
            }
            None => others.push(entry),
        }
    }
    Ok(json!(Tuple {
        items: (groups, others, hidden)
    }))
}

fn slack_name(raw: &str) -> String {
    let lowered = raw.to_lowercase();
    let good = lowered
        .chars()
        .filter(|letter| matches!(letter, 'a'..='z' | '0'..='9' | '_' | '-'));
    let name: String = good.collect();
    first_letters(name.trim_matches(['-', '_']), NAME_LIMIT).to_owned()
}

/// The name, the text and the hint of each command that Slack shows. `/hermes` takes all the others.
async fn slack_slashes(near: &Live<'_>) -> Step<Vec<(String, String, String)>> {
    let available = available(near).await?;
    let mut wanted = Vec::new();
    for command in &available {
        wanted.push((
            command.name.clone(),
            command.describe(near).await?,
            command.args_hint.clone(),
        ));
    }
    for command in &available {
        for alias in &command.aliases.items {
            let named = json!({"name": command.name, "description": command.describe(near).await?});
            let text = translated(near, "slash.shared.slack_alias_for", named).await?;
            wanted.push((alias.clone(), text, command.args_hint.clone()));
        }
    }
    wanted.extend(of_plugins(near).await?);
    let set = async |name: &str| {
        let names = near.other(&format!("hermes_cli.commands_platforms:{name}"));
        names
            .field::<Set<String>>("")
            .await
            .map(|names| names.items)
    };
    let mut seen = set("_SLACK_RESERVED_COMMANDS").await?;
    seen.extend(set("_SLACK_VIA_HERMES_ONLY").await?);
    let limit = near.other("hermes_cli.commands_platforms:_SLACK_MAX_SLASH_COMMANDS");
    let limit: usize = limit.field("").await?;
    let text = translated(near, "slash.hermes.description", json!({})).await?;
    let mut entries = vec![("hermes".to_owned(), text, "[subcommand] [args]".to_owned())];
    seen.push("hermes".to_owned());
    for (name, text, hint) in wanted {
        let name = slack_name(&name);
        if name.is_empty() || seen.contains(&name) || entries.len() >= limit {
            continue;
        }
        seen.push(name.clone());
        entries.push((
            name,
            first_letters(&text, 140).to_owned(),
            first_letters(&hint, 100).to_owned(),
        ));
    }
    Ok(entries)
}

async fn slack_manifest(near: &Live<'_>, address: String) -> Step<Value> {
    let mut slashes = Vec::new();
    for (name, text, hint) in slack_slashes(near).await? {
        let text = if text.is_empty() {
            translated(
                near,
                "slash.shared.plugin_default_desc",
                json!({"name": name}),
            )
            .await?
        } else {
            text
        };
        let mut entry = json!({"command": format!("/{name}"), "description": text, "should_escape": false, "url": address});
        if !hint.is_empty() {
            entry["usage_hint"] = hint.into();
        }
        slashes.push(entry);
    }
    Ok(json!({"features": {"slash_commands": slashes}}))
}

/// What a person can write after `/hermes` in Slack, also the names of plugins and old names.
async fn slack_names(near: &Live<'_>) -> Step<Map<String, Value>> {
    let mut names = Map::new();
    for command in available(near).await? {
        names.extend(
            command
                .names()
                .map(|name| (name.to_owned(), json!(format!("/{name}")))),
        );
    }
    let retired = near.other("hermes_cli.commands_platforms:RETIRED_COMMANDS");
    let retired: Map<String, Value> = retired.field("").await?;
    let of_plugins = of_plugins(near).await?.into_iter().map(|(name, ..)| name);
    for name in of_plugins.chain(retired.into_iter().map(|(name, _)| name)) {
        let path = format!("/{name}");
        names.entry(name).or_insert_with(|| path.into());
    }
    Ok(names)
}
