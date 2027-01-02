//! What each slash command does.
//!
//! The texts, the order of the checks and the log lines are from `gateway/slash_commands.py`,
//! `gateway/slash_commands_status.py` and `gateway/run_busy.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    env,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{SystemTime, UNIX_EPOCH},
};

use chrono::{DateTime, Local, NaiveDateTime};
use ferrmes_approval::{
    AnswerPolicy, Answerer, SlashAccessPolicy,
    commands::{approvals, approve, deny},
};
use ferrmes_channels::{ChatKind, MessageEvent, MessageKind, Platform, save_env_value};
use ferrmes_prompt::{
    WindowSource, context_answer_of_saved, estimate_of_messages, format_commas, personality_answer,
    settings_file::Leaf,
};
use ferrmes_storage::{RewindError, Rewound, TitleError, clean_title};
use ferrmes_types::SessionId as SavedId;
use serde_json::{Map, Value, json};
use tokio::task::{JoinError, spawn_blocking};
use tracing::{info, warn};

use super::{
    cards::Card,
    chats::{self, Chat, ChatError, Place},
    config::HomeChannel,
    connection::Connection,
    desk::Desk,
    display::ToolMode,
    live::Moment,
    model::Question,
    mute::{self, Mutes, Span},
    own_model::{Own, recall},
    pause,
    registry::{self, Command},
    rooms::Room,
    runner::Bot,
    saving::{Change, save},
    talk::Talk,
    telegram::topics::{self, Area, texts},
    variables::Variables,
    wording::{self, FooterFacts},
};
use crate::gateway::{
    Gateway, Refusal,
    agent::{choices, permissions},
    config::Route,
    plugins::live_settings,
    session::Session,
    windows::Window,
};

const PLATFORMS: &str = "platforms";
const HOME: &str = "home_channel";
const LOG: &str = "gateway.run";
/// A time as `2026-05-01 10:30`.
const MINUTE: &str = "%Y-%m-%d %H:%M";
const NO_HISTORY: &str = "⚠️ I can't read this conversation's history right now (your earlier messages exist but cannot be loaded). Run `ferrmes doctor --fix` on the host, or use /new to start fresh.";

/// What comes of a command.
pub(super) enum Reply {
    Text(String),
    Nothing,
    /// A card with buttons.
    Card(Box<Card>),
    Question(Question),
    /// The conversation goes on with this message.
    Turn(Box<MessageEvent>),
}

/// What `/status` says about the model.
struct Shown {
    model: Option<String>,
    provider: Option<String>,
    window: Option<Window>,
}

impl Shown {
    fn of_agent(route: &Route) -> Self {
        Self {
            model: Some(route.model.clone()),
            provider: Some(route.provider.clone()),
            window: Some(route.window),
        }
    }
}

impl From<String> for Reply {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// A command, who sent it and where.
pub(super) struct Order<'o> {
    pub(super) gateway: &'o Arc<Gateway>,
    pub(super) bot: &'o Arc<Bot>,
    pub(super) now: &'o Moment,
    pub(super) area: &'o Area,
    pub(super) place: &'o Place,
    pub(super) talk: &'o Arc<Talk>,
    pub(super) event: &'o MessageEvent,
    pub(super) user: &'o str,
    pub(super) policy: &'o SlashAccessPolicy,
}

