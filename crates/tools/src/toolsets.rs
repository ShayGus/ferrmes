//! The toolset table, the resolution of toolset names to tools, and the toolsets of a platform or a `--toolsets` flag.
//!
//! Ported from Hermes Agent v1.0.8 `tools/toolsets.py`, `gateway/session_policy.py::_resolve_toolsets`,
//! `hermes_cli/gateway_session_store.py::_creation_policy`, and
//! `agent/skill_utils.py::parse_config_string_list` (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_types::str_repr;
use indexmap::IndexMap;
use serde_json::{Map, Value};
use tracing::{info, warn};

use crate::{
    json_fmt::{python_repr, python_str, strip},
    registry::ToolRegistry,
    toolset_validation::{
        PLATFORMS, ToolsetFacts, is_known_platform_bundle, parse_list_literal,
        parse_platform_toolsets_value, platform_default_toolset, saved_toolset_resolver,
        toolset_allowed_for_platform,
    },
};

/// Shared tool list for CLI and messaging platform bundles (`tools/toolsets.py::_HERMES_CORE_TOOLS`).
pub const HERMES_CORE_TOOLS: [&str; 41] = [
    "web_search",
    "web_extract",
    "terminal",
    "process_manage",
    "read_file",
    "write_file",
    "patch",
    "search_files",
    "vision_analyze",
    "image_generate",
    "skills_list",
    "skill_view",
    "skill_manage",
    "browser_exec",
    "browser_cdp",
    "browser_dialog",
    "browser_vault",
    "text_to_speech",
    "todo_list",
    "memory",
    "session_search",
    "clarify",
    "execute_code",
    "delegate_task",
    "cronjob_manage",
    "kanban_show",
    "kanban_list",
    "kanban_complete",
    "kanban_block",
    "kanban_request_review",
    "kanban_request_changes",
    "kanban_heartbeat",
    "kanban_comment",
    "kanban_create",
    "kanban_link",
    "kanban_unblock",
    "kanban_attach",
    "kanban_attach_url",
    "kanban_attachments",
    "computer_use",
    "manage_connections",
];

/// Webhook-safe tools (`_HERMES_WEBHOOK_SAFE_TOOLS`).
pub const HERMES_WEBHOOK_SAFE_TOOLS: [&str; 4] =
    ["web_search", "web_extract", "vision_analyze", "clarify"];

/// Default-off toolsets stripped from implicit composite expansion (`_DEFAULT_OFF_TOOLSETS`).
pub const DEFAULT_OFF_TOOLSETS: [&str; 8] = [
    "spotify",
    "discord",
    "discord_admin",
    "video",
    "video_gen",
    "x_search",
    "a2a",
    "kanban",
];

/// Configurable toolset keys (`CONFIGURABLE_TOOLSETS` first column).
pub const CONFIGURABLE_TOOLSET_KEYS: [&str; 25] = [
    "web",
    "browser",
    "terminal",
    "file",
    "code_execution",
    "vision",
    "video",
    "image_gen",
    "video_gen",
    "x_search",
    "tts",
    "stt",
    "skills",
    "todo",
    "kanban",
    "memory",
    "context_engine",
    "session_search",
    "connections",
    "clarify",
    "delegation",
    "cronjob",
    "discord",
    "discord_admin",
    "computer_use",
];

/// Toolsets gated by session platform (`TOOLSET_SESSION_PLATFORMS`).
pub const PLATFORM_GATED_TOOLSETS: [(&str, &[&str]); 2] =
    [("onboarding", &["desktop"]), ("catalog", &["desktop"])];

/// The toolsets that a one-shot run never gets, because nobody is there to use them (`ONESHOT_DISABLED_TOOLSETS`).
pub const ONESHOT_DISABLED_TOOLSETS: [&str; 1] = ["clarify"];

/// The engine of `context.engine` that Hermes has itself, with the names that mean it.
const BUILTIN_CONTEXT_ENGINES: [&str; 3] = ["", "default", "compressor"];

/// Retired core platform bundles kept resolvable for existing configs (`RETIRED_CORE_BUNDLES`).
pub const RETIRED_CORE_BUNDLE_NAMES: [&str; 2] = ["hermes-weixin", "hermes-qqbot"];

/// Legacy `_tools`-suffixed toolset names (`_LEGACY_TOOLSET_MAP`).
pub const LEGACY_TOOLSET_MAP: [(&str, &[&str]); 8] = [
    ("web_tools", &["web_search", "web_extract"]),
    ("terminal_tools", &["terminal"]),
    ("vision_tools", &["vision_analyze"]),
    ("image_tools", &["image_generate"]),
    (
        "skills_tools",
        &["skills_list", "skill_view", "skill_manage"],
    ),
    ("cronjob_tools", &["cronjob_manage"]),
    (
        "file_tools",
        &["read_file", "write_file", "patch", "search_files"],
    ),
    ("tts_tools", &["text_to_speech"]),
];

/// One static or resolved toolset definition matching a `TOOLSETS[name]` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsetDef {
    pub description: String,
    pub tools: Vec<String>,
    pub includes: Vec<String>,
    pub posture: bool,
    pub platforms: Option<HashSet<String>>,
}

/// Summary metadata returned by [`get_toolset_info`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsetInfo {
    pub name: String,
    pub description: String,
    pub direct_tools: Vec<String>,
    pub includes: Vec<String>,
    pub resolved_tools: Vec<String>,
    pub tool_count: usize,
    pub is_composite: bool,
}

fn core_tools() -> Vec<String> {
    Vec::from(HERMES_CORE_TOOLS.map(str::to_owned))
}

fn ts(description: &str, tools: Vec<String>, includes: &[&str]) -> ToolsetDef {
    ToolsetDef {
        description: description.to_owned(),
        tools,
        includes: includes.iter().map(|s| (*s).to_owned()).collect(),
        posture: false,
        platforms: None,
    }
}

fn ts_strs(description: &str, tools: &[&str], includes: &[&str]) -> ToolsetDef {
    ts(
        description,
        tools.iter().map(|s| (*s).to_owned()).collect(),
        includes,
    )
}

fn bundle(description: &str, extras: &[&str]) -> ToolsetDef {
    let mut tools = core_tools();
    tools.extend(extras.iter().map(|s| (*s).to_owned()));
    ts(description, tools, &[])
}

fn core_without(excluded: &[&str], keep_kanban: bool) -> Vec<String> {
    core_tools()
        .into_iter()
        .filter(|t| !excluded.contains(&t.as_str()) && (keep_kanban || !t.starts_with("kanban_")))
        .collect()
}

static TOOLSETS: LazyLock<IndexMap<String, ToolsetDef>> = LazyLock::new(toolset_table);

/// The canonical static `TOOLSETS` table of Hermes v1.0.8 `tools/toolsets.py`, in its order.
#[must_use]
pub fn static_toolsets() -> &'static IndexMap<String, ToolsetDef> {
    &TOOLSETS
}

