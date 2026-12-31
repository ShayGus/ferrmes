//! Who may answer a pending approval from a chat.
//!
//! Ported from Hermes Agent v1.0.8 `gateway/approval_actor.py` and `gateway/slash_access.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{borrow::Cow, collections::BTreeSet, fmt, sync::Arc};

use ferrmes_redact::python::is_space;
use ferrmes_yaml::Yaml;

use crate::{config::id_list, prompt::PromptAuthority};

/// Commands that each allowed person keeps.
const ALWAYS_ALLOWED_FOR_USERS: &[&str] = &["help", "whoami"];
const DM_CHAT_TYPES: &[&str] = &["dm", "direct", "private"];

/// A list from before these commands became a part of another one grants what replaced them.
const RETIRED_COMMAND_KEYS: &[(&str, &str)] = &[
    ("subgoal", "goal-add"),
    ("codex-runtime", "model-runtime"),
    ("egress", "status-egress"),
    ("commands", "help-pages"),
    ("topup", "billing"),
    ("reload-mcp", "reload-mcp"),
    ("reload-skills", "reload-skills"),
];

/// True when a sender is one of these admins under another form of the id (`WhatsApp` has two forms).
pub type SamePrincipal = Arc<dyn Fn(&str, &BTreeSet<String>) -> bool + Send + Sync>;

/// Which slash commands the people of one kind of chat may run.
#[derive(Clone, Default)]
pub struct SlashAccessPolicy {
    /// False when the settings name no admin. Then everyone may run each command.
    pub enabled: bool,
    pub admin_user_ids: BTreeSet<String>,
    pub user_allowed_commands: BTreeSet<String>,
    pub same_principal: Option<SamePrincipal>,
}

impl fmt::Debug for SlashAccessPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlashAccessPolicy")
            .field("enabled", &self.enabled)
            .field("admin_user_ids", &self.admin_user_ids)
            .field("user_allowed_commands", &self.user_allowed_commands)
            .finish_non_exhaustive()
    }
}

impl SlashAccessPolicy {
    /// The policy for a chat of this type, from the `extra` settings of its platform.
    #[must_use]
    pub fn for_chat_type(extra: &Yaml, chat_type: &str) -> Self {
        let chat_type = chat_type.trim_matches(is_space).to_lowercase();
        if DM_CHAT_TYPES.contains(&chat_type.as_str()) {
            return Self::for_direct_chat(extra);
        }
        if !chat_type.is_empty() {
            return Self::for_group(extra);
        }
        // The chat can be of either type, so it gets only what both allow.
        let (direct, group) = (Self::for_direct_chat(extra), Self::for_group(extra));
        match (direct.enabled, group.enabled) {
            (true, true) => Self {
                enabled: true,
                admin_user_ids: &direct.admin_user_ids & &group.admin_user_ids,
                user_allowed_commands: &direct.user_allowed_commands & &group.user_allowed_commands,
                same_principal: None,
            },
            (true, false) => direct,
            _ => group,
        }
    }

    fn for_direct_chat(extra: &Yaml) -> Self {
        let mut commands = commands_in(extra, "user_allowed_commands");
        if commands.is_empty() {
            commands = commands_in(extra, "group_user_allowed_commands");
        }
        Self::with(ids_in(extra, "allow_admin_from"), commands)
    }

    fn for_group(extra: &Yaml) -> Self {
        Self::with(
            ids_in(extra, "group_allow_admin_from"),
            commands_in(extra, "group_user_allowed_commands"),
        )
    }

    fn with(admin_user_ids: BTreeSet<String>, user_allowed_commands: BTreeSet<String>) -> Self {
        Self {
            enabled: !admin_user_ids.is_empty(),
            admin_user_ids,
            user_allowed_commands,
            same_principal: None,
        }
    }

    fn is_admin(&self, user_id: &str) -> bool {
        let is_same = |same: &SamePrincipal| same(user_id, &self.admin_user_ids);
        !self.enabled
            || (!user_id.is_empty()
                && (self.admin_user_ids.contains(user_id)
                    || self.same_principal.as_ref().is_some_and(is_same)))
    }

    /// Whether this person may run a command. An empty id is an unknown person.
    #[must_use]
    pub fn can_run(&self, user_id: &str, command: &str) -> bool {
        let allowed = &self.user_allowed_commands;
        self.is_admin(user_id)
            || ALWAYS_ALLOWED_FOR_USERS.contains(&command)
            || (!command.is_empty() && allowed.contains(command))
            // Whoever may approve a request may also refuse it.
            || (command == "deny" && allowed.contains("approve"))
    }
}

fn ids_in(extra: &Yaml, name: &str) -> BTreeSet<String> {
    let ids = extra.get(name).map(id_list);
    ids.unwrap_or_default().into_iter().collect()
}

fn commands_in(extra: &Yaml, name: &str) -> BTreeSet<String> {
    let names = ids_in(extra, name).into_iter().map(|name| {
        let name = name.trim_start_matches('/').to_lowercase();
        let key = name.replace('_', "-");
        let replaced = RETIRED_COMMAND_KEYS.iter().find(|(old, _)| *old == key);
        replaced.map_or(name, |(_, new)| (*new).to_owned())
    });
    names.filter(|name| !name.is_empty()).collect()
}