impl Order<'_> {
    /// Runs a command that needs no question before it, and that no turn is in the way of.
    pub(super) async fn answer(&self, command: Command, args: &str) -> Reply {
        let done = match command {
            Command::Start => {
                let route = &self.place.route;
                info!(target: "gateway.run", "Ignoring /start platform ping for session {route}");
                return Reply::Nothing;
            }
            Command::Retry => return self.retry().await,
            Command::Topic => {
                let request = topics::Request {
                    gateway: self.gateway,
                    bot: self.bot,
                    place: self.place,
                    event: self.event,
                };
                request.answer(args).await.map_err(CommandError::from)
            }
            Command::Title => self.title(args).await,
            Command::Pause => {
                let (home, args) = (self.gateway.home.path().to_owned(), args.to_owned());
                blocking(move || pause::command(&home, &args)).await
            }
            Command::Approve | Command::Deny => return self.decide(command, args).into(),
            Command::Status => self.status().await,
            Command::Context => self.context(args).await,
            Command::Whoami => return self.whoami().into(),
            Command::Profile => return self.profile().into(),
            Command::SetHome => self.set_home().await,
            Command::Personality => self.personality(args).await,
            Command::Verbose => self.verbose(args).await,
            Command::Footer => self.footer(args).await,
            Command::Mute => self.mute(args).await,
            Command::Yolo => self.yolo().await,
            Command::Approvals => self.approvals(args).await,
            Command::Model | Command::Reasoning => {
                let reply = if command == Command::Model {
                    self.model(args).await
                } else {
                    self.reasoning(args).await
                };
                match reply {
                    Ok(reply) => return reply,
                    Err(problem) => Err(problem),
                }
            }
            Command::Busy => self.busy(args).await,
            Command::Help => {
                let has_verbose = self.now.display().allows_verbose();
                let platform = self.now.app.platform();
                return registry::help(platform, args, self.user, self.policy, has_verbose).into();
            }
            Command::Usage => self.usage(args).await,
            // The desk runs these itself, because they move the turns of the conversation.
            Command::New | Command::Undo | Command::Stop | Command::Queue | Command::Steer => {
                return Reply::Nothing;
            }
        };
        done.unwrap_or_else(|problem| problem.answer(command))
            .into()
    }

    pub(super) fn answerer(&self) -> Answerer<'_> {
        Answerer {
            actor_id: self.user,
            policy: AnswerPolicy::Chat(self.policy),
            admitted: self.is_admitted(),
        }
    }

    /// Whether the sender may use the bot at all. The connector of a relay brings the commands of everybody on a server of
    /// Discord, but only the messages of people who may use this gateway (`answer_admitted`).
    fn is_admitted(&self) -> bool {
        let source = &self.event.source;
        if source.relay.is_none() || source.platform != Platform::Discord {
            return true;
        }
        let channel = self.bot.channel();
        let relay = channel.as_ref().and_then(|channel| channel.relay());
        relay.is_some_and(|relay| relay.is_admitted(self.user))
    }

    /// `/approve` and `/deny`.
    pub(super) fn decide(&self, command: Command, args: &str) -> String {
        let state = self.gateway.agent.approvals();
        let route = &self.place.route;
        let before = state.list_gateway_approvals(route);
        let text = if command == Command::Approve {
            approve(state, route, &self.answerer(), args)
        } else {
            deny(state, route, &self.answerer(), args)
        };
        let after = state.list_gateway_approvals(route);
        let waits = |id: &str| after.iter().any(|request| request.request_id == id);
        if before.iter().any(|request| !waits(&request.request_id))
            && let Some(channel) = self.bot.channel()
        {
            channel.resume_typing(&self.event.source.chat_id);
        }
        text
    }

    pub(super) async fn chat(&self) -> Result<Chat, ChatError> {
        let source = &self.event.source;
        chats::open(self.gateway, self.now, self.talk, self.place, source).await
    }

    /// The chat for a command that only reads it. The chat of a turn that runs stays as the turn made it.
    async fn session(&self) -> Result<Arc<Session>, ChatError> {
        match self.talk.session() {
            Some(session) => Ok(session),
            None => Ok(self.chat().await?.session),
        }
    }

    async fn entry(&self) -> Result<Value, CommandError> {
        if let Some(entry) = chats::entry(self.gateway, self.place).await? {
            return Ok(entry);
        }
        Ok(self.chat().await?.entry)
    }

    pub(super) async fn save(&self, path: Vec<&'static str>, value: Value) -> Result<(), String> {
        let home = self.gateway.home.path().to_owned();
        let saved = spawn_blocking(move || {
            let leaf = match &value {
                Value::Bool(is_on) => Leaf::Switch(*is_on),
                Value::String(text) => Leaf::Text(text),
                _ => Leaf::Nothing,
            };
            save(&home, &[(path, leaf)])
        });
        let saved = saved.await;
        saved.unwrap_or_else(|problem| Err(problem.to_string()))
    }

    // Commands that change the chat.

    /// `/new`, after the yes. The caller stopped the turn.
    pub(super) async fn start_new(&self, title: &str) -> String {
        match self.try_start_new(title).await {
            Ok(text) => text,
            Err(problem) => {
                warn!(target: LOG, "/new failed: {problem}");
                format!("Error: {problem}")
            }
        }
    }

    async fn try_start_new(&self, title: &str) -> Result<String, CommandError> {
        self.talk.start_over();
        let source = &self.event.source;
        let fresh = chats::reset(self.gateway, self.place, source, true).await?;
        let was_there = fresh.is_some();
        let id = if let Some((_, id)) = fresh {
            id
        } else {
            chats::start(self.gateway, self.place, source).await?
        };
        let mut head = if matches!(self.area, Area::Topic(_)) {
            texts::NEW_HEADER.to_owned()
        } else if was_there {
            "✨ Session reset! Starting fresh.".to_owned()
        } else {
            "✨ New session started!".to_owned()
        };
        let mut note = String::new();
        let title = title.trim();
        if !title.is_empty() {
            match clean_title(title) {
                Err(problem) => note = format!("\n⚠️ Title rejected: {problem}"),
                Ok(None) => {
                    "\n⚠️ Title is empty after cleanup — session started untitled."
                        .clone_into(&mut note);
                }
                Ok(Some(title)) => match self.save_title(id, &title).await? {
                    Err(problem) => note = format!("\n⚠️ {problem} — session started untitled."),
                    Ok(_) => head = format!("✨ New session started: {title}"),
                },
            }
        }
        let route = chats::route_for(self.gateway, &self.room().into()).await;
        let about = route.map_or_default(|route| format!("\n\n{}", about_route(&route)));
        Ok(format!("{head}{note}{about}"))
    }

    pub(super) fn room(&self) -> Room {
        Room::of(&self.now.choices.settings, &self.event.source)
    }

    async fn save_title(
        &self,
        id: SavedId,
        title: &str,
    ) -> Result<Result<bool, TitleError>, CommandError> {
        let title = title.to_owned();
        let storage = &self.gateway.storage;
        let saved = storage.write(move |store| Ok(store.set_title(&id, &title)));
        Ok(saved.await?)
    }

    /// `/undo`, after the yes.
    pub(super) async fn undo(&self, turns: usize) -> String {
        let undone = self.try_undo(turns).await;
        match undone {
            Ok(None) => "Nothing to undo.".to_owned(),
            Ok(Some(gone)) => {
                const SHOWN: usize = 200;
                let mut preview: String = gone.text.chars().take(SHOWN).collect();
                if gone.text.chars().count() > SHOWN {
                    preview.push_str("...");
                }
                format!(
                    "↩️ Undid {} turn(s) ({} message(s)).\nBacked up to: \"{preview}\"\nCopy/edit the text above and send it to re-prompt from here.",
                    gone.turns, gone.messages
                )
            }
            Err(problem) => {
                warn!(target: LOG, "/undo failed: {problem}");
                NO_HISTORY.to_owned()
            }
        }
    }

    async fn try_undo(&self, turns: usize) -> Result<Option<Rewound>, CommandError> {
        let id = saved_id(&self.entry().await?)?;
        let of_undo = id.clone();
        let storage = &self.gateway.storage;
        let undone = storage.write(move |store| store.undo_turns(&of_undo, turns));
        let undone = undone.await?;
        if undone.is_some() {
            self.has_rewound(&id).await;
        }
        Ok(undone)
    }

    /// The gateway forgets what it knew of the chat, because the file has less now.
    async fn has_rewound(&self, id: &SavedId) {
        self.gateway.remove_session(&id.to_string().into());
        let no_tokens = |entry: &mut serde_json::Map<String, Value>| {
            entry.insert("last_prompt_tokens".to_owned(), 0.into());
        };
        if let Err(problem) = chats::change_entry(self.gateway, self.place, no_tokens).await {
            warn!(target: "gateway.session", "Session store save failed: {}", problem.log_message());
        }
    }

    async fn retry(&self) -> Reply {
        const NOTHING: &str = "No previous message to retry.";
        const NOT_CHANGED: &str = "Retry failed; transcript was not changed.";
        let id = match self.entry().await.and_then(|entry| saved_id(&entry)) {
            Ok(id) => id,
            Err(problem) => {
                warn!(target: LOG, "/retry failed: {problem}");
                return NO_HISTORY.to_owned().into();
            }
        };
        // A refusal after this point would lose the question.
        if let Some(refusal) = Desk::refusal(self.gateway, self.place).await {
            return refusal.into();
        }
        let of_retry = id.clone();
        let storage = &self.gateway.storage;
        let taken = storage.write(move |store| Ok(store.take_last_question(&of_retry)));
        let text = match taken.await {
            Ok(Ok(Some(taken))) => taken.text,
            Ok(Ok(None)) => return NOTHING.to_owned().into(),
            Ok(Err(RewindError::NotText(reason))) => {
                return format!("Cannot retry that message safely: {reason}").into();
            }
            Ok(Err(problem)) => {
                warn!(target: LOG, "/retry failed: {problem}");
                return NOT_CHANGED.to_owned().into();
            }
            Err(problem) => {
                warn!(target: LOG, "/retry failed: {}", problem.log_message());
                return NOT_CHANGED.to_owned().into();
            }
        };
        self.has_rewound(&id).await;
        let event = self.event;
        let source = event.source.clone();
        let mut turn = MessageEvent::new(source, text, MessageKind::Text, event.raw.clone());
        turn.message_id.clone_from(&event.message_id);
        turn.user_id.clone_from(&event.user_id);
        turn.user_name.clone_from(&event.user_name);
        turn.channel_prompt.clone_from(&event.channel_prompt);
        Reply::Turn(Box::new(turn))
    }

    async fn title(&self, args: &str) -> Result<String, CommandError> {
        let id = saved_id(&self.entry().await?)?;
        let args = args.trim();
        if args.is_empty() {
            let of_read = id.clone();
            let storage = &self.gateway.storage;
            let title = storage.read(move |reader| reader.title(&of_read)).await?;
            return Ok(match title.filter(|title| !title.is_empty()) {
                Some(title) => format!("📌 Session: `{id}`\nTitle: **{title}**"),
                None => {
                    format!("📌 Session: `{id}`\nNo title set. Usage: `/title My Session Name`")
                }
            });
        }
        let title = match clean_title(args) {
            Err(problem) => return Ok(format!("⚠️ {problem}")),
            Ok(None) => {
                return Ok(
                    "⚠️ Title is empty after cleanup. Please use printable characters.".to_owned(),
                );
            }
            Ok(Some(title)) => title,
        };
        match self.save_title(id.clone(), &title).await? {
            Err(problem) => return Ok(format!("⚠️ {problem}")),
            Ok(false) => return Ok("Session not found in database.".to_owned()),
            Ok(true) => {}
        }
        self.bot.desk.spawn(topics::rename(
            Arc::clone(self.gateway),
            Arc::clone(self.bot),
            self.event.source.clone(),
            id.to_string(),
            title.clone(),
        ));
        Ok(format!("✏️ Session title set: **{title}**"))
    }

    // Commands that show something.

    async fn status(&self) -> Result<String, CommandError> {
        let place = (self.place, &self.event.source);
        let entry = chats::enter(self.gateway, place.0, place.1).await?;
        let id = saved_id(&entry)?;
        let running = self.talk.session();
        let is_running = self.talk.doing().is_some_and(|doing| !doing.is_starting);
        let wait = running.as_ref().and_then(|session| session.network_wait());
        let session = running.or_else(|| self.gateway.any_session(&id.to_string().into()));
        let (of_read, storage) = (id.clone(), &self.gateway.storage);
        let read =
            storage.read(move |reader| Ok((reader.title(&of_read)?, reader.session(&of_read)?)));
        let (title, saved) = read.await?;
        let usage = session.as_deref().map(usage_of).transpose()?;
        let usage = usage.unwrap_or_default();
        let number = |value: &Value| value.as_u64().unwrap_or_default();
        let of_chat = number(&usage["last_prompt_tokens"]);
        // Hermes has an agent in memory from the first turn until the next model.
        let has_agent = is_running || of_chat > 0 && !self.talk.has_new_model.load(Relaxed);
        let of_agent = || Some(Shown::of_agent(session.as_ref()?.server().as_ref().ok()?));
        let shown = match of_agent().filter(|_| has_agent) {
            Some(shown) => shown,
            None => self.next_model(&entry, &id).await?,
        };
        let used = if of_chat > 0 {
            of_chat
        } else {
            number(&entry["last_prompt_tokens"])
        };
        let mut lines = vec![
            "📊 **ferrmes Gateway Status**".to_owned(),
            String::new(),
            format!("**Session ID:** `{id}`"),
        ];
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            lines.push(format!("**Title:** {title}"));
        }
        lines.push(format!("**Created:** {}", minute_of(&entry["created_at"])));
        lines.push(format!(
            "**Last Activity:** {}",
            minute_of(&entry["updated_at"])
        ));
        if let Some(model) = &shown.model {
            let provider = shown.provider.as_ref();
            let provider = provider.map_or_default(|provider| format!(" ({provider})"));
            lines.push(format!("**Model:** `{model}`{provider}"));
        }
        // Hermes tells no guess about a model that has no turn yet.
        let window = shown
            .window
            .filter(|window| has_agent || window.source != WindowSource::Fallback);
        if let Some(window) = window {
            let source = if has_agent { window.source.mark() } else { "" };
            lines.push(format!(
                "**Context:** {}{source}",
                share_line(used, window.tokens)
            ));
        } else if used > 0 {
            lines.push(format!("**Context:** ~{} tokens", format_commas(used)));
        }
        let billed = saved.map_or(0, |saved| {
            let usage = saved.usage;
            usage.input + usage.output + usage.cache_read + usage.cache_write + usage.reasoning
        });
        let billed = format_commas(billed.try_into().unwrap_or_default());
        lines.push(format!(
            "**Lifetime tokens billed:** {billed} _(not your current context size; use `/context`)_"
        ));
        let state = if is_running { "Yes ⚡" } else { "No" };
        lines.push(format!("**Agent Running:** {state}"));
        if let Some((since, deadline)) = wait {
            let minute = |time: SystemTime| DateTime::<Local>::from(time).format(MINUTE);
            lines.push(format!(
                "**Network wait recorded:** {}; original limit {}.",
                minute(since),
                minute(deadline)
            ));
        }
        lines.push(String::new());
        let platforms = self.gateway.platforms().join(", ");
        lines.push(format!("**Connected Platforms:** {platforms}"));
        Ok(lines.join("\n"))
    }

    /// The model for `/status` when no agent is in memory (`_status_model_route`): the choice of a person, or the one that
    /// the next turn gets. If the settings lead to no server, it is the last one of the chat or what they name.
    async fn next_model(&self, entry: &Value, id: &SavedId) -> Result<Shown, CommandError> {
        let config = self.gateway.read_settings().await;
        let config = config.map_err(|problem| CommandError::Text(problem.to_string()))?;
        let own = recall(self.gateway, self.talk, self.place, entry).await;
        if let Some(Own {
            model,
            provider,
            base_url,
            ..
        }) = own.filter(|own| !own.provider.is_empty())
        {
            let window = match base_url {
                Some(base_url) => Some(config.window_at(&model, &base_url)),
                None => config.shown_window(Some(&model)).map(|(_, window)| window),
            };
            return Ok(Shown {
                model: Some(model),
                provider: Some(provider),
                window,
            });
        }
        let (model, provider) = if let Ok(route) = self.current_route(entry).await {
            (Some(route.model), Some(route.provider))
        } else {
            let id = id.clone();
            let storage = &self.gateway.storage;
            let last = storage.read(move |reader| reader.last_server(&id)).await?;
            let usual = config.usual_model();
            (last.0.or(usual.0), last.1.or(usual.1))
        };
        let window = config.shown_window(model.as_deref());
        Ok(Shown {
            window: window.map(|(_, window)| window).filter(|_| model.is_some()),
            model,
            provider,
        })
    }

    /// The model server that the next turn uses.
    pub(super) async fn current_route(&self, entry: &Value) -> Result<Route, String> {
        match recall(self.gateway, self.talk, self.place, entry).await {
            Some(own) => own.route(self.gateway, &self.place.route).await,
            None => {
                chats::route_for_turn(self.gateway, &self.place.route, self.room().into()).await
            }
        }
    }

    async fn context(&self, args: &str) -> Result<String, CommandError> {
        if let Some(answer) = self.saved_context().await? {
            return Ok(answer);
        }
        self.of_session("context", args).await
    }

    /// `/context` for a conversation whose last turn was in an earlier run of the gateway.
    async fn saved_context(&self) -> Result<Option<String>, CommandError> {
        let session = self.session().await?;
        let entry = self.entry().await?;
        let used = entry["last_prompt_tokens"].as_u64().unwrap_or_default();
        if used == 0 || usage_of(&session)?["last_prompt_tokens"] != 0 {
            return Ok(None);
        }
        let id = saved_id(&entry)?;
        let saved = self.gateway.storage.read(move |reader| reader.session(&id));
        let model = saved.await?.and_then(|saved| saved.details.model);
        let config = self.gateway.read_settings().await;
        let config = config.map_err(|problem| CommandError::Text(problem.to_string()))?;
        let shown = config.shown_window(model.as_deref());
        let Some((model, Window { tokens, source })) = shown else {
            return Ok(None);
        };
        Ok(Some(context_answer_of_saved(&model, tokens, source, used)))
    }

    async fn yolo(&self) -> Result<String, CommandError> {
        let state = self.gateway.agent.approvals();
        let entry = self.entry().await?;
        let is_on = entry["yolo"] == true || state.is_session_yolo_enabled(&self.place.route);
        let is_admin = !self.policy.enabled || self.policy.admin_user_ids.contains(self.user);
        if !is_on && is_admin && !self.is_of_one_person() {
            return Ok("YOLO mode can't be turned on in a shared chat or thread — other members would inherit it. Use a DM.".to_owned());
        }
        self.of_session("yolo", "").await
    }

    /// Whether nobody else can write in this conversation (`is_single_principal_session`).
    fn is_of_one_person(&self) -> bool {
        let source = &self.event.source;
        // Everybody with the key of a context, or in a topic, writes in the same chat (`_BROADCAST_DM_PLATFORMS`).
        if matches!(
            source.platform,
            Platform::A2A | Platform::Ntfy | Platform::Raft
        ) {
            return false;
        }
        let has_person = source.user_id.as_ref().is_some_and(|id| !id.is_empty());
        !source.shared_session
            && (source.chat_kind == ChatKind::Direct
                || has_person && !self.now.profile.is_shared(source))
    }

    async fn of_session(&self, name: &'static str, args: &str) -> Result<String, CommandError> {
        let session = self.session().await?;
        let (user, policy) = (self.user.to_owned(), self.policy.clone());
        let args = args.to_owned();
        let answer = spawn_blocking(move || {
            let answerer = Answerer {
                actor_id: &user,
                policy: AnswerPolicy::Chat(&policy),
                admitted: true,
            };
            session.command_of(name, &args, &answerer)
        });
        let answer = answer.await.map_err(CommandError::from)?;
        let answer = answer.unwrap_or(Err(Refusal::Unavailable));
        answer.map_err(|refusal| CommandError::Text(told(&refusal)))
    }

    fn whoami(&self) -> String {
        let is_direct = self.event.source.chat_kind == ChatKind::Direct;
        let scope = if is_direct { "DM" } else { "group/channel" };
        let user = if self.user.is_empty() { "?" } else { self.user };
        let tier = if !self.policy.enabled {
            "Tier: unrestricted (no admin list configured for this scope)\nSlash commands: all available"
                .to_owned()
        } else if self.policy.admin_user_ids.contains(self.user) {
            "Tier: **admin**\nSlash commands: all available".to_owned()
        } else {
            let own = registry::runnable(self.policy);
            let more = own
                .into_iter()
                .filter(|name| !["help", "whoami"].contains(name));
            let names = ["help", "whoami"].into_iter().chain(more);
            let names: Vec<_> = names.map(|name| format!("/{name}")).collect();
            format!(
                "Tier: user\nSlash commands you can run: {}",
                names.join(", ")
            )
        };
        format!(
            "**You** — {} ({scope})\nUser ID: `{user}`\n{tier}",
            self.now.app.name()
        )
    }

    fn profile(&self) -> String {
        let home = &self.gateway.home;
        format!(
            "👤 **Profile:** `{}`\n📂 **Home:** `{}`",
            home.name(),
            crate::gateway::shown_path(home.path())
        )
    }

    async fn usage(&self, args: &str) -> Result<String, CommandError> {
        let args = args.trim();
        match args.split_whitespace().next().map(str::to_lowercase).as_deref() {
            None => {}
            Some("reset") => return Ok("Banked usage resets are only available on the openai-codex provider. Switch with `/model` first.".to_owned()),
            Some(_) => return Ok(format!(
                "Unknown /usage subcommand: `{args}`. Try `/usage` or `/usage reset [--force]`."
            )),
        }
        let session = self.session().await?;
        let usage = usage_of(&session)?;
        if usage["api_calls"].as_u64().unwrap_or_default() > 0 {
            let window = session.server().as_ref().ok().map(|route| route.window);
            let (limits, cache) = session.server_state();
            let mut lines = Vec::new();
            if let Some(limits) = limits {
                lines.extend([format!("⏱️ **Rate Limits:** {limits}"), String::new()]);
            }
            lines.extend(usage_lines(&usage, window));
            lines.extend(cache.map(|state| format!("Prompt cache: {state}")));
            let parts = breakdown(&session).await;
            if !parts.is_empty() {
                lines.push(String::new());
                lines.extend(parts);
            }
            return Ok(lines.join("\n"));
        }
        let id = saved_id(&self.entry().await?)?;
        let storage = &self.gateway.storage;
        let messages = storage
            .read(move |reader| reader.active_messages(&id))
            .await;
        let messages = messages
            .map_err(|_| CommandError::History)?
            .unwrap_or_default();
        if messages.is_empty() {
            return Ok("No usage data available for this session.".to_owned());
        }
        let (tokens, count) = estimate_of_messages(&messages);
        Ok(format!(
            "📊 **Session Info**\nMessages: {}\nEstimated context: ~{} tokens\n_(Detailed usage available after the first agent response)_",
            count,
            format_commas(tokens.try_into().unwrap_or(u64::MAX)),
        ))
    }

    // Commands that change the settings.

    async fn set_home(&self) -> Result<String, CommandError> {
        let source = &self.event.source;
        let chat = source.chat_id.clone();
        let set = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        let name = set(&source.chat_name).unwrap_or_else(|| chat.clone());
        let (thread, user) = (set(&source.thread_id), set(&source.user_id));
        let relay = source.relay.as_ref();
        if relay.is_some() && !self.relay_knows_home(user.as_deref()) {
            return Ok(
                "Failed to save home channel: Relay does not authenticate this logical home target"
                    .to_owned(),
            );
        }
        // Slack has the id of a message as its thread until somebody answers it. The home is the chat then.
        let is_own_id = source.platform == Platform::Slack && thread == source.message_id;
        let thread = thread.filter(|_| !is_own_id);
        let (is_relayed, scope) = (
            relay.is_some(),
            relay.and_then(|relay| set(&relay.scope_id)),
        );
        let home = self.gateway.home.path().to_owned();
        let (app, variable) = (self.now.app.name(), self.now.app.home_variable());
        let block = &self.now.choices.settings[PLATFORMS][app];
        let (old, has_switch) = (block[HOME].clone(), block.get("enabled").is_some());
        let (of_file, thread_of_file) = ((chat.clone(), name.clone()), thread.clone());
        let saved = spawn_blocking(move || {
            let (chat, name) = of_file;
            let mut changes: Vec<Change<'_>> = Vec::new();
            // The app itself stays off when only a relay connects it.
            if !has_switch && !is_relayed {
                let path = vec![PLATFORMS, app, "enabled"];
                changes.push((path, Leaf::Switch(true)));
            }
            let values = [
                ("platform", Some(app)),
                ("chat_id", Some(&*chat)),
                ("name", Some(&*name)),
                ("thread_id", thread_of_file.as_deref()),
                ("user_id", user.as_deref()),
                ("scope_id", scope.as_deref()),
            ];
            for (key, value) in values {
                if let Some(text) = value {
                    changes.push((vec![PLATFORMS, app, HOME, key], Leaf::Text(text)));
                }
            }
            // The new home has nothing of the old one.
            let is_set = |key: &str| {
                values
                    .iter()
                    .any(|(name, value)| *name == key && value.is_some())
            };
            let old = old.as_object().into_iter().flat_map(Map::keys);
            for key in old.filter(|key| !is_set(key)) {
                changes.push((vec![PLATFORMS, app, HOME, key], Leaf::Absent));
            }
            save(&home, &changes)?;
            let thread = thread_of_file.unwrap_or_default();
            let variables = [
                (variable.to_owned(), chat),
                (format!("{variable}_THREAD_ID"), thread),
            ];
            for (key, value) in variables {
                if let Err(problem) = save_env_value(&home, &key, &value) {
                    warn!(target: LOG, "Home config saved but legacy env persistence failed: {problem}");
                    break;
                }
            }
            Ok::<_, String>(())
        });
        if let Err(problem) = saved.await.map_err(CommandError::from)? {
            return Ok(format!("Failed to save home channel: {problem}"));
        }
        self.bot.live_of(source).set_home_channel(HomeChannel {
            chat_id: chat.clone(),
            name: name.clone(),
            thread_id: thread,
        });
        Ok(format!(
            "✅ Home channel set to **{name}** (ID: {chat}).\nCron jobs and cross-platform messages will be delivered here."
        ))
    }

    /// Whether the connector of this message vouches for a home channel in this chat app.
    fn relay_knows_home(&self, user: Option<&str>) -> bool {
        let platform = self.event.source.platform;
        let is_app = !matches!(platform, Platform::Local | Platform::Relay);
        let connection = self.bot.channel();
        let relay = connection.as_deref().and_then(Connection::relay);
        is_app
            && user.is_some()
            && relay.is_some_and(|relay| relay.fronts_platform(platform.as_str()))
    }

    async fn personality(&self, args: &str) -> Result<String, CommandError> {
        let (home, args) = (self.gateway.home.path().to_owned(), args.to_owned());
        blocking(move || {
            let settings = live_settings().all(&home);
            let file = home.join("config.yaml");
            let keeps_mode = choices::is_managed(&home);
            personality_answer(&file, Some(&settings), &args, keeps_mode).text
        })
        .await
    }

    async fn approvals(&self, args: &str) -> Result<String, CommandError> {
        let (home, args) = (self.gateway.home.path().to_owned(), args.to_owned());
        let (user, policy) = (self.user.to_owned(), self.policy.clone());
        blocking(move || {
            let answerer = Answerer {
                actor_id: &user,
                policy: AnswerPolicy::Chat(&policy),
                admitted: true,
            };
            let mode = || permissions::config(&home).mode;
            approvals(&answerer, &args, mode, |mode| {
                choices::save_mode(&home, mode)
            })
        })
        .await
    }

    async fn verbose(&self, args: &str) -> Result<String, CommandError> {
        let display = self.now.display();
        if !display.allows_verbose() {
            return Ok("The `/verbose` command is not enabled for messaging platforms.\n\nEnable it in `config.yaml`:\n```yaml\ndisplay:\n  tool_progress_command: true\n```".to_owned());
        }
        let word = args.trim().to_lowercase();
        let mode = if word.is_empty() {
            display.tool_mode(None).next()
        } else {
            let named = ToolMode::ALL.into_iter().find(|mode| mode.name() == word);
            let Some(mode) = named else {
                let modes = ToolMode::ALL.map(ToolMode::name).join("|");
                return Ok(format!(
                    "Usage: `/verbose` cycles tool progress; `/verbose {modes}` sets it."
                ));
            };
            mode
        };
        let app = self.now.app.name();
        let path = vec!["display", "platforms", app, "tool_progress"];
        let saved = self.save(path, mode.name().into()).await;
        let suffix = match saved {
            Ok(()) => format!("_(saved for **{app}** — takes effect on next message)_"),
            Err(problem) => {
                warn!(target: LOG, "Failed to save tool_progress mode: {problem}");
                format!("_(could not save to config: {problem})_")
            }
        };
        Ok(format!("{}\n{suffix}", mode.told()))
    }

    async fn footer(&self, args: &str) -> Result<String, CommandError> {
        let display = self.now.display();
        let (is_on, fields) = display.footer();
        let word = args.trim().to_lowercase();
        let wanted = match &*word {
            "status" | "?" => {
                let state = if is_on { "ON" } else { "OFF" };
                return Ok(format!(
                    "📎 Runtime footer: **{state}**\nFields: `{}`\nPlatform: `{}`",
                    fields.join(", "),
                    self.now.app.name()
                ));
            }
            "on" | "enable" | "true" | "1" => true,
            "off" | "disable" | "false" | "0" => false,
            "" => !is_on,
            _ => return Ok("Usage: `/footer [on|off|status]`".to_owned()),
        };
        let path = vec!["display", "runtime_footer", "enabled"];
        if let Err(problem) = self.save(path, wanted.into()).await {
            warn!(target: LOG, "Failed to save runtime_footer.enabled: {problem}");
            return Ok(format!("⚠️ Could not save config: {problem}"));
        }
        let (state, example) = if wanted {
            ("ON", self.footer_example(&fields).await)
        } else {
            ("OFF", String::new())
        };
        Ok(format!(
            "📎 Runtime footer: **{state}**{example}\n_(saved globally — takes effect on next message)_"
        ))
    }

    async fn footer_example(&self, fields: &[String]) -> String {
        let entry = chats::entry(self.gateway, self.place).await;
        let entry = entry.ok().flatten().unwrap_or_default();
        let route = self.current_route(&entry).await.ok();
        let (folder, user_home) = (chats::folder_of(self.now), env::home_dir());
        let facts = FooterFacts {
            model: route.as_ref().map(|route| &*route.model),
            served_model: None,
            context_tokens: 0,
            context_length: None,
            folder: folder.as_deref().map(std::path::Path::new),
            user_home: user_home.as_deref(),
            turn: std::time::Duration::ZERO,
        };
        let preview = wording::footer_of(&facts, fields);
        if preview.is_empty() {
            preview
        } else {
            format!("\nExample: `{preview}`")
        }
    }

    async fn mute(&self, args: &str) -> Result<String, CommandError> {
        let chat = mute::key(&self.event.source);
        let at = seconds_of(self.event.received_at);
        let (home, args) = (self.gateway.home.path().to_owned(), args.to_owned());
        let done = spawn_blocking(move || {
            let mutes = Mutes::of(&home);
            if args.trim().is_empty() && mutes.unmute(&chat, at)? {
                return Ok("🔊 Unmuted — I'm listening to this chat again.".to_owned());
            }
            let Some(span) = mute::span(&args) else {
                return Ok(
                    "Usage: `/mute [duration]` — e.g. `/mute`, `/mute 30m`, `/mute 2h`.".to_owned(),
                );
            };
            let seconds = match span {
                Span::Open => None,
                Span::Seconds(seconds) => Some(seconds),
            };
            mutes.mute(&chat, at, seconds)?;
            Ok(match seconds {
                Some(seconds) => format!(
                    "🔇 Muted for {}. I'll ignore messages in this chat until then — slash commands still work, and `/mute` again lifts it early.",
                    mute::shown(seconds)
                ),
                None => "🔇 Muted. I'll ignore messages in this chat until you send `/mute` again — slash commands still work.".to_owned(),
            })
        });
        let done: std::io::Result<String> = done.await.map_err(CommandError::from)?;
        done.map_err(CommandError::from)
    }

    async fn busy(&self, args: &str) -> Result<String, CommandError> {
        let word = args.trim().to_lowercase();
        if word.is_empty() || word == "status" {
            let mode = BusyMode::of(self.now);
            return Ok(format!(
                "**Busy input mode: `{}`\nMessages while busy: _{}_\nChange with `/busy queue`, `/busy steer`, or `/busy interrupt`.",
                mode.name(),
                mode.told_shortly()
            ));
        }
        let Some(mode) = BusyMode::ALL.into_iter().find(|mode| mode.name() == word) else {
            return Ok(format!(
                "Unknown mode `{word}`. Use `/busy queue`, `/busy steer`, or `/busy interrupt`."
            ));
        };
        self.gateway.bots.prepare_for_busy()?;
        let path = vec!["display", "busy_input_mode"];
        if let Err(problem) = self.save(path, mode.name().into()).await {
            warn!(target: LOG, "Failed to save busy_input_mode: {problem}");
            return Ok("Busy input mode could not be saved to config. Mode unchanged.".to_owned());
        }
        self.gateway.bots.set_busy_mode(mode);
        Ok(format!(
            "Busy input mode set to **`{}`** (saved).\n_{}_",
            mode.name(),
            mode.told()
        ))
    }
}

