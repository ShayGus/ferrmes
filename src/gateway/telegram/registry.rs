//! The slash commands: their names, what `/help` and the menu of Telegram say about them, and which command a text is.
//!
//! The names, texts and rules are from `hermes_cli/commands.py`, `hermes_cli/commands_platforms.py` and
//! `gateway/platforms/base.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::collections::BTreeSet;

use ferrmes_approval::SlashAccessPolicy;
use ferrmes_channels::{MessageEvent, command_text};
use serde_json::Value;

/// A command that ferrmes runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Start,
    New,
    Topic,
    Retry,
    Undo,
    Title,
    Stop,
    Pause,
    Approve,
    Deny,
    Queue,
    Steer,
    Status,
    Context,
    Whoami,
    Profile,
    SetHome,
    Model,
    Personality,
    Verbose,
    Footer,
    Mute,
    Yolo,
    Approvals,
    Reasoning,
    Busy,
    Help,
    Usage,
}

#[derive(Clone, Copy)]
struct Entry {
    command: Command,
    name: &'static str,
    aliases: &'static [&'static str],
    hint: &'static str,
    description: &'static str,
}

const fn entry(
    command: Command,
    name: &'static str,
    hint: &'static str,
    description: &'static str,
) -> Entry {
    Entry {
        command,
        name,
        aliases: &[],
        hint,
        description,
    }
}

const fn known_as(aliases: &'static [&'static str], entry: Entry) -> Entry {
    Entry { aliases, ..entry }
}

/// In the order of Hermes.
const ALL: [Entry; 28] = [
    entry(
        Command::Start,
        "start",
        "",
        "Acknowledge platform start pings without a reply",
    ),
    known_as(
        &["reset"],
        entry(
            Command::New,
            "new",
            "[name]",
            "Start a new session (fresh session ID + history)",
        ),
    ),
    entry(
        Command::Topic,
        "topic",
        "[off|help|session-id]",
        "Enable or inspect Telegram DM topic sessions",
    ),
    entry(
        Command::Retry,
        "retry",
        "",
        "Retry the last message (resend to agent)",
    ),
    entry(
        Command::Undo,
        "undo",
        "[N]",
        "Back up N user turns and re-prompt (default 1)",
    ),
    entry(
        Command::Title,
        "title",
        "[name]",
        "Set a title for the current session",
    ),
    entry(Command::Stop, "stop", "", "Interrupt the running turn"),
    entry(
        Command::Pause,
        "pause",
        "[reason | off]",
        "Pause new work globally (emergency stop); '/pause off' resumes",
    ),
    entry(
        Command::Approve,
        "approve",
        "[session|always]",
        "Approve a pending dangerous command",
    ),
    entry(
        Command::Deny,
        "deny",
        "[all] [reason]",
        "Deny a pending dangerous command (optionally with a reason)",
    ),
    known_as(
        &["q"],
        entry(
            Command::Queue,
            "queue",
            "<prompt>",
            "Queue a prompt for the next turn",
        ),
    ),
    known_as(
        &["s"],
        entry(
            Command::Steer,
            "steer",
            "<prompt>",
            "Inject a message after the next tool call without interrupting",
        ),
    ),
    entry(
        Command::Status,
        "status",
        "",
        "Show session, model, token, and context info",
    ),
    known_as(
        &["ctx"],
        entry(
            Command::Context,
            "context",
            "[all]",
            "Show detailed context window view with usage gauge, category breakdown, compression stats, and throughput",
        ),
    ),
    entry(
        Command::Whoami,
        "whoami",
        "",
        "Show your slash command access (admin / user)",
    ),
    entry(
        Command::Profile,
        "profile",
        "",
        "Show active profile name and home directory",
    ),
    entry(
        Command::SetHome,
        "sethome",
        "",
        "Set this chat as the home channel",
    ),
    entry(
        Command::Model,
        "model",
        "[model|reset] [--global|--session]",
        "Switch model (session-scoped; --global to persist)",
    ),
    entry(
        Command::Personality,
        "personality",
        "[name]",
        "Set a predefined personality",
    ),
    entry(
        Command::Verbose,
        "verbose",
        "[off|new|all|verbose]",
        "Cycle tool progress display: off -> new -> all -> verbose",
    ),
    entry(
        Command::Footer,
        "footer",
        "[on|off|status]",
        "Toggle gateway runtime-metadata footer on final replies",
    ),
    entry(
        Command::Mute,
        "mute",
        "[duration]",
        "Silence this chat (no replies) until you send /mute again",
    ),
    entry(
        Command::Yolo,
        "yolo",
        "",
        "Toggle YOLO mode (skip all dangerous command approvals)",
    ),
    entry(
        Command::Approvals,
        "approvals",
        "[manual|smart|off]",
        "Show or set the persistent dangerous-command approval mode",
    ),
    entry(
        Command::Reasoning,
        "reasoning",
        "[level|show|hide|full|clamp] [--global]",
        "Manage reasoning effort and display",
    ),
    entry(
        Command::Busy,
        "busy",
        "[queue|steer|interrupt|status]",
        "Control how messages behave while ferrmes is working",
    ),
    entry(Command::Help, "help", "[<page>]", "Show available commands"),
    entry(Command::Usage, "usage", "", "Show token usage"),
];

