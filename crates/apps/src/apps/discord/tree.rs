//! The commands that the bot gives to Discord: the own ones of the bot, the others of Hermes, those of plugins, and
//! `/skill` with a list to choose from.

use std::collections::{HashMap, HashSet};

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE, say,
    tasks::{inner as make_inner, is_on, set_all},
};
use crate::{
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Items, Object, Set, Tuple},
    },
};

/// Discord takes 100 commands. `/skill` has one of these places.
const MOST_COMMANDS: usize = 100;
/// The longest text of a command or of one of its choices.
const TEXT: usize = 100;
/// The most choices that a list shows while a person writes.
const CHOICES: usize = 25;

const PROXY: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter._slash_proxy.<locals>._handler";
const THREAD: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter._register_thread_slash.<locals>.slash_thread";
const SKILL: &str = "plugins.platforms.discord.adapter:DiscordAdapter._register_skill_group.<locals>._skill_handler";
const FIND_SKILL: &str = "plugins.platforms.discord.adapter:DiscordAdapter._register_skill_group.<locals>._autocomplete_name";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._slash_proxy",
        |call| {
            let me = Live::argument(&call, "self");
            proxy(&me).await.map(|handler| json!(handler))
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._slash_proxy.<locals>._handler",
        |call| async {
            let me = Live::argument(call, "self");
            let names: Vec<String> = me.given("names").field("").await?;
            let mut named = Vec::new();
            for name in names {
                let value: Value = me.given(&name).field("").await?;
                named.push((name, value));
            }
            let text = filled(&me.given("template").field::<String>("").await?, &named);
            let text = if me.given("strip").is_true().await? {
                strip(&text)
            } else {
                &text
            };
            let mut given = vec![json!(me.given("interaction")), text.into()];
            given.extend(me.given_or_none("followup").map(|after| json!(after)));
            me.call::<IgnoredAny>("_run_simple_slash", given)
                .await
                .map(drop)
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_thread_slash",
        |call| add_thread_command(&Live::argument(&call, "self")).await
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_thread_slash.<locals>.slash_thread",
        |call| async {
            let me = Live::argument(call, "self");
            let or = |name: &str, other: Value| {
                me.given_or_none(name).map_or(other, |value| json!(value))
            };
            let given = (
                me.given("interaction"),
                me.given("name"),
                or("message", "".into()),
                or("auto_archive_duration", 1440.into()),
            );
            me.call::<IgnoredAny>("_handle_thread_create_slash", given)
                .await
                .map(drop)
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_slash_commands",
        |call| add_commands(&Live::argument(&call, "self")).await
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_skill_group",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                // The other commands must still work when this one does not.
                if let Err(error) = except(add_skills(&me, &me.given("tree")).await)? {
                    let name: String = me.field("name").await?;
                    let problem = error.text();
                    tracing::warn!("[{name}] Failed to register /skill command: {problem}");
                }
                Step::Ok(())
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_skill_group.<locals>._autocomplete_name",
        |call| async {
            let me = Live::argument(call, "self");
            let written: Option<String> = me.given("current").field("").await?;
            find_skills(&me, &written.unwrap_or_default()).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._register_skill_group.<locals>._skill_handler",
        |call| async {
            let me = Live::argument(call, "self");
            let press = me.given("interaction");
            if !me
                .part_of("_check_slash_authorization", (&press, "/skill"))
                .await?
                .is_true()
                .await?
            {
                return Ok(());
            }
            let name: Value = me.given("name").field("").await?;
            let more: Option<Value> = match me.given_or_none("args") {
                Some(more) => more.field("").await?,
                None => None,
            };
            let mut skills: HashMap<String, Tuple<(Value, String)>> =
                me.field("_skill_lookup").await?;
            let Some(Tuple { items: (_, key) }) = skills.remove(&str_of(&name)) else {
                let text = say(
                    &me,
                    "platform.discord.command.skill.unknown",
                    json!({"name": name}),
                )
                .await?;
                return press
                    .call_named::<IgnoredAny>(
                        "response.send_message",
                        [text],
                        json!({"ephemeral": true}),
                    )
                    .await
                    .map(drop);
            };
            let more = more.map_or_default(|more| str_of(&more));
            let line = format!("{key} {more}");
            me.call::<IgnoredAny>("_run_simple_slash", (press, strip(&line)))
                .await
                .map(drop)
        }
    ),
];

/// `template.format(**named)`, for templates that only have names in them.
fn filled(template: &str, named: &[(String, Value)]) -> String {
    let mut text = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        text += before;
        let (name, after) = after.split_once('}').unwrap_or((after, ""));
        if let Some((_, value)) = named.iter().find(|(known, _)| known == name) {
            text += &str_of(value);
        }
        rest = after;
    }
    text + rest
}

/// `inspect.Parameter(name, POSITIONAL_OR_KEYWORD, ..)`.
fn parameter(name: &str, kind: Value, default: Option<Value>) -> Value {
    let mut named = json!({"annotation": kind});
    if let Some(default) = default {
        named["default"] = default;
    }
    let place = Object::name("inspect:Parameter.POSITIONAL_OR_KEYWORD");
    new("inspect:Parameter", (name, place), named)
}

/// Discord reads the arguments of a command from its function.
async fn take_arguments(handler: &Live<'_>, arguments: Vec<Value>) -> Step<()> {
    let press = Object::name(&format!("{HERE}discord.Interaction"));
    let mut all = vec![parameter("interaction", json!(press), None)];
    all.extend(arguments);
    handler
        .set("__signature__", new("inspect:Signature", [all], json!({})))
        .await
}

/// Puts a decorator of `discord.app_commands` around the function.
async fn decorated<'a>(handler: Live<'a>, name: &str, named: Value) -> Step<Live<'a>> {
    handler
        .other(&format!("{HERE}discord.app_commands.{name}"))
        .part_of_named("", (), named)
        .await?
        .part_of("", [handler])
        .await
}