/// Where the slash commands of the person who answers come from.
#[derive(Clone, Copy, Debug)]
pub enum AnswerPolicy<'a> {
    /// The `extra` settings of the platform. The chat type of the request picks the people.
    Extra(&'a Yaml),
    /// The policy of the chat that the answer came from.
    Chat(&'a SlashAccessPolicy),
}

impl AnswerPolicy<'_> {
    fn for_chat_type(&self, chat_type: &str) -> Cow<'_, SlashAccessPolicy> {
        match self {
            Self::Extra(extra) => Cow::Owned(SlashAccessPolicy::for_chat_type(extra, chat_type)),
            Self::Chat(policy) => Cow::Borrowed(policy),
        }
    }
}

/// The person in a chat who answers a request.
#[derive(Clone, Copy, Debug)]
pub struct Answerer<'a> {
    pub actor_id: &'a str,
    pub policy: AnswerPolicy<'a>,
    /// False for a sender whom no list of allowed people let in.
    pub admitted: bool,
}

/// Whether this person may give the answer `choice` to the request with this authority.
#[must_use]
pub fn may_answer(authority: &PromptAuthority, answerer: &Answerer<'_>, choice: &str) -> bool {
    refusal(authority, answerer, choice).is_none()
}

/// What a person reads who may not give the answer `choice`. Nothing if they may.
#[must_use]
pub fn answer_refusal(
    authority: &PromptAuthority,
    answerer: &Answerer<'_>,
    choice: &str,
) -> Option<String> {
    refusal(authority, answerer, choice).map(|refusal| refusal.text())
}

/// What a person reads who may not say yes or no to the slash command `command` of somebody. An answer runs the
/// command, so the person also needs the right to it (`slash_confirm_refusal`).
#[must_use]
pub fn command_refusal(
    authority: &PromptAuthority,
    answerer: &Answerer<'_>,
    command: &'static str,
) -> Option<String> {
    let policy = answerer.policy.for_chat_type(&authority.chat_type);
    refusal_of_command(authority, answerer, &policy, command).map(|refusal| refusal.text())
}

/// Which rule keeps a person from answering a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AnswerRefusal {
    /// Only an admin or a person on the list may answer.
    NotListed,
    /// The chat lets only admins run the command that gives this answer.
    AdminOnly(&'static str),
    /// Only the person with this name asked for the action.
    NotRequester(String),
}

impl AnswerRefusal {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::NotListed => {
                "Only an admin or a listed approver can answer this approval.".to_owned()
            }
            Self::AdminOnly(command) => format!("⛔ /{command} is admin-only here."),
            Self::NotRequester(name) => format!("Only {name} can answer this approval."),
        }
    }
}

/// `_refusal`: nothing if this person may answer.
pub(crate) fn refusal(
    authority: &PromptAuthority,
    answerer: &Answerer<'_>,
    choice: &str,
) -> Option<AnswerRefusal> {
    let actor = answerer.actor_id.trim_matches(is_space);
    let policy = answerer.policy.for_chat_type(&authority.chat_type);
    let is_listed = |id: &str| authority.approvers.iter().any(|approver| approver == id);
    let is_approver =
        !actor.is_empty() && (is_listed(actor) || policy.admin_user_ids.contains(actor));
    if authority.approvers_only {
        // The person who asked is not an approver here, and `*` names nobody. Everyone who was let in may still refuse.
        let may_answer = if choice == "deny" && answerer.admitted {
            !actor.is_empty()
        } else {
            is_approver && !is_listed("*")
        };
        return (!may_answer).then_some(AnswerRefusal::NotListed);
    }
    let command = if choice == "deny" { "deny" } else { "approve" };
    refusal_of_command(authority, answerer, &policy, command)
}

fn refusal_of_command(
    authority: &PromptAuthority,
    answerer: &Answerer<'_>,
    policy: &SlashAccessPolicy,
    command: &'static str,
) -> Option<AnswerRefusal> {
    let actor = answerer.actor_id.trim_matches(is_space);
    let is_listed = |id: &str| authority.approvers.iter().any(|approver| approver == id);
    if is_listed("*") {
        if policy.enabled && !policy.can_run(actor, command) {
            return Some(AnswerRefusal::AdminOnly(command));
        }
        if answerer.admitted {
            return None;
        }
    }
    let is_requester_or_approver = actor == authority.requester_id
        || is_listed(actor)
        || policy.admin_user_ids.contains(actor);
    if !actor.is_empty() && is_requester_or_approver {
        return None;
    }
    let names = [&authority.requester_name, &authority.requester_id];
    let name = names.into_iter().find(|name| !name.is_empty());
    Some(name.map_or(AnswerRefusal::NotListed, |name| {
        AnswerRefusal::NotRequester(name.clone())
    }))
}

/// Whether this person may change the settings of the whole chat or profile. A setting that names no admin limits nobody.
pub(crate) fn is_admin(person: &Answerer<'_>) -> bool {
    person.policy.for_chat_type("").is_admin(person.actor_id)
}