#[expect(
    clippy::too_many_lines,
    reason = "canonical static Hermes v1.0.8 TOOLSETS table"
)]
fn toolset_table() -> IndexMap<String, ToolsetDef> {
    let core = core_tools();
    let browser_tools: Vec<String> = core
        .iter()
        .filter(|t| t.starts_with("browser_"))
        .cloned()
        .collect();
    let kanban_tools: Vec<String> = core
        .iter()
        .filter(|t| t.starts_with("kanban_"))
        .cloned()
        .collect();
    let coding_tools = core_without(
        &[
            "image_generate",
            "text_to_speech",
            "cronjob_manage",
            "computer_use",
        ],
        false,
    );
    let acp_tools: Vec<String> = coding_tools
        .iter()
        .filter(|t| t.as_str() != "clarify")
        .cloned()
        .collect();

    let mut map = IndexMap::new();
    let mut insert = |name: &str, def: ToolsetDef| {
        map.insert(name.to_owned(), def);
    };

    insert(
        "web",
        ts_strs(
            "Web research and content extraction tools",
            &["web_search", "web_extract"],
            &[],
        ),
    );
    insert(
        "search",
        ts_strs(
            "Web search only (no content extraction/scraping)",
            &["web_search"],
            &[],
        ),
    );
    insert(
        "x_search",
        ts_strs(
            "Search X (Twitter) posts and threads via xAI's built-in x_search Responses \
             tool. Read-only public X discovery; use the xurl skill for authenticated X \
             API reads and account actions. Available when xAI credentials are configured \
             (SuperGrok OAuth or XAI_API_KEY). Off by default; enable in `hermes tools` → \
             X (Twitter) Search.",
            &["x_search"],
            &[],
        ),
    );
    insert(
        "vision",
        ts_strs("Image analysis and vision tools", &["vision_analyze"], &[]),
    );
    insert(
        "video",
        ts_strs(
            "Video analysis and understanding tools (opt-in, not in default toolset)",
            &["video_analyze"],
            &[],
        ),
    );
    insert(
        "image_gen",
        ts_strs(
            "Creative generation tools (images)",
            &["image_generate"],
            &[],
        ),
    );
    insert(
        "video_gen",
        ts_strs(
            "Video generation tools. Single ``video_generate`` tool covers text-to-video \
             (prompt only) and image-to-video (prompt + image_url), plus \
             reference-to-video. Provider-specific edit/extend workflows may appear as \
             separate tools. Configure via ``hermes tools`` → Video Generation.",
            &["video_generate", "xai_video_edit", "xai_video_extend"],
            &[],
        ),
    );
    insert(
        "computer_use",
        ts_strs(
            "Background desktop control via cua-driver (macOS/Windows/Linux) — \
             screenshots, mouse, keyboard, scroll, drag. Does NOT steal the user's cursor \
             or keyboard focus. Works with any tool-capable model.",
            &["computer_use"],
            &[],
        ),
    );
    insert(
        "terminal",
        ts_strs(
            "Terminal/command execution and process management tools",
            &["terminal", "process_manage"],
            &[],
        ),
    );
    insert(
        "skills",
        ts_strs(
            "Access, create, edit, and manage skill documents with specialized \
             instructions and knowledge",
            &["skills_list", "skill_view", "skill_manage"],
            &[],
        ),
    );
    insert(
        "browser",
        ts(
            "Browser automation: drive a real browser with Python over CDP (navigate, \
             click, type, extract, screenshots), raw CDP, dialogs and vault logins",
            browser_tools,
            &[],
        ),
    );
    insert(
        "cronjob",
        ts_strs(
            "Cronjob management tool - create, list, update, pause, resume, remove, and \
             trigger scheduled tasks",
            &["cronjob_manage"],
            &[],
        ),
    );
    insert(
        "file",
        ts_strs(
            "File manipulation tools: read, write, patch (with fuzzy matching), and \
             search (content + files)",
            &["read_file", "write_file", "patch", "search_files"],
            &[],
        ),
    );
    insert(
        "tts",
        ts_strs(
            "Text-to-speech: convert text to audio with Edge TTS (free), ElevenLabs, OpenAI, or xAI",
            &["text_to_speech"],
            &[],
        ),
    );
    insert(
        "todo",
        ts_strs(
            "Task planning and tracking for multi-step work",
            &["todo_list"],
            &[],
        ),
    );
    insert(
        "memory",
        ts_strs(
            "Persistent memory across sessions (personal notes + user profile)",
            &["memory"],
            &[],
        ),
    );
    insert(
        "context_engine",
        ts_strs(
            "Runtime tools exposed by the active context engine",
            &[],
            &[],
        ),
    );
    insert(
        "session_search",
        ts_strs(
            "Search and recall past conversations with summarization",
            &["session_search"],
            &[],
        ),
    );
    insert(
        "connections",
        ts_strs(
            "Remote connector discovery, execution, and account authorization",
            &["manage_connections"],
            &[],
        ),
    );
    insert(
        "project",
        ts_strs(
            "Desktop Projects — create/switch named workspaces (GUI sessions only)",
            &["desktop_project"],
            &[],
        ),
    );
    insert(
        "bot_room",
        ts_strs("Verified text-only Group Chat turn capabilities", &[], &[]),
    );
    insert(
        "desktop_ui",
        ts_strs(
            "Desktop GUI affordances — in-app terminal/browser panes, pane focus, \
             reactions, appearance (GUI sessions only)",
            &[
                "read_terminal",
                "close_terminal",
                "desktop_preview",
                "drive_preview",
                "annotate_preview",
                "read_window_below",
                "focus_pane",
                "react_to_message",
                "gui_tour",
                "show_tip",
                "set_theme",
            ],
            &[],
        ),
    );
    insert(
        "onboarding",
        ToolsetDef {
            platforms: Some(["desktop".to_owned()].into_iter().collect()),
            ..ts_strs(
                "First-run onboarding cards; folded in only for the onboarding chat (tui_gateway/methods_onboarding.py)",
                &["setup_beat"],
                &[],
            )
        },
    );
    insert(
        "catalog",
        ToolsetDef {
            platforms: Some(["desktop".to_owned()].into_iter().collect()),
            ..ts_strs(
                "Desktop catalog plugin/skill install requests through the approval card (GUI sessions only)",
                &["manage_catalog"],
                &[],
            )
        },
    );
    insert(
        "clarify",
        ts_strs(
            "Ask the user clarifying questions (multiple-choice or open-ended)",
            &["clarify"],
            &[],
        ),
    );
    insert(
        "code_execution",
        ts_strs(
            "Run Python scripts that call tools programmatically (reduces LLM round trips)",
            &["execute_code"],
            &[],
        ),
    );
    insert(
        "delegation",
        ts_strs(
            "Spawn subagents with isolated context for complex subtasks",
            &["delegate_task"],
            &[],
        ),
    );
    insert(
        "kanban",
        ts(
            "Kanban multi-agent coordination — only active when the agent is spawned by \
             the kanban dispatcher (HERMES_KANBAN_TASK env set). The dispatcher runs \
             inside the gateway by default; see `kanban.dispatch_in_gateway` in \
             config.yaml. Lets workers mark tasks done with structured handoffs, enter \
             first-class review (request_review — not a block), return review changes, \
             block for human input, heartbeat during long ops, comment on threads, attach \
             files, and (for orchestrators) list, unblock, and fan out tasks.",
            kanban_tools,
            &[],
        ),
    );
    insert(
        "discord",
        ts_strs(
            "Discord read and participate tools (fetch messages, search members, create threads)",
            &["discord"],
            &[],
        ),
    );
    insert(
        "discord_admin",
        ts_strs(
            "Discord server management (list channels/roles, pin messages, assign roles)",
            &["discord_admin"],
            &[],
        ),
    );

    insert(
        "debugging",
        ts_strs(
            "Debugging and troubleshooting toolkit",
            &["terminal", "process_manage"],
            &["web", "file"],
        ),
    );
    insert(
        "safe",
        ts_strs(
            "Safe toolkit without terminal access",
            &[],
            &["web", "vision", "image_gen"],
        ),
    );
    insert(
        "coding",
        ToolsetDef {
            posture: true,
            ..ts(
                "Coding-focused toolset: files, terminal, search, web docs, skills, todo, \
                 delegate, vision, browser",
                coding_tools,
                &[],
            )
        },
    );

    insert(
        "hermes-acp",
        ts(
            "Editor integration (VS Code, Zed, JetBrains) — coding-focused tools without \
             messaging, audio, or clarify UI",
            acp_tools,
            &[],
        ),
    );
    insert(
        "hermes-api-server",
        ts(
            "OpenAI-compatible API server — full agent tools accessible via HTTP (no \
             interactive UI tools like clarify or send_message)",
            core_without(&["text_to_speech", "clarify", "computer_use"], false),
            &[],
        ),
    );
    insert(
        "hermes-cli",
        bundle(
            "Full interactive CLI toolset - all default tools plus cronjob management",
            &[],
        ),
    );
    insert(
        "hermes-cron",
        bundle(
            "Default cron toolset - same core tools as hermes-cli; gated by `hermes tools`",
            &[],
        ),
    );
    insert(
        "hermes-telegram",
        bundle(
            "Telegram bot toolset - full access for personal use (terminal has safety checks)",
            &[],
        ),
    );
    insert(
        "hermes-discord",
        bundle(
            "Discord bot toolset - full access (terminal has safety checks via dangerous \
             command approval)",
            &["discord", "discord_admin"],
        ),
    );
    insert(
        "hermes-whatsapp",
        bundle(
            "WhatsApp bot toolset - similar to Telegram (personal messaging, more trusted)",
            &[],
        ),
    );
    insert(
        "hermes-slack",
        bundle(
            "Slack bot toolset - full access for workspace use (terminal has safety checks)",
            &[],
        ),
    );
    insert(
        "hermes-signal",
        bundle(
            "Signal bot toolset - encrypted messaging platform (full access)",
            &[],
        ),
    );
    insert(
        "hermes-bluebubbles",
        bundle(
            "BlueBubbles iMessage bot toolset - Apple iMessage via local BlueBubbles server",
            &[],
        ),
    );
    insert(
        "hermes-email",
        bundle(
            "Email bot toolset - interact with ferrmes via email (IMAP/SMTP)",
            &[],
        ),
    );
    insert(
        "hermes-mattermost",
        bundle(
            "Mattermost bot toolset - self-hosted team messaging (full access)",
            &[],
        ),
    );
    insert(
        "hermes-matrix",
        bundle(
            "Matrix bot toolset - decentralized encrypted messaging (full access)",
            &[],
        ),
    );
    insert(
        "hermes-sms",
        bundle(
            "SMS bot toolset - interact with ferrmes via SMS (Twilio)",
            &[],
        ),
    );
    insert(
        "hermes-webhook",
        ts_strs(
            "Webhook toolset - receive and process external webhook events",
            &HERMES_WEBHOOK_SAFE_TOOLS,
            &[],
        ),
    );
    insert(
        "hermes-gateway",
        ts_strs(
            "Gateway toolset - union of all messaging platform tools",
            &[],
            &[
                "hermes-telegram",
                "hermes-discord",
                "hermes-whatsapp",
                "hermes-slack",
                "hermes-signal",
                "hermes-bluebubbles",
                "hermes-email",
                "hermes-sms",
                "hermes-mattermost",
                "hermes-matrix",
                "hermes-webhook",
            ],
        ),
    );

    map
}