fn choice(name: impl Into<Value>, value: Value) -> Value {
    let named = json!({"name": name.into(), "value": value});
    new(&format!("{HERE}discord.app_commands.Choice"), (), named)
}

/// The function behind most commands. It writes the command as a text, such as `/model gpt`, and runs it.
async fn proxy<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    let args = me.given("args");
    let (mut names, mut parameters) = (Vec::new(), Vec::new());
    let (mut texts, mut choices) = (Map::new(), Map::new());
    for index in 0..args.length().await? {
        let Some(argument) = args.item(index).await? else {
            continue;
        };
        let name: String = argument.value(0).await?;
        let default = argument.item(2).await?;
        let must = match &default {
            Some(default) => default.same(&me.other(&format!("{HERE}_REQUIRED"))).await?,
            None => false,
        };
        let default = (!must).then(|| json!(default));
        parameters.push(parameter(&name, json!(argument.item(1).await?), default));
        texts.insert(name.clone(), argument.value(3).await?);
        let known: Option<Items<Tuple<(Value, Value)>>> = argument.value(4).await?;
        if let Some(Items(known)) = known.filter(|known| !known.0.is_empty()) {
            let known = known.into_iter().map(
                |Tuple {
                     items: (label, value),
                 }| choice(label, value),
            );
            choices.insert(name.clone(), known.collect());
        }
        names.push(name);
    }
    let known = json!({
        "self": me, "template": me.given("template"), "followup": me.given("followup"),
        "strip": me.given("strip"), "names": names,
    });
    let mut handler = make_inner(me, PROXY, known, &["interaction"]).await?;
    let (start, name): (String, String) = (
        me.given("prefix").field("").await?,
        me.given("name").field("").await?,
    );
    let name = if name == "bg" { "background" } else { &name };
    let name = format!("{start}{}", name.replace('-', "_"));
    handler.set("__name__", name).await?;
    take_arguments(&handler, parameters).await?;
    if !texts.is_empty() {
        handler = decorated(handler, "describe", texts.into()).await?;
    }
    if !choices.is_empty() {
        handler = decorated(handler, "choices", choices.into()).await?;
    }
    Ok(handler)
}

