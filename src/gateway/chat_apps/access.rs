//! Who may use the bot.
//!
//! Ported from `gateway/authz_mixin.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use ferrmes_approval::SlashAccessPolicy;
use ferrmes_channels::{ChatKind, Platform, SessionSource, WhatsAppPeople, python_text};
use ferrmes_tools::is_truthy_value;
use serde_json::Value;
use tracing::{info, warn};

use super::{
    bot_loops::{BotLoopGuard, Chain, Count},
    config::{DM_BEHAVIOR, UnauthorizedDm},
    live::{LiveProfile, Moment, Profiles},
    pairing::{PairingError, PairingStore},
    strangers::Seen,
    strip,
};

const LOG: &str = "gateway.authz_mixin";
/// The ends of the names of variables. The name of the app comes before each one.
const USERS: &str = "ALLOWED_USERS";
const GROUP_USERS: &str = "GROUP_ALLOWED_USERS";
const GROUP_CHATS: &str = "GROUP_ALLOWED_CHATS";
const EVERYWHERE: &str = "GATEWAY_ALLOWED_USERS";

/// The check of each person who writes to the bot.
pub(crate) struct Access {
    pub(super) live: Arc<LiveProfile>,
    others: Arc<Profiles>,
    pub(super) pairing: PairingStore,
    pub(super) bot_loops: BotLoopGuard,
    pub(super) seen: Seen,
    warned_of_chats: AtomicBool,
}

impl Access {
    pub(super) fn new(live: Arc<LiveProfile>, others: Arc<Profiles>) -> Result<Self, PairingError> {
        // A bot only makes codes. The program that approves one changes the allowlist.
        let pairing = PairingStore::open(live.home(), |_| None)?;
        let of_bot = Arc::clone(&live);
        let pairing = pairing.with_people(move || of_bot.people());
        Ok(Self {
            live,
            others,
            pairing,
            bot_loops: BotLoopGuard::default(),
            seen: Seen::default(),
            warned_of_chats: AtomicBool::new(false),
        })
    }

    /// The settings of the chat app that a message comes from. A relay brings the messages of other apps.
    pub(super) fn live_of(&self, source: &SessionSource) -> Arc<LiveProfile> {
        let own = || Arc::clone(&self.live);
        if source.relay.is_none() {
            return own();
        }
        let live = self.others.of(source.platform, self.live.home());
        live.unwrap_or_else(own)
    }

    /// The settings of these apps count as they are now, and not as they are at the first message.
    pub(super) fn get_to_know(&self, platforms: impl IntoIterator<Item = Platform>) {
        for platform in platforms {
            self.others.of(platform, self.live.home());
        }
    }

    /// Whether the sender may use the bot. Another bot may not while it repeats itself in a chat.
    pub(crate) fn may_use(&self, source: &SessionSource) -> bool {
        let live = self.live_of(source);
        // The connector of a relay checks its people. Hermes does not read the lists for them again.
        let now = if source.relay.is_some() {
            live.now()
        } else {
            live.at_an_event()
        };
        self.is_allowed(&now, source)
            && !(source.is_bot
                && self
                    .bot_loops
                    .is_blocked(&now.choices.bot_loops, &source.chat_id))
    }

    /// The same check for the parts of a message that the channel has before it makes a message.
    pub(crate) fn may_press(&self, user: &str, kind: ChatKind, chat: &str, is_bot: bool) -> bool {
        let mut source = SessionSource::new(self.live.app.platform(), chat);
        source.chat_kind = kind;
        source.user_id = (!user.is_empty()).then(|| user.to_owned());
        source.is_bot = is_bot;
        self.may_use(&source)
    }

    pub(super) fn is_allowed(&self, now: &Moment, source: &SessionSource) -> bool {
        if source.relay.is_some() || now.app.checks_senders() || !now.app.is_for_people() {
            return true;
        }
        let is_true = |list: String| ["true", "1", "yes"].contains(&&*list.to_lowercase());
        let is_group = matches!(source.chat_kind, ChatKind::Group | ChatKind::Forum);
        let of_chats = now.group_gate(GROUP_CHATS);
        if (is_group || source.chat_kind == ChatKind::Channel)
            && !source.chat_id.is_empty()
            && (names(&allowed(Some(&of_chats.as_str().into())), &source.chat_id)
                || names(
                    &allowed(now.profile.extra.get("group_allowed_chats")),
                    &source.chat_id,
                ))
        {
            return true;
        }
        if source.is_bot && now.allows_bots() {
            return true;
        }
        let Some(user) = source.user_id.as_deref().filter(|user| !user.is_empty()) else {
            return false;
        };
        if is_true(now.own_gate("ALLOW_ALL_USERS"))
            || self.pairing.is_approved(now.app.name(), user)
        {
            return true;
        }

        let people = now.own_gate(USERS);
        let everywhere = now.gate(EVERYWHERE);
        let of_groups = if is_group {
            now.group_gate(GROUP_USERS)
        } else {
            String::new()
        };
        let has_chats = is_group && !of_chats.is_empty();
        if people.is_empty() && everywhere.is_empty() && of_groups.is_empty() && !has_chats {
            return own_rules_allow(now, source, user).unwrap_or_else(|| {
                extra_allows(now, source.chat_kind, user)
                    || is_true(now.gate("GATEWAY_ALLOW_ALL_USERS"))
            });
        }
        if is_group
            && !source.chat_id.is_empty()
            && self.is_old_chat_entry(&of_groups, &source.chat_id)
        {
            return true;
        }
        let lists = [people, of_groups, everywhere];
        let lists = lists
            .into_iter()
            .flat_map(|list| allowed(Some(&list.into())));
        let lists = lists.collect();
        names(&lists, user)
            || now
                .people()
                .is_some_and(|all| all.are_allowed(&lists, user))
    }