fn retired_core_bundle(name: &str) -> Option<ToolsetDef> {
    match name {
        "hermes-weixin" => Some(bundle(
            "Weixin toolset (retired; Weixin is the weixin plugin)",
            &[],
        )),
        "hermes-qqbot" => Some(bundle(
            "QQ Bot toolset (retired; QQ Bot is the qqbot plugin)",
            &[],
        )),
        _ => None,
    }
}

/// Core's bundle of a platform that left core with tools of its own. It resolves only while the plugin has registered
/// each of those toolsets, because no other code has these tools.
fn left_core_bundle(name: &str, registry: &ToolRegistry) -> Option<ToolsetDef> {
    let (platform, includes): (&str, &[&str]) = match name {
        "hermes-yuanbao" => ("yuanbao", &["yuanbao"]),
        "hermes-feishu" => ("feishu", &["feishu_doc", "feishu_drive"]),
        _ => return None,
    };
    includes
        .iter()
        .all(|toolset| !registry.get_tool_names_for_toolset(toolset).is_empty())
        .then(|| {
            let description = format!("Platform bundle from before {platform} left core");
            ts(&description, core_tools(), includes)
        })
}

/// The tools of the bundle `hermes-<platform>` of a platform that a plugin brought, else none.
pub(crate) fn plugin_platform_bundle(name: &str, registry: &ToolRegistry) -> Vec<String> {
    let Some(platform) = name.strip_prefix("hermes-") else {
        return Vec::new();
    };
    // The names of toolsets have dashes where the names of platforms have underscores.
    let with_underscores = platform.replace('-', "_");
    let Some(platform) = [platform, &with_underscores]
        .into_iter()
        .find(|platform| registry.is_platform_registered(platform))
    else {
        return Vec::new();
    };
    let mut tools: BTreeSet<String> = core_tools().into_iter().collect();
    tools.extend(registry.get_tool_names_for_toolset(platform));
    tools.into_iter().collect()
}

fn is_platform_gated(name: &str) -> bool {
    PLATFORM_GATED_TOOLSETS.iter().any(|(k, _)| *k == name)
}

/// The toolsets that only the registry has: of plugins and of MCP servers.
fn registry_toolset_names(registry: Option<&ToolRegistry>) -> BTreeSet<String> {
    registry.map_or_default(|registry| {
        let names = registry.get_registered_toolset_names().into_iter();
        names.filter(|name| !TOOLSETS.contains_key(name)).collect()
    })
}

fn display_alias(toolset: &str, aliases: &IndexMap<String, String>) -> Option<String> {
    aliases
        .iter()
        .find(|(alias, target)| {
            *target == toolset && !TOOLSETS.contains_key(*alias) && !is_wildcard(alias)
        })
        .map(|(alias, _)| alias.clone())
}

fn is_wildcard(name: &str) -> bool {
    matches!(name, "all" | "*")
}