/// A text of the bot, cut to what a command takes.
async fn text(me: &Live<'_>, key: &str, named: Value) -> Step<Value> {
    me.other(&format!("{HERE}_t_discord"))
        .call_named("", (key, TEXT), named)
        .await
}

/// `/thread` answers later than the others, because Discord makes the thread first.
async fn add_thread_command(me: &Live<'_>) -> Step<()> {
    let handler = make_inner(me, THREAD, json!({"self": me}), &["interaction"]).await?;
    let (string, number) = (Object::name("builtins:str"), Object::name("builtins:int"));
    let arguments = vec![
        parameter("name", json!(string), None),
        parameter("message", json!(string), Some("".into())),
        parameter("auto_archive_duration", json!(number), Some(1440.into())),
    ];
    take_arguments(&handler, arguments).await?;
    let word = async |name: &str| {
        let key = format!("platform.discord.command.thread.arg_{name}");
        text(me, &key, json!({})).await
    };
    let texts = json!({
        "name": word("name").await?, "message": word("message").await?,
        "auto_archive_duration": word("auto_archive").await?,
    });
    let handler = decorated(handler, "describe", texts).await?;
    let named = json!({"name": me.given("name"), "description": me.given("description")});
    let command = me.given("tree").part_of_named("command", (), named).await?;
    command.part_of("", [handler]).await.map(drop)
}

async fn names_of(tree: &Live<'_>) -> Step<Vec<String>> {
    let commands = tree.part_of("get_commands", ()).await?;
    let commands = tree.other("builtins:list").part_of("", [commands]).await?;
    let mut names = Vec::new();
    for index in 0..commands.length().await? {
        if let Some(command) = commands.item(index).await? {
            names.push(command.field("name").await?);
        }
    }
    Ok(names)
}

/// The commands that Discord does not have yet, and those that did not fit.
struct More {
    known: HashSet<String>,
    left_out: usize,
}

impl More {
    async fn add(
        &mut self,
        me: &Live<'_>,
        tree: &Live<'_>,
        (name, about, hint): (String, String, String),
    ) -> Step<()> {
        let short: String = name.to_lowercase().chars().take(32).collect();
        if self.known.contains(&short) {
            return Ok(());
        }
        // Discord refuses all commands when there is one too many.
        if self.known.len() >= MOST_COMMANDS - 1 {
            self.left_out += 1;
            return Ok(());
        }
        let (args, template) = if hint.is_empty() {
            (
                json!(Tuple::<Vec<Value>> { items: Vec::new() }),
                format!("/{name}"),
            )
        } else {
            let key = "platform.discord.command.auto_args_description";
            let about = text(me, key, json!({"args_hint": hint})).await?;
            let string = json!(Object::name("builtins:str"));
            let argument = Tuple {
                items: vec!["args".into(), string, "".into(), about, Value::Null],
            };
            (
                json!(Tuple {
                    items: vec![argument]
                }),
                format!("/{name} {{args}}"),
            )
        };
        let about = if about.is_empty() {
            let key = "platform.discord.command.auto_description_fallback";
            say(me, key, json!({"name": name})).await?
        } else {
            about
        };
        let cut = format!("{HERE}_truncate_discord_component_text");
        let about: Value = me.function(&cut, (about, TEXT)).await?;
        let named = json!({"strip": !hint.is_empty(), "prefix": "auto_slash_"});
        let handler = me
            .part_of_named("_slash_proxy", (&name, args, template, None::<()>), named)
            .await?;
        let named = json!({"name": short, "description": about, "callback": handler});
        let command = me
            .other(&format!("{HERE}discord.app_commands.Command"))
            .part_of_named("", (), named)
            .await?;
        // Two commands can have the same name.
        if except(tree.call::<IgnoredAny>("add_command", [command]).await)?.is_ok() {
            self.known.insert(short);
        }
        Ok(())
    }
}