/// What the messages during a turn do. The start of the bot reads it, and only `/busy` changes it after that.
#[derive(Clone, Copy, Debug)]
pub(super) struct Busy {
    mode: BusyMode,
    only_queues_text: bool,
}

impl Busy {
    pub(super) fn of(variables: &Variables, display: &Value) -> Self {
        let read = |variable, setting| BusyMode::read(variables, display, variable, setting);
        let mode = read("HERMES_GATEWAY_BUSY_INPUT_MODE", "busy_input_mode");
        let mode = mode.unwrap_or(BusyMode::Interrupt);
        let of_text = read("HERMES_GATEWAY_BUSY_TEXT_MODE", "busy_text_mode");
        let of_text = of_text.filter(|mode| *mode != BusyMode::Steer);
        Self {
            mode,
            only_queues_text: of_text.unwrap_or(mode) == BusyMode::Queue,
        }
    }

    /// After `/busy`. As in Hermes, a variable goes on deciding about a text, also one that the start took from
    /// `config.yaml`. Only the next start gives the new mode to it then.
    pub(super) fn with_mode(self, mode: BusyMode) -> Self {
        Self { mode, ..self }
    }

    /// Whether the bot answers a message that comes during a turn.
    pub(super) fn is_told(now: &Moment) -> bool {
        let set = now.variable("HERMES_GATEWAY_BUSY_ACK_ENABLED");
        set.unwrap_or("true").eq_ignore_ascii_case("true")
    }