/// The definition of one toolset, or `None` for an unknown name. With a registry it has the tools that plugins and MCP
/// servers added, without one it is the static table.
#[must_use]
pub fn get_toolset(name: &str, registry: Option<&ToolRegistry>) -> Option<ToolsetDef> {
    let static_def = TOOLSETS
        .get(name)
        .cloned()
        .or_else(|| retired_core_bundle(name));
    let Some(registry) = registry else {
        return static_def;
    };

    let aliases = registry.get_registered_toolset_aliases();
    if let Some(mut def) = static_def {
        let mut tools: BTreeSet<String> = def.tools.into_iter().collect();
        tools.extend(registry.get_tool_names_for_toolset(name));
        // An MCP server with the name of a built-in toolset has an alias of that name. Without its tools here, the
        // static entry would hide them.
        if let Some(target) = aliases.get(name) {
            tools.extend(registry.get_tool_names_for_toolset(target));
        }
        def.tools = tools.into_iter().collect();
        return Some(def);
    }

    let (toolset, description) = if registry_toolset_names(Some(registry)).contains(name) {
        let description = display_alias(name, &aliases).map_or_else(
            || format!("Plugin toolset: {name}"),
            |alias| format!("MCP server '{alias}' tools"),
        );
        (name, description)
    } else if let Some(target) = aliases.get(name) {
        (target.as_str(), format!("MCP server '{name}' tools"))
    } else {
        return left_core_bundle(name, registry);
    };
    Some(ts(
        &description,
        registry.get_tool_names_for_toolset(toolset),
        &[],
    ))
}

/// The names of the toolsets that only the registry has, each as its first alias if it has one.
fn registry_display_names(registry: Option<&ToolRegistry>) -> Vec<String> {
    let aliases = registry.map_or_default(ToolRegistry::get_registered_toolset_aliases);
    registry_toolset_names(registry)
        .into_iter()
        .map(|name| display_alias(&name, &aliases).unwrap_or(name))
        .collect()
}

/// Returns sorted names of all known toolsets (static + plugin display names).
#[must_use]
pub fn get_toolset_names(registry: Option<&ToolRegistry>) -> Vec<String> {
    let mut names: BTreeSet<String> = TOOLSETS.keys().cloned().collect();
    names.extend(registry_display_names(registry));
    names.into_iter().collect()
}

/// Returns all toolset definitions (static + plugin-registered).
#[must_use]
pub fn get_all_toolsets(registry: Option<&ToolRegistry>) -> IndexMap<String, ToolsetDef> {
    let mut result = TOOLSETS.clone();
    for name in registry_display_names(registry) {
        if !result.contains_key(&name)
            && let Some(def) = get_toolset(&name, registry)
        {
            result.insert(name, def);
        }
    }
    let aliases = registry.map_or_default(ToolRegistry::get_registered_toolset_aliases);
    for name in TOOLSETS.keys().filter(|name| aliases.contains_key(*name)) {
        if let Some(merged) = get_toolset(name, registry) {
            result.insert(name.clone(), merged);
        }
    }
    result
}

/// Resolves a toolset and its `includes` to sorted tool names. Without a registry it is the static view.
#[must_use]
pub fn resolve_toolset(name: &str, registry: Option<&ToolRegistry>) -> Vec<String> {
    let mut tools = BTreeSet::new();
    collect_tools(name, registry, &mut HashSet::new(), &mut tools);
    tools.into_iter().collect()
}

/// `visited` ends a circle of includes. A toolset that two others include counts once: its tools are there already.
fn collect_tools(
    name: &str,
    registry: Option<&ToolRegistry>,
    visited: &mut HashSet<String>,
    tools: &mut BTreeSet<String>,
) {
    if is_wildcard(name) {
        // A toolset that only some platforms get is no part of "all": a config must name it.
        for name in get_toolset_names(registry) {
            if !is_platform_gated(&name) {
                collect_tools(&name, registry, &mut visited.clone(), tools);
            }
        }
        return;
    }
    if !visited.insert(name.to_owned()) {
        return;
    }
    match get_toolset(name, registry) {
        Some(def) => {
            tools.extend(def.tools);
            for included in def.includes {
                collect_tools(&included, registry, visited, tools);
            }
        }
        None => tools.extend(registry.map_or_default(|r| plugin_platform_bundle(name, r))),
    }
}

/// True for a name that selects a toolset: a wildcard, a static, retired or registered toolset, or an alias of one.
#[must_use]
pub fn validate_toolset(name: &str, registry: Option<&ToolRegistry>) -> bool {
    is_wildcard(name) || get_toolset(name, registry).is_some()
}

/// Returns a bundle's tools minus `_HERMES_CORE_TOOLS` (one level of `includes`), so disabling a
/// `hermes-*` bundle or posture never strips shared core tools (`bundle_non_core_tools`).
#[must_use]
pub fn bundle_non_core_tools(name: &str, registry: Option<&ToolRegistry>) -> BTreeSet<String> {
    let mut tools: BTreeSet<String> = match get_toolset(name, registry) {
        Some(def) => {
            let included = def.includes.iter();
            let included = included.filter_map(|name| get_toolset(name, registry));
            included
                .flat_map(|def| def.tools)
                .chain(def.tools)
                .collect()
        }
        None => resolve_toolset(name, registry).into_iter().collect(),
    };
    tools.retain(|tool| !HERMES_CORE_TOOLS.contains(&tool.as_str()));
    tools
}

/// Returns detailed info for one toolset (`get_toolset_info`), or `None` if unknown.
#[must_use]
pub fn get_toolset_info(name: &str, registry: Option<&ToolRegistry>) -> Option<ToolsetInfo> {
    let def = get_toolset(name, registry)?;
    let resolved_tools = resolve_toolset(name, registry);
    Some(ToolsetInfo {
        name: name.to_owned(),
        description: def.description,
        direct_tools: def.tools,
        is_composite: !def.includes.is_empty(),
        includes: def.includes,
        tool_count: resolved_tools.len(),
        resolved_tools,
    })
}

fn legacy_toolset_tools(name: &str) -> Option<Vec<String>> {
    LEGACY_TOOLSET_MAP
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, tools)| tools.iter().map(|s| (*s).to_owned()).collect())
}

/// Puts `name` into a set of names that this process has already warned about. True the first time.
fn is_first_warning(warned: &Mutex<BTreeSet<String>>, name: &str) -> bool {
    warned
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.to_owned())
}

/// Adds or removes the tools of each toolset in `names`. `notes` gets the lines that Hermes prints unless it is quiet.
fn apply_toolset_selection(
    tools: &mut HashSet<String>,
    names: &[String],
    registry: Option<&ToolRegistry>,
    disable: bool,
    mut notes: Option<&mut Vec<String>>,
) {
    static WARNED_BUNDLES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let (verb, icon) = if disable {
        ("Disabled", "🚫")
    } else {
        ("Enabled", "✅")
    };
    for name in names {
        let is_bundle = name.starts_with("hermes-");
        let (kind, resolved) = if validate_toolset(name, registry) {
            // A bundle or posture repeats the core tools without owning them. Without all of them, no tool would stay.
            let owns_its_tools =
                !is_bundle && !get_toolset(name, registry).is_some_and(|def| def.posture);
            let resolved: Vec<String> = if disable && !owns_its_tools {
                let resolved: Vec<String> =
                    bundle_non_core_tools(name, registry).into_iter().collect();
                if notes.is_some() && is_bundle && is_first_warning(&WARNED_BUNDLES, name) {
                    info!(
                        target: "tools.toolsets",
                        "agent.disabled_toolsets contains platform-bundle name '{name}'; core tools are preserved \
                         and only its platform-specific tools ({}) are removed. Bundle names usually belong in \
                         `toolsets:`, not `disabled_toolsets` (#33924).",
                        joined_or(&resolved, "none")
                    );
                }
                resolved
            } else {
                resolve_toolset(name, registry)
            };
            ("toolset", resolved)
        } else if let Some(legacy) = legacy_toolset_tools(name) {
            ("legacy toolset", legacy)
        } else {
            if let Some(notes) = &mut notes {
                notes.push(format!("⚠️  Unknown toolset: {name}"));
            }
            continue;
        };

        if let Some(notes) = &mut notes {
            notes.push(format!(
                "{icon} {verb} {kind} '{name}': {}",
                joined_or(&resolved, "no tools")
            ));
        }
        if disable {
            for tool in resolved {
                tools.remove(&tool);
            }
        } else {
            tools.extend(resolved);
        }
    }
}