/// The commands of Hermes that the bot has no own entry for.
async fn add_others(me: &Live<'_>, tree: &Live<'_>, more: &mut More) -> Step<()> {
    let all = me.other("hermes_cli.commands:COMMAND_REGISTRY");
    if let Ok(names) = except(names_of(tree).await)? {
        more.known = names.into_iter().collect();
    }
    let switches = me
        .other("hermes_cli.commands:_resolve_config_gates")
        .part_of("", ())
        .await?;
    for index in 0..all.length().await? {
        let Some(command) = all.item(index).await? else {
            continue;
        };
        let is_on = me
            .other("hermes_cli.commands:_is_gateway_available")
            .part_of("", (&command, &switches))
            .await?;
        if is_on.is_true().await? {
            let word = async |name: &str| {
                let word: Option<String> = command.field(name).await?;
                Step::Ok(word.unwrap_or_default())
            };
            let about = (
                word("name").await?,
                word("description").await?,
                word("args_hint").await?,
            );
            more.add(me, tree, about).await?;
        }
    }
    let count = more.known.len();
    tracing::debug!("Discord auto-registered {count} commands from COMMAND_REGISTRY");
    Ok(())
}

async fn add_commands(me: &Live<'_>) -> Step<()> {
    if !is_on(me, "_client").await? {
        return Ok(());
    }
    let tree = me.part("_client.tree").await?;
    let own = me
        .other(&format!("{HERE}_native_slash_commands"))
        .part_of("", ())
        .await?;
    for index in 0..own.length().await? {
        let Some(command) = own.item(index).await? else {
            continue;
        };
        let (name, about): (String, Value) = (command.value(0).await?, command.value(1).await?);
        let Some(template) = command.item(3).await? else {
            me.call::<IgnoredAny>("_register_thread_slash", (&tree, name, about))
                .await?;
            continue;
        };
        let given = (
            &name,
            command.item(2).await?,
            template,
            command.item(4).await?,
        );
        // `/insights` has a number after the name, and an empty text there is no problem.
        let named = json!({"strip": name != "insights"});
        let handler = me.part_of_named("_slash_proxy", given, named).await?;
        let named = json!({"name": name, "description": about});
        let command = tree.part_of_named("command", (), named).await?;
        command.part_of("", [handler]).await?;
    }
    let mut more = More {
        known: HashSet::new(),
        left_out: 0,
    };
    if let Err(error) = except(add_others(me, &tree, &mut more).await)? {
        let problem = error.text();
        tracing::warn!("Discord auto-register from COMMAND_REGISTRY failed: {problem}");
    }
    let of_plugins = async {
        let entries = me
            .other("hermes_cli.commands:_iter_plugin_command_entries")
            .part_of("", ())
            .await?;
        let entries: Vec<Tuple<(String, Option<String>, Option<String>)>> =
            me.function("builtins:list", [entries]).await?;
        for Tuple {
            items: (name, about, hint),
        } in entries
        {
            let about = (name, about.unwrap_or_default(), hint.unwrap_or_default());
            more.add(me, &tree, about).await?;
        }
        Step::Ok(())
    };
    if let Err(error) = except(of_plugins.await)? {
        let problem = error.text();
        tracing::warn!("Discord auto-register from plugin commands failed: {problem}");
    }
    me.call::<IgnoredAny>("_register_skill_group", [&tree])
        .await?;
    if more.left_out > 0 {
        let (name, count): (String, usize) = (me.field("name").await?, more.left_out);
        tracing::warn!(
            "[{name}] Reached Discord's limit of {MOST_COMMANDS} slash commands; skipped {count} lower-priority command(s) to keep the command sync working. Disable slash commands you don't need or trim installed plugins to surface them all."
        );
    }
    let hides: String = me
        .function(
            &format!("{HERE}_scoped_gate_env"),
            ("DISCORD_HIDE_SLASH_COMMANDS", "false"),
        )
        .await?;
    if ["true", "1", "yes", "on"].contains(&hides.to_lowercase().as_str()) {
        me.call::<IgnoredAny>("_apply_owner_only_visibility", [tree])
            .await?;
    }
    Ok(())
}