    #[cfg(test)]
    pub(super) fn names(self) -> [&'static str; 2] {
        let of_text = if self.only_queues_text {
            BusyMode::Queue
        } else {
            BusyMode::Interrupt
        };
        [self.mode.name(), of_text.name()]
    }
}

/// What a message does that comes while a turn runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BusyMode {
    Queue,
    Steer,
    Interrupt,
}

impl BusyMode {
    pub(super) const ALL: [Self; 3] = [Self::Queue, Self::Steer, Self::Interrupt];

    pub(super) fn of(now: &Moment) -> Self {
        now.busy.mode
    }

    /// Whether a text only waits, whatever the mode for the other messages is.
    pub(super) fn only_queues_text(now: &Moment) -> bool {
        now.busy.only_queues_text
    }

    fn read(variables: &Variables, display: &Value, variable: &str, setting: &str) -> Option<Self> {
        let of_variable = variables
            .value(variable)
            .filter(|word| !word.trim().is_empty());
        let word = of_variable.or_else(|| display[setting].as_str())?;
        let word = word.trim().to_lowercase();
        Self::ALL.into_iter().find(|mode| mode.name() == word)
    }

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Queue => "queue",
            Self::Steer => "steer",
            Self::Interrupt => "interrupt",
        }
    }

    const fn told_shortly(self) -> &'static str {
        match self {
            Self::Queue => "queues for next turn",
            Self::Steer => "steers into current run (after next tool call)",
            Self::Interrupt => "interrupts current run",
        }
    }

    const fn told(self) -> &'static str {
        match self {
            Self::Queue => "Messages will be queued for the next turn while ferrmes is busy.",
            Self::Steer => {
                "Messages will be steered into the current run (after the next tool call)."
            }
            Self::Interrupt => "Messages will interrupt the current run while ferrmes is busy.",
        }
    }
}