fn joined_or(names: &[String], none: &str) -> String {
    if names.is_empty() {
        none.to_owned()
    } else {
        names.join(", ")
    }
}

/// Which toolsets a run asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolsetRequest<'a> {
    /// `None` asks for each toolset that every platform gets.
    pub enabled: Option<&'a [String]>,
    /// Always subtracted last, so that a bundle cannot bring a disabled tool back.
    pub disabled: Option<&'a [String]>,
    /// As [`ToolsetFacts::is_kanban_worker`].
    pub is_kanban_worker: bool,
}

/// The tool names that a run asks for, before each tool is checked (`_select_tool_names`).
///
/// `notes` gets the lines that Hermes prints for a user. `None` is its quiet mode.
#[must_use]
pub fn select_tool_names(
    request: ToolsetRequest<'_>,
    registry: Option<&ToolRegistry>,
    mut notes: Option<&mut Vec<String>>,
) -> HashSet<String> {
    let mut tools = HashSet::new();
    if let Some(enabled) = request.enabled {
        let mut enabled = enabled.to_vec();
        if request.is_kanban_worker && !enabled.iter().any(|name| name == "kanban") {
            enabled.push("kanban".to_owned());
        }
        apply_toolset_selection(&mut tools, &enabled, registry, false, notes.as_deref_mut());
    } else {
        for name in get_all_toolsets(registry).keys() {
            if !is_platform_gated(name) {
                tools.extend(resolve_toolset(name, registry));
            }
        }
    }
    apply_toolset_selection(
        &mut tools,
        request.disabled.unwrap_or_default(),
        registry,
        true,
        notes,
    );
    tools
}

/// The tools of the toolsets that a session on `platform` does not get.
#[must_use]
pub fn session_platform_tool_drops(
    platform: &str,
    registry: Option<&ToolRegistry>,
) -> BTreeSet<String> {
    gated_toolsets(platform)
        .flat_map(|name| resolve_toolset(name, registry))
        .collect()
}

fn gated_toolsets(platform: &str) -> impl Iterator<Item = &'static str> {
    PLATFORM_GATED_TOOLSETS
        .iter()
        .filter(move |(_, platforms)| !platforms.contains(&platform))
        .map(|(name, _)| *name)
}

/// `disabled` plus the toolsets that a session on `platform` does not get, and for a one-shot run also the ones that
/// need a user. An agent keeps this list, so that its later tool lists and its delegated children drop them too.
#[must_use]
pub fn session_disabled_toolsets(
    disabled: &[String],
    platform: &str,
    is_one_shot: bool,
) -> Vec<String> {
    let of_one_shot: &[&str] = if is_one_shot {
        &ONESHOT_DISABLED_TOOLSETS
    } else {
        &[]
    };
    let gated = gated_toolsets(platform)
        .chain(of_one_shot.iter().copied())
        .map(str::to_owned)
        .filter(|name| !disabled.contains(name));
    disabled.iter().cloned().chain(gated).collect()
}

/// Parses a `serde_json::Value` config field that may be a list, a Python-literal list
/// string (`'["memory", "web"]'`), or a single scalar string (`agent/skill_utils.py::parse_config_string_list`).
#[must_use]
pub fn parse_config_string_list(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => parse_list_literal(text).unwrap_or_else(|| vec![text.clone()]),
        Value::Array(items) => items.iter().map(python_str).collect(),
        _ => Vec::new(),
    }
}

/// Drops disabled names AND every toolset whose tools are completely stripped by `disabled_names`
/// (`tools/toolsets.py::_prune_toolsets_stripped_by_disabled`, issue #97015).
#[must_use]
pub fn prune_toolsets_stripped_by_disabled(
    enabled_toolsets: &BTreeSet<String>,
    disabled_names: &[String],
    registry: Option<&ToolRegistry>,
) -> BTreeSet<String> {
    // An MCP server without tools yet, or a toolset without static tools, has nothing to strip and stays.
    let resolved: BTreeMap<&String, Vec<String>> = enabled_toolsets
        .iter()
        .filter(|name| !disabled_names.contains(name))
        .map(|name| {
            let is_valid = validate_toolset(name, registry);
            let tools = is_valid.then(|| resolve_toolset(name, registry));
            (name, tools.unwrap_or_default())
        })
        .collect();
    let mut surviving: HashSet<String> = resolved.values().flatten().cloned().collect();
    apply_toolset_selection(&mut surviving, disabled_names, registry, true, None);
    resolved
        .into_iter()
        .filter(|(_, tools)| tools.is_empty() || tools.iter().any(|t| surviving.contains(t)))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The `mcp_servers` section, by the names of the servers.
pub(crate) fn mcp_server_configs(config: &Value) -> Option<&Map<String, Value>> {
    config.get("mcp_servers").and_then(Value::as_object)
}

/// The MCP servers that `config.yaml` or an enabled plugin turns on. A server in the config wins over one with the same
/// name from a plugin.
#[must_use]
pub fn enabled_mcp_server_names(config: &Value, facts: &ToolsetFacts) -> BTreeSet<String> {
    let configured = mcp_server_configs(config);
    let is_configured = |name: &str| configured.is_some_and(|servers| servers.contains_key(name));
    let enabled = configured
        .into_iter()
        .flatten()
        .filter(|(_, server)| server.as_object().is_some_and(is_mcp_server_enabled))
        .map(|(name, _)| name);
    let of_plugins = facts
        .plugin_mcp_servers
        .iter()
        .filter(|name| !is_configured(name));
    enabled.chain(of_plugins).cloned().collect()
}

/// `mcp_server_enabled` of `tools/mcp/models.py`.
fn is_mcp_server_enabled(server: &Map<String, Value>) -> bool {
    boolish(server.get("enabled"), true) && !boolish(server.get("disabled"), false)
}

fn boolish(value: Option<&Value>, default: bool) -> bool {
    let Some(value) = value else {
        return default;
    };
    match value {
        Value::Null => return default,
        Value::Bool(value) => return *value,
        Value::Number(number) => return number.as_f64() != Some(0.0),
        Value::String(text) => match strip(text).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => return true,
            "0" | "false" | "no" | "off" => return false,
            _ => {}
        },
        Value::Array(_) | Value::Object(_) => {}
    }
    warn!(
        target: "tools.mcp.client",
        "MCP config expected a boolean-ish value, got {}; using default={}",
        python_repr(value),
        if default { "True" } else { "False" }
    );
    default
}

