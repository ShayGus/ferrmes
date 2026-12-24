//! The slash commands of the bot: what Discord shows for them, and what runs when somebody uses one.

use crate::{
    client::Core,
    error::{Error, Result},
    interaction::Interaction,
    model::Cell,
};
use ferrmes_objects as objects;
use futures_util::future::BoxFuture;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::{Arc, LazyLock, PoisonError, RwLock, Weak};

const MOST: usize = 100;

/// Something that somebody can write after a command.
#[derive(Clone, Default)]
pub struct Parameter {
    pub name: String,
    pub description: String,
    /// A whole number in place of a text.
    pub is_number: bool,
    /// What it is when nobody gives it. `None`: somebody must give it.
    pub default: Option<Value>,
    /// The labels and values from which one can choose.
    pub choices: Vec<(String, Value)>,
    /// Finds what one can choose while somebody types.
    pub complete: Option<Complete>,
}

pub type Complete = Arc<
    dyn Fn(Arc<Interaction>, String) -> BoxFuture<'static, objects::Result<Vec<(String, Value)>>>
        + Send
        + Sync,
>;

/// What a command does, with the values of its parameters.
pub type Run = Arc<
    dyn Fn(Arc<Interaction>, Map<String, Value>) -> BoxFuture<'static, objects::Result<()>>
        + Send
        + Sync,
>;

pub struct Command {
    pub name: String,
    pub description: String,
    pub parameters: Vec<Parameter>,
    pub run: Run,
    /// The rights that a member needs to see the command. 0 is for the owners only.
    pub needed_rights: Cell<Option<u64>>,
}

/// An error of a command, with its class in `discord.app_commands.errors`.
fn wrong(class: &str, text: String) -> objects::Error {
    objects::Error::new(&format!("discord.app_commands.errors:{class}"), text)
}

impl Command {
    pub fn new(
        name: &str,
        description: &str,
        parameters: Vec<Parameter>,
        run: Run,
    ) -> objects::Result<Arc<Self>> {
        static NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
            Regex::new(r"^[-_\w\u{e31}-\u{e3a}\u{e47}-\u{e4e}\u{900}-\u{97f}]{1,32}$").ok()
        });
        let quoted = objects::Val::from(name).repr();
        let is_known = |name| NAME.as_ref().is_some_and(|pattern| pattern.is_match(name));
        if !is_known(name) {
            let text = "must be between 1-32 characters and contain only lower-case letters, numbers, hyphens, or underscores.";
            return Err(objects::Error::new(
                "builtins:ValueError",
                format!("{quoted} {text}"),
            ));
        }
        if name.to_lowercase() != name {
            return Err(objects::Error::new(
                "builtins:ValueError",
                format!("{quoted} must be all lower-case"),
            ));
        }
        Ok(Arc::new(Self {
            name: name.to_owned(),
            description: description.to_owned(),
            parameters,
            run,
            needed_rights: Cell::default(),
        }))
    }

    /// What Discord gets, in the order of `discord.py`.
    pub fn to_json(&self, tree: &Tree) -> Value {
        let option = |parameter: &Parameter| {
            let mut data = json!({
                "type": if parameter.is_number { 4 } else { 3 },
                "name": parameter.name,
                "description": parameter.description,
                "required": parameter.default.is_none(),
            });
            if !parameter.choices.is_empty() {
                data["choices"] = parameter
                    .choices
                    .iter()
                    .map(|(name, value)| json!({"name": name, "value": value}))
                    .collect();
            }
            if parameter.complete.is_some() {
                data["autocomplete"] = true.into();
            }
            data
        };
        let options: Vec<_> = self.parameters.iter().map(option).collect();
        json!({
            "name": self.name,
            "description": self.description,
            "type": 1,
            "options": options,
            "nsfw": false,
            "dm_permission": true,
            "default_member_permissions": self.needed_rights.get(),
            "contexts": tree.contexts.get(),
            "integration_types": tree.installs.get(),
        })
    }

    fn mismatch(&self) -> objects::Error {
        let name = objects::Val::from(self.name.as_str()).repr();
        wrong(
            "CommandSignatureMismatch",
            format!(
                "The signature for command {name} is different from the one provided by Discord. This can happen because either your code is out of date or you have not synced the commands with Discord, causing the mismatch in data. It is recommended to sync the command tree to fix this issue."
            ),
        )
    }

    /// The values of all parameters, with the defaults.
    fn arguments(&self, given: &Map<String, Value>) -> objects::Result<Map<String, Value>> {
        let argument = |parameter: &Parameter| {
            let value = given.get(&parameter.name).or(parameter.default.as_ref());
            Ok((
                parameter.name.clone(),
                value.ok_or_else(|| self.mismatch())?.clone(),
            ))
        };
        self.parameters.iter().map(argument).collect()
    }

    async fn complete(&self, interaction: &Arc<Interaction>) -> objects::Result<()> {
        let options = interaction.data["options"].as_array();
        let focused = options
            .into_iter()
            .flatten()
            .find(|option| option["focused"].as_bool() == Some(true));
        let name = focused.and_then(|option| option["name"].as_str()).ok_or_else(|| {
            wrong("AppCommandError", "This should not happen, but there is no focused element. This is a Discord bug.".to_owned())
        })?;
        let parameter = self
            .parameters
            .iter()
            .find(|parameter| parameter.name == name);
        let complete = parameter
            .and_then(|parameter| parameter.complete.clone())
            .ok_or_else(|| self.mismatch())?;
        let typed = match focused.map(|option| &option["value"]) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        let choices = complete(Arc::clone(interaction), typed).await?;
        if !interaction.is_answered() {
            interaction.offer(&choices).await?;
        }
        Ok(())
    }
}