/// The old names of commands, and how a person writes them now.
const RETIRED: [(&str, &str); 27] = [
    ("set-home", "sethome"),
    ("platform", "platforms"),
    ("gateway", "platforms"),
    ("snapshot", "backup snapshot"),
    ("snap", "backup snapshot"),
    ("export", "backup export"),
    ("import", "backup import"),
    ("sessions", "resume"),
    ("session", "resume"),
    ("switch", "resume"),
    ("reload-mcp", "reload mcp"),
    ("reload-skills", "reload skills"),
    ("focus", "verbose focus"),
    ("battery", "statusbar battery"),
    ("indicator", "statusbar indicator"),
    ("egress", "status"),
    ("codex-runtime", "model --runtime"),
    ("hatch", "pet hatch"),
    ("generate-pet", "pet hatch"),
    ("subgoal", "goal add"),
    ("commands", "help"),
    ("topup", "billing topup"),
    ("subscription", "billing upgrade"),
    ("upgrade", "billing upgrade"),
    ("heartbeat", "loop … --later --forever"),
    ("hb", "loop … --later --forever"),
    ("proactive", "loop"),
];

/// The commands of Hermes for a chat app that ferrmes does not have, with their other names.
const MISSING: [&str; 43] = [
    "save",
    "branch",
    "fork",
    "compress",
    "compact",
    "rollback",
    "discard",
    "bg",
    "btw",
    "agents",
    "tasks",
    "goal",
    "refine",
    "review",
    "loop",
    "plan",
    "moa",
    "resume",
    "diff",
    "fast",
    "voice",
    "autoprune",
    "skills",
    "memory",
    "bundles",
    "learn",
    "init",
    "suggestions",
    "suggest",
    "blueprint",
    "bp",
    "curator",
    "kanban",
    "reload",
    "restart",
    "login",
    "billing",
    "insights",
    "platforms",
    "update",
    "version",
    "v",
    "debug",
];

impl Command {
    fn entry(self) -> &'static Entry {
        // The order of the list is the order of the kinds, except for a mistake that a test would see.
        ALL.iter()
            .find(|entry| entry.command == self)
            .unwrap_or(&ALL[0])
    }

    pub(super) fn name(self) -> &'static str {
        self.entry().name
    }

    fn of(name: &str) -> Option<Self> {
        let entry = ALL
            .iter()
            .find(|entry| entry.name == name || entry.aliases.contains(&name))?;
        Some(entry.command)
    }

    /// Whether the command also works beside a turn that runs.
    pub(super) const fn works_beside_a_turn(self) -> bool {
        matches!(
            self,
            Self::Start
                | Self::New
                | Self::Stop
                | Self::Pause
                | Self::Approve
                | Self::Deny
                | Self::Queue
                | Self::Steer
                | Self::Status
                | Self::Context
                | Self::Profile
                | Self::Verbose
                | Self::Footer
                | Self::Mute
                | Self::Yolo
                | Self::Busy
                | Self::Help
        )
    }
}