/// The toolsets of plugins, each with the platforms that it is on for by default. An empty set is each platform.
fn plugin_toolsets(registry: &ToolRegistry) -> BTreeMap<String, HashSet<String>> {
    let mut toolsets: BTreeMap<String, Option<HashSet<String>>> = BTreeMap::new();
    for entry in registry.get_all_entries() {
        // A toolset of the static table stays a core toolset when a plugin adds a tool to it. Counted as one of a
        // plugin, it would be on for each platform.
        if entry.is_builtin_tool()
            || entry.toolset.starts_with("mcp-")
            || TOOLSETS.contains_key(&entry.toolset)
        {
            continue;
        }
        let platforms = toolsets
            .entry(entry.toolset)
            .or_insert_with(|| Some(HashSet::new()));
        if entry.default_platforms.is_empty() {
            *platforms = None;
        } else if let Some(platforms) = platforms {
            platforms.extend(entry.default_platforms);
        }
    }
    toolsets
        .into_iter()
        .map(|(name, platforms)| (name, platforms.unwrap_or_default()))
        .collect()
}

fn is_configurable(name: &str) -> bool {
    CONFIGURABLE_TOOLSET_KEYS.contains(&name)
}

fn is_platform_default(name: &str) -> bool {
    PLATFORMS.iter().any(|(_, _, default)| *default == name)
        || RETIRED_CORE_BUNDLE_NAMES.contains(&name)
}

/// The configurable toolsets whose static tools are all in `tools`. A tool that a plugin added to a toolset does not
/// keep the toolset out.
fn configurable_subset_of(tools: &HashSet<String>, platform: &str) -> BTreeSet<String> {
    CONFIGURABLE_TOOLSET_KEYS
        .into_iter()
        .filter(|name| {
            let own = resolve_toolset(name, None);
            toolset_allowed_for_platform(name, platform)
                && !own.is_empty()
                && own.iter().all(|tool| tools.contains(tool))
        })
        .map(str::to_owned)
        .collect()
}

/// True for a toolset that a bundle does not turn on. A saved list for a platform is the consent to the toolsets that
/// only this platform has (`discord` on Discord).
fn is_off_by_default(name: &str, platform: &str, is_explicit: bool) -> bool {
    let is_on = if matches!(name, "discord" | "discord_admin") {
        is_explicit && toolset_allowed_for_platform(name, platform)
    } else {
        name == platform
    };
    DEFAULT_OFF_TOOLSETS.contains(&name) && !is_on
}

/// The own definition of a retired bundle wins over an MCP server or a plugin toolset with its name.
fn resolve_preset(name: &str, registry: &ToolRegistry) -> Vec<String> {
    retired_core_bundle(name).map_or_else(|| resolve_toolset(name, Some(registry)), |def| def.tools)
}

/// Turns the saved toolset choices of a home into toolsets and tools.
#[derive(Clone, Copy, Debug)]
pub struct ToolsetResolver<'a> {
    config: &'a Value,
    registry: &'a ToolRegistry,
    facts: &'a ToolsetFacts,
}

impl<'a> ToolsetResolver<'a> {
    /// `config` is the root of `config.yaml` with its defaults.
    #[must_use]
    pub fn new(config: &'a Value, registry: &'a ToolRegistry, facts: &'a ToolsetFacts) -> Self {
        Self {
            config,
            registry,
            facts,
        }
    }

    /// The toolsets that are on for `platform` (`_get_platform_tools`). `include_default_mcp_servers` adds each enabled
    /// MCP server when the saved list names none.
    #[must_use]
    pub fn platform_toolsets(
        &self,
        platform: &str,
        include_default_mcp_servers: bool,
    ) -> BTreeSet<String> {
        let saved = self
            .config
            .get("platform_toolsets")
            .and_then(|rows| rows.get(platform))
            .filter(|row| !row.is_null());
        let names = saved.and_then(|row| {
            let names = parse_platform_toolsets_value(row);
            if names.is_none() && is_first_warning(&WARNED_PLATFORMS, platform) {
                warn!(
                    target: "tools.toolsets",
                    "platform_toolsets.{platform} is {}, expected a YAML list of toolset names (e.g. [terminal, \
                     file, web]) - falling back to the platform default. Run `hermes tools` to reconfigure.",
                    python_repr(row)
                );
            }
            names
        });
        self.toolsets_of(names, platform, include_default_mcp_servers)
    }

    /// `saved` is the explicit list for the platform. `None` takes the default of the platform.
    fn toolsets_of(
        &self,
        saved: Option<Vec<String>>,
        platform: &str,
        include_default_mcp_servers: bool,
    ) -> BTreeSet<String> {
        let is_explicit = saved.is_some();
        // Older versions saved the bundle of the CLI and the API server as "hermes".
        let names: Vec<String> = saved
            .unwrap_or_else(|| vec![platform_default_toolset(platform)])
            .into_iter()
            .flat_map(|name| match name.as_str() {
                "hermes" => vec!["hermes-cli".to_owned(), "hermes-api-server".to_owned()],
                _ => vec![name],
            })
            .collect();
        let is_choice_of_none = is_explicit && names.is_empty();
        let plugins = plugin_toolsets(self.registry);
        let is_known = |name: &String| is_configurable(name) || plugins.contains_key(name);

        let mut enabled = if names.iter().any(is_known) {
            // The bundles in a list that also names toolsets still expand.
            let bundles = names.iter().filter(|name| {
                !is_known(name)
                    && (TOOLSETS.contains_key(*name)
                        || RETIRED_CORE_BUNDLE_NAMES.contains(&name.as_str()))
            });
            let toolsets = names
                .iter()
                .filter(|name| is_known(name) && toolset_allowed_for_platform(name, platform));
            toolsets
                .cloned()
                .chain(self.of_bundles(bundles, platform, is_explicit))
                .collect()
        } else {
            let mut enabled = self.of_bundles(names.iter(), platform, is_explicit);
            // No bundle has this toolset. With credentials it is on although it is off by default.
            if self.facts.has_xai_credentials {
                enabled.insert("x_search".to_owned());
            }
            enabled
        };
        self.recover_platform_native_toolsets(&mut enabled, platform, &plugins);
        enabled.extend(self.plugin_toolsets_for(platform, &names, &plugins));

        if !is_choice_of_none {
            let others = names
                .iter()
                .filter(|name| !is_known(name) && !is_platform_default(name));
            enabled.extend(self.others_and_mcp_servers(
                others.map(String::as_str).collect(),
                names.iter().any(|name| name == "no_mcp"),
                include_default_mcp_servers,
            ));
        }
        // The old way to turn kanban on counts only without a saved list, so that a later opt-out stays.
        if !is_explicit && self.names_kanban_in_old_list() {
            enabled.insert("kanban".to_owned());
        }
        let disabled = self.disabled_names();
        if !disabled.is_empty() {
            enabled = prune_toolsets_stripped_by_disabled(&enabled, &disabled, Some(self.registry));
        }
        // The tools of an engine come with the engine. No list turns them off, except the choice of no tools at all.
        if self.has_plugin_context_engine() && !is_choice_of_none {
            enabled.insert("context_engine".to_owned());
        }
        if is_explicit {
            self.warn_if_all_invalid(platform, &names);
        }
        enabled
    }

