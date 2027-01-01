//! What ferrmes says about the topics of a direct chat.
//!
//! From `locales/en.yaml` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE). They name ferrmes.

pub(super) const NOT_HERE: &str = "The /topic command is only available in Telegram private chats.";
pub(super) const NOT_ALLOWED: &str = "You are not authorized to use /topic on this bot.";
pub(super) const NEEDS_TOPIC: &str = "To restore a session, first create or open a Telegram topic, then send /topic <session-id> inside that topic. To create a new topic, open All Messages and send any message there.";
pub(super) const TOPICS_OFF: &str = "Telegram topics are not enabled for this bot yet.\n\nHow to enable them:\n1. Open @BotFather.\n2. Choose your bot.\n3. Open Bot Settings → Threads Settings.\n4. Turn on Threaded Mode and make sure users are allowed to create new threads.\n\nThen send /topic again.";
pub(super) const USERS_MAY_NOT: &str = "Telegram topics are enabled, but users are not allowed to create topics.\n\nOpen @BotFather → choose your bot → Bot Settings → Threads Settings, then turn off 'Disallow users to create new threads'.\n\nThen send /topic again.";
pub(super) const READY: &str = "Telegram multi-session topics are enabled.\n\nThis topic will be used as an independent ferrmes session. Use /new to replace this topic's current session. For parallel work, open All Messages and send a message there to create another topic.";
pub(in crate::gateway::chat_apps) const LOBBY: &str = "This main chat is reserved for system commands.\n\nTo start a new ferrmes chat, open the All Messages topic at the top of this bot interface and send any message there. Telegram will create a new topic for that message; each topic works as an independent ferrmes session.";
pub(in crate::gateway::chat_apps) const LOBBY_NEW: &str = "To start a new parallel ferrmes chat, open the All Messages topic at the top of this bot interface and send any message there. Telegram will create a new topic for it.\n\nEach topic is an independent ferrmes session. Use /new inside an existing topic only if you want to replace that topic's current session.";
pub(in crate::gateway::chat_apps) const NEW_HEADER: &str = "Started a new ferrmes session in this topic.\n\nTip: for parallel work, open All Messages and send a message there to create a separate topic instead of using /new here. /new replaces the session attached to the current topic.";
pub(super) const HELP: &str = "/topic — enable multi-session DM mode (one bot, many parallel chats)\n\nUsage:\n  /topic             Enable topic mode, or show status if already on\n  /topic help        Show this message\n  /topic off         Disable topic mode and clear topic bindings\n  /topic <id>        Inside a topic: restore a previous session by ID\n\nHow it works:\n1. Run /topic once in this DM — ferrmes checks BotFather Threads\n   Settings are enabled and flips on multi-session mode.\n2. Tap All Messages at the top of the bot and send any message.\n   Telegram creates a new topic for that message; each topic is\n   an independent ferrmes session (fresh history, fresh context).\n3. The root DM becomes a system lobby — send /topic, /status,\n   /help, /usage there. Normal prompts go in a topic.\n4. /new inside a topic resets just that topic's session.\n5. /topic <id> inside a topic restores an old session into it.";
pub(super) const CAPTION: &str = "BotFather → Bot Settings → Threads Settings";
pub(super) const NOT_ON: &str = "Multi-session topic mode is not currently enabled for this chat.";
pub(super) const IS_OFF: &str = "Multi-session topic mode is now OFF for this chat.\n\nExisting topics in Telegram aren't removed — they'll just stop being gated as independent sessions. The root DM works as a normal ferrmes chat again. Run /topic to re-enable later.";
pub(super) const IS_ON: &str = "Telegram multi-session topics are enabled.";
pub(super) const HOW_TO: &str = "To create a new ferrmes chat, open All Messages at the top of this bot interface and send any message there. Telegram will create a new topic for it.";
pub(super) const NO_UNLINKED: &str = "No previous unlinked Telegram sessions found.";
pub(super) const NOT_TELEGRAM: &str =
    "That session is not a Telegram session and cannot be restored into this topic.";
pub(super) const NOT_YOURS: &str = "That session does not belong to this Telegram user.";
pub(super) const LINKED: &str = "That session is already linked to another Telegram topic.";
pub(super) const UNTITLED: &str = "Untitled session";
pub(in crate::gateway::chat_apps) const NEW_TOPIC: &str = "ferrmes Chat";
pub(super) const STEPS: [&str; 2] = [
    "1. Create or open a topic. To create a new one, open All Messages and send any message there.",
    "2. Send /topic <session-id> inside that topic.",
];