    /// The list of the people of groups named chats before the list of groups existed. The id of a group starts with `-`,
    /// so such an entry still counts.
    fn is_old_chat_entry(&self, list: &str, chat: &str) -> bool {
        let chats: BTreeSet<_> = list
            .split(',')
            .map(strip)
            .filter(|id| id.starts_with('-'))
            .collect();
        if !chats.is_empty() && !self.warned_of_chats.swap(true, Ordering::Relaxed) {
            let shown = chats.iter().copied().collect::<Vec<_>>().join(",");
            let [people, chats] =
                [GROUP_USERS, GROUP_CHATS].map(|list| self.live.app.variable(list));
            warn!(target: "gateway.run", "{people} contains chat-ID-shaped values ({shown}). Treating them as chat IDs for backward compatibility. Move chat IDs to {chats} — the _USERS var is now for sender user IDs.");
        }
        chats.contains(chat)
    }

    /// Counts a message of another bot. False: it gets no answer.
    pub(super) fn admit_bot(&self, now: &Moment, source: &SessionSource, text: &str) -> bool {
        let settings = &now.choices.bot_loops;
        let chat = &source.chat_id;
        let user = source.user_id.as_deref().unwrap_or("None");
        let app = now.app.name();
        if source.is_bot {
            match self.bot_loops.count(settings, chat) {
                Count::Allowed => {}
                Count::Tripped => {
                    warn!(target: LOG, "Bot loop guard is dropping bot messages in {app} chat {chat}: bot {user} sent one message too many for the window, cooling down (gateway.bot_loop_guard in config.yaml).");
                    return false;
                }
                Count::CoolingDown => return false,
            }
        }
        let chain = self.bot_loops.follow(
            settings,
            chat,
            source.user_id.as_deref().unwrap_or_default(),
            text,
            source.is_bot,
        );
        if let Chain::Ended(reason) = chain {
            info!(target: LOG, "Bot loop guard ended a bot exchange in {app} chat {chat} ({reason} from {user}; gateway.bot_loop_guard).");
            return false;
        }
        true
    }

    /// What a stranger gets who writes to the bot directly.
    pub(super) fn for_strangers(now: &Moment) -> UnauthorizedDm {
        let extra = &now.profile.extra;
        let of_all = now.profile.unauthorized_dm;
        if let Some(own) = extra.get(DM_BEHAVIOR) {
            return UnauthorizedDm::parse(Some(own)).unwrap_or(of_all);
        }
        if now.app.ignores_strangers() {
            return UnauthorizedDm::Ignore;
        }
        if of_all != UnauthorizedDm::Pair {
            return of_all;
        }
        let policy = now.own_rules().map_or_else(
            || {
                let policy = extra.get("dm_policy");
                policy
                    .filter(|policy| is_truthy_value(policy))
                    .map_or_default(python_text)
            },
            |rules| rules.direct,
        );
        match strip(&policy).to_lowercase().as_str() {
            "pairing" => UnauthorizedDm::Pair,
            "allowlist" | "disabled" => UnauthorizedDm::Ignore,
            // An owner with a list chose the people. A code would tell a stranger that the bot is here.
            _ if [
                now.own_gate(USERS),
                now.group_gate(GROUP_USERS),
                now.group_gate(GROUP_CHATS),
                now.gate(EVERYWHERE),
            ]
            .iter()
            .any(|list| !list.is_empty()) =>
            {
                UnauthorizedDm::Ignore
            }
            _ => UnauthorizedDm::Pair,
        }
    }

    /// Which slash commands the people of this chat may run.
    pub(crate) fn commands(
        &self,
        source: &SessionSource,
    ) -> Result<SlashAccessPolicy, ferrmes_yaml::YamlError> {
        self.live_of(source).commands(source.chat_kind)
    }
}

impl LiveProfile {
    /// Which slash commands the people of this kind of chat may run.
    pub(super) fn commands(
        &self,
        kind: ChatKind,
    ) -> Result<SlashAccessPolicy, ferrmes_yaml::YamlError> {
        let extra = Value::Object(self.profile().extra.clone());
        // JSON is YAML, and the policy reads YAML.
        let extra = ferrmes_yaml::safe_load(&extra.to_string())?;
        let mut policy = SlashAccessPolicy::for_chat_type(&extra, kind.as_str());
        if let Some(people) = self.people().filter(|_| policy.enabled) {
            policy.same_principal = Some(Arc::new(move |user, admins| {
                people.are_admins(admins, user)
            }));
        }
        Ok(policy)
    }
}