/// A command as a person wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) name: String,
    pub(super) args: String,
}

impl Line {
    /// `None`: the message is no command.
    pub(super) fn of(event: &MessageEvent) -> Option<Self> {
        if !event.allow_gateway_control {
            return None;
        }
        let text = command_text(&event.text).strip_prefix('/')?;
        let (word, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let name = word.split('@').next().unwrap_or_default().to_lowercase();
        // A path such as `/usr/bin` is no command.
        if name.is_empty() || name.contains('/') {
            return None;
        }
        // Phones write two hyphens as one long line.
        let args = args.trim_start().replace("——", "--");
        let args = args.replace('—', "--").replace('–', "-");
        Some(Self { name, args })
    }

    pub(super) fn find(&self) -> Found {
        let name = self.name.replace('_', "-");
        if let Some((_, now)) = RETIRED.iter().find(|(old, _)| *old == name) {
            return Found::Renamed(format!("`/{}` is now `/{now}`.", self.name));
        }
        if let Some(command) = Command::of(&name) {
            return Found::Command(command);
        }
        let missing = ["cron"].iter().chain(&MISSING);
        match missing.copied().find(|missing| *missing == name) {
            Some(name) => Found::Missing(name),
            None => Found::Unknown,
        }
    }
}

/// What a command line stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Found {
    Command(Command),
    /// The notice about the new name.
    Renamed(String),
    /// Hermes has this command, and ferrmes does not.
    Missing(&'static str),
    Unknown,
}

/// The commands that a person can find. `/verbose` is one of them only if `display.tool_progress_command` allows it.
fn offered(has_verbose: bool) -> impl Iterator<Item = &'static Entry> {
    ALL.iter()
        .filter(move |entry| has_verbose || entry.command != Command::Verbose)
}

/// `/help`: all commands that this person may run. `/help 2` shows a part of them.
pub(super) fn help(
    args: &str,
    user: &str,
    policy: &SlashAccessPolicy,
    has_verbose: bool,
) -> String {
    let lines: Vec<String> = offered(has_verbose)
        .filter(|entry| policy.can_run(user, entry.name))
        .map(help_line)
        .collect();
    if let Ok(page) = args.trim().parse::<usize>()
        && policy.can_run(user, "help-pages")
    {
        return help_page(&lines, page);
    }
    let mut text = vec!["📖 **ferrmes Commands**\n".to_owned()];
    text.extend(lines);
    text.join("\n")
}

fn help_line(entry: &Entry) -> String {
    let hint = if entry.hint.is_empty() {
        String::new()
    } else {
        format!(" {}", entry.hint)
    };
    let aliases: Vec<_> = entry
        .aliases
        .iter()
        .map(|alias| format!("`/{alias}`"))
        .collect();
    let aliases = if aliases.is_empty() {
        String::new()
    } else {
        format!(" (alias: {})", aliases.join(", "))
    };
    format!("`/{}{hint}` -- {}{aliases}", entry.name, entry.description)
}

fn help_page(lines: &[String], wanted: usize) -> String {
    const SIZE: usize = 15;
    let pages = lines.len().div_ceil(SIZE).max(1);
    let page = wanted.clamp(1, pages);
    let shown = lines.iter().skip((page - 1) * SIZE).take(SIZE);
    let mut text = vec![
        format!(
            "📚 **Commands** ({} total, page {page}/{pages})",
            lines.len()
        ),
        String::new(),
    ];
    text.extend(shown.cloned());
    if pages > 1 {
        let before = (page > 1).then(|| format!("`/help {}` ← prev", page - 1));
        let after = (page < pages).then(|| format!("next → `/help {}`", page + 1));
        let ways: Vec<_> = before.into_iter().chain(after).collect();
        text.extend([String::new(), ways.join(" | ")]);
    }
    if page != wanted {
        text.push(format!(
            "_(Requested page {wanted} was out of range, showing page {page}.)_"
        ));
    }
    text.join("\n")
}