/// Why a command has no answer of its own.
#[derive(Debug, thiserror::Error)]
pub(super) enum CommandError {
    #[error("{0}")]
    Text(String),
    #[error("the history of the chat is not readable")]
    History,
}

impl CommandError {
    /// What the person reads.
    pub(super) fn answer(self, command: Command) -> String {
        warn!(target: LOG, "/{} failed: {self}", command.name());
        match self {
            Self::Text(text) => format!("Error: {text}"),
            Self::History => NO_HISTORY.to_owned(),
        }
    }
}

impl From<JoinError> for CommandError {
    fn from(problem: JoinError) -> Self {
        Self::Text(problem.to_string())
    }
}

impl From<std::io::Error> for CommandError {
    fn from(problem: std::io::Error) -> Self {
        Self::Text(problem.to_string())
    }
}

impl From<ChatError> for CommandError {
    fn from(problem: ChatError) -> Self {
        Self::Text(problem.to_string())
    }
}

impl From<crate::gateway::storage::StorageError> for CommandError {
    fn from(problem: crate::gateway::storage::StorageError) -> Self {
        Self::Text(problem.log_message())
    }
}

async fn blocking(work: impl FnOnce() -> String + Send + 'static) -> Result<String, CommandError> {
    spawn_blocking(work).await.map_err(CommandError::from)
}