impl Moment {
    /// A list or a switch of the variables. An empty text means that nobody set it.
    fn gate(&self, name: &str) -> String {
        strip(self.variable(name).unwrap_or_default()).to_owned()
    }

    fn own_gate(&self, rest: &str) -> String {
        self.gate(&self.app.variable(rest))
    }

    /// A list about groups. Most apps have none.
    fn group_gate(&self, rest: &str) -> String {
        if self.app.has_group_lists() {
            self.own_gate(rest)
        } else {
            String::new()
        }
    }

    fn allows_bots(&self) -> bool {
        if !self.app.can_allow_bots() {
            return false;
        }
        let mode = self.own_gate("ALLOW_BOTS");
        let mode = if mode.is_empty() {
            self.profile
                .extra
                .get("allow_bots")
                .map_or_default(python_text)
        } else {
            mode
        };
        ["mentions", "all"].contains(&strip(&mode).to_lowercase().as_str())
    }
}

/// What the rules of the bot itself say about a person (`_own_policy_authorizes`). `None`: they say nothing.
fn own_rules_allow(now: &Moment, source: &SessionSource, user: &str) -> Option<bool> {
    let rules = now.own_rules()?;
    let of_groups = || {
        let is_checked = has_senders(now.profile.extra.get("groups"), &source.chat_id);
        (is_checked || rules.groups == "allowlist").then_some(true)
    };
    // A pairing that ended counts at once, so the list of direct messages is read again.
    let direct = || {
        let allows = |people: WhatsAppPeople| people.are_in(&rules.people, user);
        (rules.direct == "allowlist").then(|| now.people().is_some_and(allows))
    };
    match source.chat_kind {
        // The chat can be of either type, so it needs both.
        ChatKind::Ambiguous => match (of_groups(), direct()) {
            (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        ChatKind::Group | ChatKind::Forum | ChatKind::Channel => of_groups(),
        _ => direct(),
    }
}

/// Whether the bot checked the sender in this group with a list of its own (`_adapter_group_has_sender_allowlist`).
fn has_senders(groups: Option<&Value>, chat: &str) -> bool {
    let Some(groups) = groups
        .and_then(Value::as_object)
        .filter(|_| !chat.is_empty())
    else {
        return false;
    };
    let lower = chat.to_lowercase();
    let group = groups.get(chat).filter(|group| group.is_object());
    let group = group
        .or_else(|| {
            let mut same = groups
                .iter()
                .filter(|(name, _)| name.to_lowercase() == lower);
            same.find_map(|(_, group)| group.is_object().then_some(group))
        })
        .or_else(|| groups.get("*"));
    let list = group.and_then(|group| {
        let list = |name| group.get(name).filter(|list| is_truthy_value(list));
        list("allow_from").or_else(|| list("allowFrom"))
    });
    match list {
        Some(Value::String(people)) => !strip(people).is_empty(),
        Some(Value::Array(people)) => people
            .iter()
            .any(|one| !strip(&python_text(one)).is_empty()),
        _ => false,
    }
}

/// The lists of `config.yaml`. They count only if no variable has a list.
fn extra_allows(now: &Moment, kind: ChatKind, user: &str) -> bool {
    let extra = &now.profile.extra;
    let allows = |keys: &[&str]| {
        let mut people: BTreeSet<_> = keys
            .iter()
            .flat_map(|key| allowed(extra.get(*key)))
            .collect();
        if people.is_empty() {
            people = allowed(
                extra
                    .get("allowed_users")
                    .filter(|list| is_truthy_value(list)),
            );
        }
        names(&people, user)
    };
    let direct: &[_] = &["allow_from"];
    let group: &[_] = if now.app.allow_from_covers_groups() {
        &["allow_from", "group_allow_from"]
    } else {
        &["group_allow_from"]
    };
    match kind {
        // The chat can be of either type, so it needs both.
        ChatKind::Ambiguous => allows(group) && allows(direct),
        ChatKind::Group | ChatKind::Forum | ChatKind::Channel => allows(group),
        _ => allows(direct),
    }
}

/// `_coerce_allow_set`: a list, a list as JSON text, or names with commas between them.
fn allowed(list: Option<&Value>) -> BTreeSet<String> {
    let read = list
        .and_then(Value::as_str)
        .filter(|text| text.trim_start().starts_with('['));
    let read = read.and_then(|text| serde_json::from_str::<Vec<Value>>(text).ok());
    let entries = match (read, list) {
        (Some(items), _) => items.iter().map(python_text).collect(),
        (None, Some(Value::Array(items))) => items.iter().map(python_text).collect(),
        (None, None | Some(Value::Null)) => Vec::new(),
        (None, Some(list)) => python_text(list).split(',').map(str::to_owned).collect(),
    };
    let entries = entries.iter().map(|entry| strip(entry));
    entries
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

fn names(allowed: &BTreeSet<String>, id: &str) -> bool {
    allowed.contains("*") || allowed.contains(id)
}