    /// The configurable toolsets whose tools the bundles contain.
    fn of_bundles<'n>(
        &self,
        bundles: impl Iterator<Item = &'n String>,
        platform: &str,
        is_explicit: bool,
    ) -> BTreeSet<String> {
        let tools = bundles
            .flat_map(|name| resolve_preset(name, self.registry))
            .collect();
        let mut enabled = configurable_subset_of(&tools, platform);
        enabled.retain(|name| !is_off_by_default(name, platform, is_explicit));
        enabled
    }

    /// Adds the toolsets that the bundle of the platform has but no checklist shows, so that no saved list names them.
    fn recover_platform_native_toolsets(
        &self,
        enabled: &mut BTreeSet<String>,
        platform: &str,
        plugins: &BTreeMap<String, HashSet<String>>,
    ) {
        let tools_of = |name: &str| resolve_toolset(name, Some(self.registry));
        let of_platform: HashSet<String> = tools_of(&platform_default_toolset(platform))
            .into_iter()
            .collect();
        let configurable: HashSet<String> = CONFIGURABLE_TOOLSET_KEYS
            .into_iter()
            .flat_map(tools_of)
            .collect();
        let mut claimed: HashSet<String> = enabled.iter().flat_map(|name| tools_of(name)).collect();
        for (name, def) in &*TOOLSETS {
            let is_skipped = is_configurable(name)
                || plugins.contains_key(name)
                || name.starts_with("hermes-")
                || (DEFAULT_OFF_TOOLSETS.contains(&name.as_str()) && name != platform);
            if is_skipped || def.posture || !def.includes.is_empty() {
                continue;
            }
            let has_all = |tools: &HashSet<String>| def.tools.iter().all(|t| tools.contains(t));
            if !def.tools.is_empty()
                && has_all(&of_platform)
                && !has_all(&configurable)
                && !has_all(&claimed)
            {
                enabled.insert(name.clone());
                claimed.extend(def.tools.iter().cloned());
            }
        }
    }

    /// A toolset of a plugin is on unless it is off by default, is not meant for the platform, or was already offered
    /// for the platform (`known_plugin_toolsets`) and is not in its list.
    fn plugin_toolsets_for(
        &self,
        platform: &str,
        names: &[String],
        plugins: &BTreeMap<String, HashSet<String>>,
    ) -> Vec<String> {
        let offered = self
            .config
            .get("known_plugin_toolsets")
            .and_then(|rows| rows.get(platform))
            .and_then(Value::as_array);
        let was_offered = |name: &str| {
            offered.is_some_and(|known| known.iter().any(|known| known.as_str() == Some(name)))
        };
        plugins
            .iter()
            .filter(|(name, platforms)| {
                names.contains(name)
                    || (!DEFAULT_OFF_TOOLSETS.contains(&name.as_str())
                        && !was_offered(name)
                        && (platforms.is_empty() || platforms.contains(platform)))
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The names of the list that are no known toolset, and the MCP servers. The servers in the list are the only ones
    /// of the platform, else each enabled server is on.
    fn others_and_mcp_servers(
        &self,
        others: BTreeSet<&str>,
        is_without_mcp: bool,
        include_default_mcp_servers: bool,
    ) -> BTreeSet<String> {
        let enabled = enabled_mcp_server_names(self.config, self.facts);
        let configured = mcp_server_configs(self.config);
        let is_server = |name: &str| {
            enabled.contains(name) || configured.is_some_and(|servers| servers.contains_key(name))
        };
        // `mcp-<server>` is the same server, unless one really has that name.
        let others: BTreeSet<&str> = others
            .into_iter()
            .map(|name| match name.strip_prefix("mcp-") {
                Some(server) if !is_server(name) && is_server(server) => server,
                _ => name,
            })
            .collect();
        let (servers, mut result): (BTreeSet<&str>, BTreeSet<&str>) =
            others.into_iter().partition(|name| is_server(name));
        if is_without_mcp {
            result.remove("no_mcp");
        } else if include_default_mcp_servers && servers.is_empty() {
            result.extend(enabled.iter().map(String::as_str));
        } else {
            // A server that is in the list but disabled stays off, and does not turn the others on.
            result.extend(servers.into_iter().filter(|name| enabled.contains(*name)));
        }
        result.into_iter().map(str::to_owned).collect()
    }

    fn names_kanban_in_old_list(&self) -> bool {
        match self.config.get("toolsets") {
            Some(Value::String(text)) => text.contains("kanban"),
            Some(Value::Array(names)) => names.iter().any(|name| name.as_str() == Some("kanban")),
            Some(Value::Object(names)) => names.contains_key("kanban"),
            _ => false,
        }
    }

    fn saved_disabled_toolsets(&self) -> Vec<String> {
        self.config
            .get("agent")
            .and_then(|agent| agent.get("disabled_toolsets"))
            .map_or_default(parse_config_string_list)
    }

    fn disabled_names(&self) -> Vec<String> {
        self.saved_disabled_toolsets()
            .iter()
            .map(|name| strip(name))
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn has_plugin_context_engine(&self) -> bool {
        self.config
            .get("context")
            .and_then(|context| context.get("engine"))
            .and_then(Value::as_str)
            .is_some_and(|engine| {
                let engine = strip(engine).to_lowercase();
                !BUILTIN_CONTEXT_ENGINES.contains(&engine.as_str())
            })
    }

    /// Warns once per platform when no name of its list exists. The agent has no tools there.
    fn warn_if_all_invalid(&self, platform: &str, names: &[String]) {
        let given: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| !name.is_empty())
            .collect();
        let is_valid = saved_toolset_resolver(self.config, self.registry, self.facts);
        let has_valid = given
            .iter()
            .any(|name| is_valid(name) || is_known_platform_bundle(platform, name, self.registry));
        if !given.is_empty() && !has_valid && is_first_warning(&WARNED_PLATFORMS, platform) {
            warn!(
                target: "tools.toolsets",
                "platform '{platform}' has no valid toolsets configured (unknown name(s): {}) - tools will be \
                 unavailable. Run `hermes tools` to reconfigure. See issue #38798.",
                given.join(", ")
            );
        }
    }

    /// What a new CLI session gets: the toolsets of `--toolsets`, or the saved ones of the platform `cli`, without the
    /// disabled ones. `flag` has the values of the flag, `None` when it was not given.
    ///
    /// # Errors
    ///
    /// Returns [`ToolsetsRefusal`] when the flag names something that the session cannot get.
    pub fn cli_toolsets(
        &self,
        flag: Option<&[String]>,
        source: CliSource,
    ) -> Result<CliToolsetSelection, ToolsetsRefusal> {
        let picked = flag.and_then(|values| parse_cli_toolsets_flag(values, source));
        let enabled = match picked {
            Some(picked) => self.picked_toolsets(&picked, source)?,
            None => self.platform_toolsets("cli", true),
        };
        let enabled_toolsets: Vec<String> = enabled.into_iter().collect();
        let disabled_toolsets = session_disabled_toolsets(
            &self.saved_disabled_toolsets(),
            "cli",
            source == CliSource::Oneshot,
        );
        let request = ToolsetRequest {
            enabled: Some(&enabled_toolsets),
            disabled: Some(&disabled_toolsets),
            is_kanban_worker: self.facts.is_kanban_worker,
        };
        let mut selected = select_tool_names(request, Some(self.registry), None);
        for tool in session_platform_tool_drops("cli", Some(self.registry)) {
            selected.remove(&tool);
        }
        let mut selected_tools: Vec<String> = selected.into_iter().collect();
        selected_tools.sort();
        Ok(CliToolsetSelection {
            enabled_toolsets,
            disabled_toolsets,
            selected_tools,
        })
    }

    /// `_resolve_toolsets` of `gateway/session_policy.py` for a client that sent toolsets on `platform`.
    ///
    /// # Errors
    ///
    /// Returns [`ToolsetsRefusal`] when a toolset name is unknown, names a disabled MCP server,
    /// requests `desktop_ui` off desktop, or requests tools unavailable on `platform`.
    pub fn resolve_picked_toolsets(
        &self,
        picked: &[String],
        platform: &str,
        surface_label: &str,
    ) -> Result<BTreeSet<String>, ToolsetsRefusal> {
        let is_valid = saved_toolset_resolver(self.config, self.registry, self.facts);
        let configured = mcp_server_configs(self.config);
        let enabled_servers = enabled_mcp_server_names(self.config, self.facts);
        for name in picked {
            if !is_valid(name) {
                return Err(ToolsetsRefusal::new(&format!(
                    "unknown or invalid toolset name: {}",
                    str_repr(name.as_str())
                )));
            }
            let server = self.server_named_by(name);
            // Without this refusal, a disabled server would count as no server, and each enabled one would be on.
            if let Some(entry) = configured.and_then(|servers| servers.get(server))
                && !enabled_servers.contains(server)
            {
                let why = if entry.is_object() {
                    "is disabled in config"
                } else {
                    "has no usable config entry"
                };
                return Err(ToolsetsRefusal::new(&format!(
                    "MCP server {} {why}",
                    str_repr(server)
                )));
            }
        }
        if platform != "desktop" && picked.iter().any(|name| name == "desktop_ui") {
            return Err(ToolsetsRefusal::new(&format!(
                "desktop_ui is only available on the Desktop, not on {surface_label}"
            )));
        }

        let tools_of = |names: &BTreeSet<String>| -> BTreeSet<String> {
            names
                .iter()
                .flat_map(|name| resolve_toolset(name, Some(self.registry)))
                .collect()
        };
        let requested = tools_of(&picked.iter().cloned().collect());
        let mut enabled = self.toolsets_of(Some(picked.to_vec()), platform, true);
        let unnamed = self.unnamed_extension_toolsets(picked, &enabled_servers);
        let dropped: Vec<String> = enabled.intersection(&unnamed).cloned().collect();
        enabled.retain(|name| !unnamed.contains(name));
        // A bundle can need the built-in tools of a name that a plugin or an MCP server shares. The name stays when the
        // user asked for all its built-in tools. A wider one would give tools that nobody asked for.
        let effective = tools_of(&enabled);
        for name in dropped {
            let own = resolve_toolset(&name, None);
            let is_needed = own
                .iter()
                .any(|tool| requested.contains(tool) && !effective.contains(tool));
            if is_needed && own.iter().all(|tool| requested.contains(tool)) {
                enabled.insert(name);
            }
        }
        let effective = tools_of(&enabled);
        let missing: Vec<&str> = requested
            .difference(&effective)
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            Ok(enabled)
        } else {
            Err(ToolsetsRefusal::new(&format!(
                "not available on this surface: {}",
                missing.join(", ")
            )))
        }
    }

    /// `_resolve_toolsets` of `gateway/session_policy.py` for a client that sent toolsets.
    fn picked_toolsets(
        &self,
        picked: &[String],
        source: CliSource,
    ) -> Result<BTreeSet<String>, ToolsetsRefusal> {
        self.resolve_picked_toolsets(picked, "cli", source.as_str())
    }

    /// The server of `mcp-<server>`, unless one really has that name.
    fn server_named_by<'n>(&self, name: &'n str) -> &'n str {
        let is_configured =
            mcp_server_configs(self.config).is_some_and(|servers| servers.contains_key(name));
        name.strip_prefix("mcp-")
            .filter(|_| !is_configured)
            .unwrap_or(name)
    }

    /// The toolsets of plugins and the MCP servers that `picked` does not name. The resolution turns each of them on,
    /// so without this a choice of one toolset would also get the tools of a plugin.
    fn unnamed_extension_toolsets(
        &self,
        picked: &[String],
        enabled_servers: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        if picked.iter().any(|name| is_wildcard(name)) {
            return BTreeSet::new();
        }
        let is_named = |name: &str| {
            picked
                .iter()
                .any(|picked| picked == name || self.server_named_by(picked) == name)
        };
        plugin_toolsets(self.registry)
            .into_keys()
            .chain(enabled_servers.iter().cloned())
            .filter(|name| !is_named(name))
            .collect()
    }
}