pub(super) fn saved_id(entry: &Value) -> Result<SavedId, CommandError> {
    let id = entry["session_id"].as_str().unwrap_or_default();
    SavedId::new(id).map_err(|_| CommandError::Text("the chat has no id".to_owned()))
}

pub(super) fn seconds_of(time: SystemTime) -> f64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn minute_of(time: &Value) -> String {
    let text = time.as_str().unwrap_or_default();
    match text.parse::<NaiveDateTime>() {
        Ok(time) => time.format(MINUTE).to_string(),
        Err(_) => text.to_owned(),
    }
}

/// `round(used / total * 100)`.
fn percent(used: u64, total: u64) -> u64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a number of tokens is far below 2^52"
    )]
    let share = (used as f64 / total as f64 * 100.0).round_ties_even();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the share is a whole number that is not below zero"
    )]
    let share = share as u64;
    share
}

/// The model, its server and the size of its window, below the answer to `/new`.
pub(super) fn about_route(route: &Route) -> String {
    let mut lines = vec![
        format!("◆ Model: `{}`", route.model),
        format!("◆ Provider: {}", route.shown_provider),
    ];
    let Window { tokens, source } = route.shown_window;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a number of tokens is far below 2^52"
    )]
    let millions = tokens as f64 / 1e6;
    let shown = match tokens {
        1_000_000.. => format!("{millions:.1}M"),
        1000.. => format!("{}K", tokens / 1000),
        _ => tokens.to_string(),
    };
    let source = match source {
        WindowSource::Settings => "config",
        WindowSource::Known => "detected",
        WindowSource::Fallback => {
            "fallback, not a detected limit — set model.context_length in config to override"
        }
    };
    lines.push(format!("◆ Context: {shown} tokens ({source})"));
    let host = route.url.host_str().unwrap_or_default();
    if ["localhost", "127.0.0.1", "0.0.0.0"].contains(&host) {
        lines.push(format!("◆ Endpoint: {}", route.base_url));
    }
    lines.join("\n")
}