/// All commands of the bot.
#[derive(Default)]
pub struct Tree {
    commands: RwLock<IndexMap<String, Arc<Command>>>,
    /// Where one can install the bot, and where one can use its commands. `None` is what Discord has as default.
    pub installs: Cell<Option<Vec<u8>>>,
    pub contexts: Cell<Option<Vec<u8>>>,
    core: Weak<Core>,
}

impl Tree {
    pub(crate) fn new(core: &Weak<Core>) -> Arc<Self> {
        Arc::new(Self {
            core: Weak::clone(core),
            ..Self::default()
        })
    }

    pub(crate) fn core(&self) -> Option<Arc<Core>> {
        self.core.upgrade()
    }

    pub fn add(&self, command: Arc<Command>) -> objects::Result<()> {
        let mut commands = self
            .commands
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if commands.contains_key(&command.name) {
            let name = objects::Val::from(command.name.as_str()).repr();
            return Err(wrong(
                "CommandAlreadyRegistered",
                format!("Command {name} already registered."),
            ));
        }
        if commands.len() >= MOST {
            return Err(wrong(
                "CommandLimitReached",
                format!("maximum number of slash commands exceeded {MOST} globally"),
            ));
        }
        commands.insert(command.name.clone(), command);
        Ok(())
    }

    pub fn commands(&self) -> Vec<Arc<Command>> {
        self.commands
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    fn command(&self, name: &str) -> Option<Arc<Command>> {
        self.commands
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .cloned()
    }

    /// Puts all commands of the bot in place at Discord.
    pub async fn sync(&self, core: &Core) -> Result<Value> {
        let application = core
            .application_id()
            .ok_or_else(Error::missing_application_id)?;
        let commands: Value = self
            .commands()
            .iter()
            .map(|command| command.to_json(self))
            .collect();
        core.change_command("PUT", &application.to_string(), None, Some(commands))
            .await
    }

    /// Somebody uses a command, or still types one.
    pub(crate) fn used(self: &Arc<Self>, interaction: &Arc<Interaction>) {
        const TYPING: u64 = 4;
        let (tree, interaction) = (Arc::clone(self), Arc::clone(interaction));
        tokio::spawn(async move {
            let name = interaction.data["name"].as_str().unwrap_or_default();
            let quoted = objects::Val::from(name).repr();
            let Some(command) = tree.command(name) else {
                let error = wrong(
                    "CommandNotFound",
                    format!("Application command {quoted} not found"),
                );
                tracing::error!("Ignoring exception in command tree: {error}");
                return;
            };
            if interaction.kind == TYPING {
                if let Err(error) = command.complete(&interaction).await {
                    let user = interaction.user.as_ref().map(crate::model::Person::id);
                    tracing::error!(
                        "Ignoring exception in autocomplete for {quoted} (Guild: {:?}, User: {user:?}): {error}",
                        interaction.guild_id
                    );
                }
                return;
            }
            let done = match command.arguments(&interaction.options()) {
                Ok(arguments) => (command.run)(Arc::clone(&interaction), arguments).await,
                Err(error) => Err(error),
            };
            if let Err(error) = done {
                tracing::error!("Ignoring exception in command {quoted}: {error}");
            }
        });
    }
}