/// The commands that must stay in a short menu, the most useful one first.
const FIRST_IN_MENU: [&str; 21] = [
    "help",
    "new",
    "stop",
    "status",
    "resume",
    "model",
    "debug",
    "restart",
    "update",
    "verbose",
    "approve",
    "deny",
    "queue",
    "steer",
    "bg",
    "btw",
    "reasoning",
    "usage",
    "platforms",
    "profile",
    "whoami",
];

/// The menu of Telegram, and how many commands it has no room for. `extra` are the settings of the platform.
pub(super) fn menu(
    extra: &Value,
    most: usize,
    has_verbose: bool,
) -> (Vec<(String, String)>, usize) {
    let settings = &extra["command_menu"];
    let own: Vec<String> = match &settings["priority"] {
        Value::Array(names) => names
            .iter()
            .filter_map(|name| Some(clean(name.as_str()?)))
            .collect(),
        Value::String(name) => vec![clean(name)],
        _ => Vec::new(),
    };
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let mode = settings["priority_mode"].as_str().unwrap_or_default();
    let mode = mode.trim().to_lowercase();
    let tiers: Vec<&[&str]> = match &*mode {
        "append" => vec![&FIRST_IN_MENU, &own],
        "replace" => vec![&own],
        _ => vec![&own, &FIRST_IN_MENU],
    };
    let mut entries: Vec<&Entry> = offered(has_verbose).collect();
    // The sort keeps the order of Hermes for commands with the same rank.
    entries.sort_by_key(|entry| {
        let rank = |(tier, names): (usize, &&[&str])| {
            let at = names.iter().position(|name| *name == entry.name)?;
            Some((tier, at))
        };
        let found = tiers.iter().enumerate().find_map(rank);
        found.unwrap_or((tiers.len(), 0))
    });
    let hidden = entries.len().saturating_sub(most);
    let rows = entries.into_iter().take(most);
    let rows = rows.map(|entry| (entry.name.to_owned(), entry.description.to_owned()));
    (rows.collect(), hidden)
}

/// `_sanitize_telegram_name`: Telegram takes only these signs in a command. A name that would lose letters is no
/// command any more, so nothing stays of it.
fn clean(name: &str) -> String {
    let name = name.trim().trim_start_matches('/').to_lowercase();
    let name = name.replace('-', "_");
    let is_fine = |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '_';
    if name
        .chars()
        .any(|sign| sign.is_alphanumeric() && !is_fine(sign))
    {
        return String::new();
    }
    let kept: String = name.chars().filter(|sign| is_fine(*sign)).collect();
    let words = kept.split('_').filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join("_")
}

/// What a person who is no admin may run (`user_runnable_commands`). Who may say yes to a command may also say no.
pub(super) fn runnable(policy: &SlashAccessPolicy) -> BTreeSet<&str> {
    let own = &policy.user_allowed_commands;
    let mut runnable: BTreeSet<_> = own.iter().map(String::as_str).collect();
    if runnable.contains("approve") {
        runnable.insert("deny");
    }
    runnable
}

/// Why a person may not run a command. It names up to twelve commands that they may.
pub(super) fn refusal(command: &str, policy: &SlashAccessPolicy) -> String {
    const MOST: usize = 12;
    let own = runnable(policy);
    let suffix = if own.is_empty() {
        "No slash commands are enabled for non-admins on this platform. Ask an admin to add you to allow_admin_from or to \
         set user_allowed_commands."
            .to_owned()
    } else {
        let shown: Vec<_> = own
            .iter()
            .take(MOST)
            .map(|name| format!("/{name}"))
            .collect();
        let more = if own.len() > MOST { "…" } else { "" };
        format!(
            "You can run: {}{more}. Use /whoami for the full list.",
            shown.join(", ")
        )
    };
    format!("⛔ /{command} is admin-only here. {suffix}")
}