/// The platforms with a warning about their list. Both warnings share it, so that a platform gets one.
static WARNED_PLATFORMS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Which kind of session the CLI starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliSource {
    /// A chat with a user.
    Cli,
    /// One question without a user who could answer (`chat -q`, `-z`).
    Oneshot,
}

impl CliSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Oneshot => "oneshot",
        }
    }
}

/// The toolset names in the values of `--toolsets`, or `None` when the saved toolsets count.
///
/// An empty value is no choice in a chat with a user. Each other value without a name, for example a blank one, is the
/// choice of no toolsets, and so is an empty one in a one-shot run.
#[must_use]
pub fn parse_cli_toolsets_flag(values: &[String], source: CliSource) -> Option<Vec<String>> {
    let is_no_choice = match values {
        [] => true,
        [value] => source == CliSource::Cli && value.is_empty(),
        _ => false,
    };
    (!is_no_choice).then(|| {
        values
            .iter()
            .flat_map(|value| value.split(','))
            .map(strip)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// The toolsets of a new CLI session, for the tool definitions of its agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliToolsetSelection {
    /// Sorted list of enabled toolset names for the CLI session.
    pub enabled_toolsets: Vec<String>,
    /// `agent.disabled_toolsets` and the toolsets that such a session never gets (always subtracted last).
    pub disabled_toolsets: Vec<String>,
    /// Final resolved tool names before `check_fn` availability filtering.
    pub selected_tools: Vec<String>,
}

/// A session cannot start with the toolsets of `--toolsets`. The text is the one that Hermes shows.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid_params (toolsets: {detail})")]
pub struct ToolsetsRefusal {
    detail: String,
}

impl ToolsetsRefusal {
    /// The most characters of a detail that Hermes sends to a client.
    const LONGEST_DETAIL: usize = 160;

    fn new(detail: &str) -> Self {
        let words: Vec<&str> = detail.split_whitespace().collect();
        Self {
            detail: words.join(" ").chars().take(Self::LONGEST_DETAIL).collect(),
        }
    }

    /// The truncated reason text without the outer JSON-RPC wrapper.
    #[must_use]
    pub fn detail(&self) -> &str {
        &self.detail
    }
}