/// All skills are behind one command, so they take one of the 100 places. Discord asks for the names while the person
/// writes.
async fn add_skills(me: &Live<'_>, tree: &Live<'_>) -> Step<()> {
    let names = except(names_of(tree).await)?.unwrap_or_default();
    set_all(
        me,
        &[
            ("_skill_entries", json!([])),
            ("_skill_lookup", json!({})),
            (
                "_skill_group_reserved_names",
                json!(Set {
                    items: names,
                    is_frozen: false
                }),
            ),
        ],
    )
    .await?;
    me.call::<IgnoredAny>("_refresh_skill_catalog_state", ())
        .await?;
    let count = me.part("_skill_entries").await?.length().await?;
    if count == 0 {
        return Ok(());
    }
    let known = || json!({"self": me});
    let find = make_inner(me, FIND_SKILL, known(), &["interaction", "current"]).await?;
    let handler = make_inner(me, SKILL, known(), &["interaction"]).await?;
    let string = Object::name("builtins:str");
    let arguments = vec![
        parameter("name", json!(string), None),
        parameter("args", json!(string), Some("".into())),
    ];
    take_arguments(&handler, arguments).await?;
    let handler = decorated(handler, "autocomplete", json!({"name": find})).await?;
    let word = async |name: &str| {
        let key = format!("platform.discord.command.skill.{name}");
        text(me, &key, json!({})).await
    };
    let texts = json!({"name": word("arg_name").await?, "args": word("arg_args").await?});
    let handler = decorated(handler, "describe", texts).await?;
    let named = json!({
        "name": "skill", "description": word("description").await?, "callback": handler,
    });
    let command = new(&format!("{HERE}discord.app_commands.Command"), (), named);
    tree.call::<IgnoredAny>("add_command", [command]).await?;
    let (name, hidden): (String, Value) = (
        me.field("name").await?,
        me.field("_skill_group_hidden_count").await?,
    );
    tracing::info!("[{name}] Registered /skill command with {count} skill(s) via autocomplete");
    if is_true(&hidden) {
        let hidden = str_of(&hidden);
        tracing::info!("[{name}] {hidden} skill(s) filtered out of /skill (name clamp / reserved)");
    }
    Ok(())
}

/// The skills with this text in the name or the description. A person who may not run them sees none.
async fn find_skills(me: &Live<'_>, written: &str) -> Step<Vec<Value>> {
    let check = me
        .part_of("_evaluate_slash_authorization", [me.given("interaction")])
        .await;
    let may = match except(check)? {
        Ok(answer) => match answer.item(0).await? {
            Some(may) => may.is_true().await?,
            None => false,
        },
        Err(_) => false,
    };
    if !may {
        return Ok(Vec::new());
    }
    let written = strip(written).to_lowercase();
    let skills: Vec<Tuple<(String, Option<String>, Value)>> = me.field("_skill_entries").await?;
    let fits = |text: &str| text.to_lowercase().contains(&written);
    let found = skills.into_iter().filter_map(
        |Tuple {
             items: (name, about, _),
         }| {
            let about = about.unwrap_or_default();
            if !fits(&name) && !fits(&about) {
                return None;
            }
            let mut label = if about.is_empty() {
                name.clone()
            } else {
                format!("{name} — {about}")
            };
            if label.chars().count() > TEXT {
                label = label.chars().take(TEXT - 3).collect::<String>() + "...";
            }
            Some(choice(label, name.into()))
        },
    );
    Ok(found.take(CHOICES).collect())
}