/// What a person reads of a refusal.
fn told(refusal: &Refusal) -> String {
    match refusal {
        Refusal::UnsupportedCommand(Some(advice)) => advice.clone(),
        refusal => refusal.to_string(),
    }
}

fn usage_of(session: &Session) -> Result<Value, CommandError> {
    let stats = session.stats();
    let stats = stats.map_err(|refusal| CommandError::Text(told(&refusal)))?;
    serde_json::from_str(stats.get()).map_err(|problem| CommandError::Text(problem.to_string()))
}

fn share_line(used: u64, total: u64) -> String {
    format!(
        "{} / {} ({}%)",
        format_commas(used),
        format_commas(total),
        percent(used, total).min(100)
    )
}

/// `_usage_agent_stats_lines`.
fn usage_lines(usage: &Value, window: Option<Window>) -> Vec<String> {
    let number = |name: &str| usage[name].as_u64().unwrap_or_default();
    let mut lines = vec![
        "📊 **Session Token Usage**".to_owned(),
        format!("Model: `{}`", usage["model"].as_str().unwrap_or_default()),
        format!("Input tokens: {}", format_commas(number("input_tokens"))),
    ];
    lines.push(format!(
        "Output tokens: {}",
        format_commas(number("output_tokens"))
    ));
    lines.push(format!("Total: {}", format_commas(number("total_tokens"))));
    lines.push(format!("API calls: {}", number("api_calls")));
    let used = number("last_prompt_tokens");
    if let Some(window) = window.filter(|_| used > 0) {
        let share = share_line(used, window.tokens);
        lines.push(format!("Context: {share}{}", window.source.mark()));
    }
    let compressions = number("compression_count");
    if compressions > 0 {
        lines.push(format!("Compressions: {compressions}"));
    }
    lines
}

/// What fills the window, or nothing if nobody can say it.
async fn breakdown(session: &Arc<Session>) -> Vec<String> {
    let page = match session.context_page().await {
        Ok(page) => serde_json::from_str::<Value>(page.get()).unwrap_or_default(),
        Err(_) => json!({}),
    };
    let total = page["estimated_total"].as_u64().unwrap_or_default();
    let parts = page["categories"].as_array().into_iter().flatten();
    let lines = parts.filter_map(|part| {
        let tokens = part["tokens"].as_u64().filter(|tokens| *tokens > 0)?;
        let share = if total > 0 { percent(tokens, total) } else { 0 };
        let label = part["label"].as_str().or(part["id"].as_str())?;
        Some(format!("• {label}: ~{} (~{share}%)", format_commas(tokens)))
    });
    let mut lines: Vec<_> = lines.collect();
    if !lines.is_empty() {
        lines.insert(0, "🧩 **Context breakdown** _(estimated)_".to_owned());
    }
    lines
}
