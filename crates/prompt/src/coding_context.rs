//! Coding-context posture detection, operating brief, project facts, and git workspace snapshot.
//!
//! Ported from `agent/coding_context.py` and `hermes_cli/_subprocess_compat.py`
//! (`workspace_git`, `bounded_git_probe`) of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use ferrmes_yaml::Yaml;
use regex::{Regex, bytes::Regex as BytesRegex};
use serde::Serialize;

/// Toolset name collapsed to under `agent.coding_context: focus`.
pub const CODING_TOOLSET: &str = "coding";

/// Header line opening the workspace snapshot block (`agent/coding_context.py::WORKSPACE_BLOCK_HEADER`).
pub const WORKSPACE_BLOCK_HEADER: &str =
    "Workspace (snapshot at session start — re-check with `git` before acting on it):";

/// Interactive surfaces where `auto` / `focus` may adopt the coding posture.
pub const INTERACTIVE_CODING_PLATFORMS: [&str; 5] = ["cli", "tui", "acp", "desktop", ""];

/// Non-coding skill categories demoted to `[names only]` under `focus`.
pub const NON_CODING_SKILL_CATEGORIES: [&str; 18] = [
    "apple",
    "communication",
    "cooking",
    "creative",
    "email",
    "finance",
    "gaming",
    "gifs",
    "health",
    "media",
    "music",
    "note-taking",
    "productivity",
    "shopping",
    "smart-home",
    "social-media",
    "travel",
    "yuanbao",
];

/// Operating brief injected in the stable tier when coding posture is active
/// (`agent/coding_context.py::CODING_AGENT_GUIDANCE`).
pub const CODING_AGENT_GUIDANCE: &str = concat!(
    "You are a coding agent pairing with the user inside their codebase. ",
    "Operate like a careful senior engineer.\n",
    "\n",
    "Gather context first:\n",
    "- Read the relevant files with `read_file` and locate code with ",
    "`search_files` before changing anything. Trace a symbol to its definition ",
    "and usages rather than guessing its shape.\n",
    "- Batch independent lookups: when several reads/searches don't depend on ",
    "each other, issue them together in one turn instead of one at a time.\n",
    "- Never invent files, symbols, APIs, or imports. If you haven't seen it in ",
    "the repo, go look. Don't assume a library is available — check the project ",
    "manifest (pyproject.toml / package.json / Cargo.toml / go.mod) and how ",
    "neighbouring files import it.\n",
    "\n",
    "Make changes through the tools, not the chat:\n",
    "- Edit with `patch`/`write_file`. Do NOT print code blocks to the user as ",
    "a substitute for editing — apply the change, then summarise it. Only show ",
    "code when the user explicitly asks to see it.\n",
    "- Match the project's existing style and conventions; AGENTS.md / ",
    "CLAUDE.md / .cursorrules already in context win over your defaults. Touch ",
    "only what the task needs — no drive-by refactors, renames, or reformatting ",
    "— and add any imports/dependencies your code requires.\n",
    "- If an edit fails to apply, re-read the file to get the current exact ",
    "contents before retrying — don't repeat a stale patch. If the same region ",
    "fails twice, rewrite the enclosing function or file with `write_file` ",
    "instead of attempting a third patch.\n",
    "\n",
    "Verify, and know when to stop:\n",
    "- Use `terminal` for git, builds, tests, and inspection. Run the relevant ",
    "tests/linter/build and confirm they pass before claiming the work is done.\n",
    "- Terminal state persists across calls: current directory and exported ",
    "environment variables carry forward. Activate a virtualenv or export setup ",
    "vars once, then reuse that state instead of re-sourcing it before every ",
    "test command.\n",
    "- Fix root causes, not symptoms: when you find a bug, check sibling call ",
    "paths for the same flaw and fix the class, not just the reported site.\n",
    "- When fixing linter/type errors on a file, stop after about three ",
    "attempts on the same file and ask the user rather than looping.\n",
    "- Track multi-step work with `todo_list`. Reference code as `path:line` instead ",
    "of pasting whole files.\n",
    "\n",
    "Respect the user's repo: don't commit, push, or rewrite history unless ",
    "asked, and never read, print, or commit secrets — leave `.env` and ",
    "credential files alone unless the user explicitly asks. The Workspace ",
    "block below is a snapshot from session start — re-run `git status`/",
    "`git branch` before relying on it. Be concise: lead with the change or ",
    "answer, not a preamble."
);

const TODO_SENTENCE: &str = "- Track multi-step work with `todo_list`. Reference code as `path:line` instead of pasting whole files.";
const NO_TODO_SENTENCE: &str = "- Reference code as `path:line` instead of pasting whole files.";

const EDIT_FORMAT_PATCH_MODELS: [&str; 2] = ["gpt", "codex"];
const EDIT_FORMAT_PATCH_LINE: &str = concat!(
    "- Edit format: author new files with `write_file`; for edits to ",
    "existing code send `patch` a V4A diff in its `patch` argument — including ",
    "single-file edits. It's the edit format you handle most reliably."
);

const EDIT_FORMAT_REPLACE_MODELS: [&str; 16] = [
    "claude", "sonnet", "opus", "haiku", "gemini", "gemma", "deepseek", "qwen", "kimi", "glm",
    "grok", "hermes", "llama", "mistral", "devstral", "minimax",
];
const EDIT_FORMAT_REPLACE_LINE: &str = concat!(
    "- Edit format: author new files with `write_file`; for edits to ",
    "existing code prefer `patch` with `old_string`/`new_string` — match a ",
    "unique snippet and swap it. Reach for a V4A diff in its `patch` argument ",
    "only when an edit genuinely spans several files at once."
);

const PROJECT_MARKERS: [&str; 22] = [
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "requirements.txt",
    "package.json",
    "tsconfig.json",
    "deno.json",
    "Cargo.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    "mix.exs",
    "pubspec.yaml",
    "CMakeLists.txt",
    "Makefile",
    "Dockerfile",
    "AGENTS.md",
    "CLAUDE.md",
    ".cursorrules",
];
const CONTEXT_FILES: [&str; 3] = ["AGENTS.md", "CLAUDE.md", ".cursorrules"];

const CODE_EXTENSIONS: [&str; 42] = [
    ".py", ".pyi", ".ipynb", ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".go", ".rs", ".java",
    ".kt", ".kts", ".scala", ".rb", ".php", ".c", ".h", ".cc", ".cpp", ".hpp", ".cs", ".swift",
    ".m", ".mm", ".dart", ".ex", ".exs", ".lua", ".sh", ".bash", ".zsh", ".sql", ".vue", ".svelte",
    ".r", ".jl", ".hs", ".clj", ".erl", ".pl",
];

const CODE_SCAN_SKIP_DIRS: [&str; 11] = [
    ".git",
    "node_modules",
    "venv",
    ".venv",
    "__pycache__",
    "dist",
    "build",
    "target",
    ".next",
    ".turbo",
    "vendor",
];
const CODE_SCAN_MAX_ENTRIES: usize = 500;

const PY_LOCKFILES: [(&str, &str); 3] = [
    ("uv.lock", "uv"),
    ("poetry.lock", "poetry"),
    ("Pipfile.lock", "pipenv"),
];
const JS_LOCKFILES: [(&str, &str); 5] = [
    ("pnpm-lock.yaml", "pnpm"),
    ("bun.lockb", "bun"),
    ("bun.lock", "bun"),
    ("yarn.lock", "yarn"),
    ("package-lock.json", "npm"),
];
const VERIFY_TARGETS: [&str; 8] = [
    "test",
    "tests",
    "lint",
    "typecheck",
    "check",
    "build",
    "fmt",
    "format",
];
const MAX_VERIFY_COMMANDS: usize = 8;
const MAX_FACT_FILE_BYTES: u64 = 256 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_millis(2_500);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);
const SUBMODULE_TIMEOUT: Duration = Duration::from_secs(5);
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
const SAFE_DIR_TIMEOUT: Duration = Duration::from_secs(5);
const LAZY_PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_INCLUDE_TARGETS: usize = 16;
const MAX_FILTER_KEYS: usize = 256;
const MAX_SUBMODULE_REPOS: usize = 64;
const MIN_WORKSPACE_GIT: (u32, u32, u32) = (2, 31, 0);
const NO_LAZY_FETCH_SINCE: (u32, u32, u32) = (2, 45, 1);

const DISCOVERY_KEYS_REGEXP: &str = concat!(
    r"^(filter\..*\.(clean|smudge|process)|hook\..*\.event|include\.path|includeif\..*\.path",
    r"|extensions\.partialclone|remote\..*\.promisor)$"
);

static FILTER_COMMAND_KEY: LazyLock<BytesRegex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    BytesRegex::new(r"(?is-u)^filter\..*\.(?:clean|smudge|process)$")
        .expect("valid filter key regex")
});

static HOOK_EVENT_KEY: LazyLock<BytesRegex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    BytesRegex::new(r"(?is-u)^hook\.(.*)\.event$").expect("valid hook key regex")
});

static INCLUDE_IF_KEY: LazyLock<BytesRegex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    BytesRegex::new(r"(?i-u)^includeif\..*\.path$").expect("valid includeIf key regex")
});

static INCLUDE_KEY: LazyLock<BytesRegex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    BytesRegex::new(r"(?i-u)^include(?:if\..*)?\.path$").expect("valid include key regex")
});

static PARTIAL_CLONE_KEY: LazyLock<BytesRegex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    BytesRegex::new(r"(?is-u)^(?:extensions\.partialclone|remote\..*\.promisor)$")
        .expect("valid partial clone key regex")
});

static GIT_VERSION_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    Regex::new(r"^git version (\d+)\.(\d+)(?:\.(\d+))?").expect("valid git version regex")
});

/// Normalized `agent.coding_context` mode (`auto`, `focus`, `on`, `off`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodingContextMode {
    #[default]
    Auto,
    Focus,
    On,
    Off,
}

impl CodingContextMode {
    /// The toolsets of a chat for code under `focus`, or `None` otherwise. It is for a chat whose folder was looked at
    /// before (`focus_toolsets`).
    #[must_use]
    pub fn focus_toolsets(self, enabled_mcp_servers: &[String]) -> Option<Vec<String>> {
        if self != Self::Focus {
            return None;
        }
        let mut servers = enabled_mcp_servers.to_vec();
        servers.sort();
        servers.insert(0, CODING_TOOLSET.to_owned());
        Some(servers)
    }

    /// Parse from a string or YAML scalar matching `agent/coding_context.py::_coding_mode`.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "focus" | "strict" | "lean" => Self::Focus,
            "on" | "true" | "yes" | "1" | "always" => Self::On,
            "off" | "false" | "no" | "0" | "never" => Self::Off,
            _ => Self::Auto,
        }
    }

    /// Read `agent.coding_context` from `config.yaml` (defaults to `Auto`).
    #[must_use]
    pub fn from_config(cfg: Option<&Yaml>) -> Self {
        let Some(val) = cfg
            .and_then(|root| root.get("agent"))
            .and_then(|agent| agent.get("coding_context"))
        else {
            return Self::Auto;
        };
        match val {
            Yaml::Bool(true) => Self::On,
            Yaml::Bool(false) => Self::Off,
            Yaml::Null => Self::Auto,
            other => Self::parse(&other.to_text()),
        }
    }
}

/// Edit-format model family (`"patch"` vs `"replace"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditFormatFamily {
    Patch,
    Replace,
}

/// Detect the model's edit-format family (`agent/coding_context.py::_model_family`).
#[must_use]
pub fn model_edit_family(model: Option<&str>) -> Option<EditFormatFamily> {
    let lowered = model.unwrap_or("").to_lowercase();
    if lowered.is_empty() {
        return None;
    }
    if EDIT_FORMAT_PATCH_MODELS.iter().any(|n| lowered.contains(n)) {
        return Some(EditFormatFamily::Patch);
    }
    if EDIT_FORMAT_REPLACE_MODELS
        .iter()
        .any(|n| lowered.contains(n))
    {
        return Some(EditFormatFamily::Replace);
    }
    None
}

/// Operating posture kind (`general` vs `coding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostureKind {
    General,
    Coding,
}

/// Resolved operating posture for a session (`agent/coding_context.py::RuntimeMode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeMode {
    pub kind: PostureKind,
    pub surface: String,
    pub cwd: PathBuf,
    pub config_mode: CodingContextMode,
    pub model: Option<String>,
    pub instructions: String,
    pub user_home: Option<PathBuf>,
    pub temp_dir: Option<PathBuf>,
}

/// Three-part output `(prefix, workspace, trailing)` of `RuntimeMode::system_prompt_parts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodingPromptParts {
    pub prefix: Vec<String>,
    pub workspace: Vec<String>,
    pub trailing: Vec<String>,
}

impl RuntimeMode {
    /// Whether this posture is `coding`.
    #[must_use]
    pub const fn is_coding(&self) -> bool {
        matches!(self.kind, PostureKind::Coding)
    }

    /// Toolset list under `focus` (keeping enabled MCP servers), or `None` otherwise.
    #[must_use]
    pub fn toolset_selection(&self, enabled_mcp_servers: &[String]) -> Option<Vec<String>> {
        self.is_coding()
            .then(|| self.config_mode.focus_toolsets(enabled_mcp_servers))
            .flatten()
    }

    /// Return `(prefix, workspace, trailing)` posture blocks matching
    /// `agent/coding_context.py::RuntimeMode.system_prompt_parts`.
    ///
    /// Pass `workspace_block: Some("")` to replay a pinned "no workspace" result,
    /// `Some(block)` to replay a pinned snapshot, or `None` to probe git/project facts now.
    #[must_use]
    pub fn system_prompt_parts(
        &self,
        valid_tool_names: Option<&HashSet<String>>,
        workspace_block: Option<&str>,
    ) -> CodingPromptParts {
        if !self.is_coding() {
            return CodingPromptParts::default();
        }
        let mut brief = CODING_AGENT_GUIDANCE.to_owned();
        if let Some(tools) = valid_tool_names
            && !tools.contains("todo_list")
        {
            brief = brief.replace(TODO_SENTENCE, NO_TODO_SENTENCE);
        }
        match model_edit_family(self.model.as_deref()) {
            Some(EditFormatFamily::Patch) => {
                brief.push('\n');
                brief.push_str(EDIT_FORMAT_PATCH_LINE);
            }
            Some(EditFormatFamily::Replace) => {
                brief.push('\n');
                brief.push_str(EDIT_FORMAT_REPLACE_LINE);
            }
            None => {}
        }

        let workspace = match workspace_block {
            Some(replayed) => replayed.to_owned(),
            None => build_coding_workspace_block_in(
                &self.cwd,
                self.user_home.as_deref(),
                self.temp_dir.as_deref(),
            ),
        };
        let trailing = if self.instructions.is_empty() {
            Vec::new()
        } else {
            vec![format!(
                "Operator instructions (from config):\n{}",
                self.instructions
            )]
        };

        CodingPromptParts {
            prefix: vec![brief],
            workspace: if workspace.is_empty() {
                Vec::new()
            } else {
                vec![workspace]
            },
            trailing,
        }
    }

    /// Skill categories demoted to `[names only]` (non-empty only under `focus` + coding).
    #[must_use]
    pub fn compact_skill_categories(&self) -> HashSet<&'static str> {
        if !self.is_coding() || self.config_mode != CodingContextMode::Focus {
            return HashSet::new();
        }
        NON_CODING_SKILL_CATEGORIES.into_iter().collect()
    }
}

/// Extract `agent.coding_instructions` (str or list) from `config.yaml`.
#[must_use]
pub fn parse_coding_instructions(cfg: Option<&Yaml>) -> String {
    let Some(val) = cfg
        .and_then(|root| root.get("agent"))
        .and_then(|agent| agent.get("coding_instructions"))
    else {
        return String::new();
    };
    match val {
        Yaml::Null => String::new(),
        Yaml::List(items) => items
            .iter()
            .map(|item| item.to_text().trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_text().trim().to_owned(),
    }
}

/// Resolve the coding posture once for `(platform, cwd, mode, model, instructions)`.
#[must_use]
pub fn resolve_runtime_mode(
    platform: &str,
    cwd: &Path,
    config_mode: CodingContextMode,
    model: Option<&str>,
    instructions: &str,
    user_home: Option<&Path>,
    temp_dir: Option<&Path>,
) -> RuntimeMode {
    let kind = detect_posture(config_mode, platform, cwd, user_home, temp_dir);
    RuntimeMode {
        kind,
        surface: platform.to_owned(),
        cwd: cwd.to_path_buf(),
        config_mode,
        model: model.map(ToOwned::to_owned),
        instructions: instructions.to_owned(),
        user_home: user_home.map(Path::to_path_buf),
        temp_dir: temp_dir.map(Path::to_path_buf),
    }
}

fn git_root(cwd: &Path) -> Option<PathBuf> {
    let current = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    for ancestor in current.ancestors() {
        if ancestor.join(".git").exists() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn marker_root(cwd: &Path, user_home: Option<&Path>, temp_dir: Option<&Path>) -> Option<PathBuf> {
    let current = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let home_resolved = user_home.and_then(|h| fs::canonicalize(h).ok());
    let temp_resolved = temp_dir.map_or_else(env::temp_dir, Path::to_path_buf);
    let temp_resolved = fs::canonicalize(&temp_resolved).unwrap_or(temp_resolved);

    for parent in current.ancestors().take(7) {
        if home_resolved.as_deref() == Some(parent) || temp_resolved.as_path() == parent {
            continue;
        }
        if PROJECT_MARKERS
            .iter()
            .any(|marker| parent.join(marker).exists())
        {
            return Some(parent.to_path_buf());
        }
    }
    None
}

fn has_code_files(root: &Path) -> bool {
    let mut seen = 0usize;
    let mut stack: Vec<(PathBuf, bool)> = vec![(root.to_path_buf(), true)];
    while let Some((dir, is_root)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > CODE_SCAN_MAX_ENTRIES {
                return false;
            }
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let dotted = format!(".{}", ext.to_lowercase());
                    if CODE_EXTENSIONS.contains(&dotted.as_str()) {
                        return true;
                    }
                }
            } else if is_root && path.is_dir() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if !CODE_SCAN_SKIP_DIRS.contains(&name_str.as_ref()) && !name_str.starts_with('.') {
                    stack.push((path, false));
                }
            }
        }
    }
    false
}

fn detect_posture(
    mode: CodingContextMode,
    platform: &str,
    cwd: &Path,
    user_home: Option<&Path>,
    temp_dir: Option<&Path>,
) -> PostureKind {
    match mode {
        CodingContextMode::Off => return PostureKind::General,
        CodingContextMode::On => return PostureKind::Coding,
        CodingContextMode::Auto | CodingContextMode::Focus => {}
    }
    let normalized_platform = platform.trim().to_lowercase();
    if !normalized_platform.is_empty()
        && !INTERACTIVE_CODING_PLATFORMS.contains(&normalized_platform.as_str())
    {
        return PostureKind::General;
    }
    if marker_root(cwd, user_home, temp_dir).is_some() {
        return PostureKind::Coding;
    }
    let home_resolved = user_home.and_then(|h| fs::canonicalize(h).ok());
    if let Some(root) = git_root(cwd)
        && home_resolved.as_deref() != Some(root.as_path())
        && has_code_files(&root)
    {
        return PostureKind::Coding;
    }
    PostureKind::General
}

/// Convenience wrapper matching `agent/coding_context.py::is_coding_context`.
#[must_use]
pub fn is_coding_context(
    platform: &str,
    cwd: &Path,
    config_mode: CodingContextMode,
    user_home: Option<&Path>,
    temp_dir: Option<&Path>,
) -> bool {
    matches!(
        detect_posture(config_mode, platform, cwd, user_home, temp_dir),
        PostureKind::Coding
    )
}

// ── Project facts ─────────────────────────────────────────────────────────────

/// Structured project facts (`agent/coding_context.py::ProjectFacts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProjectFacts {
    pub manifests: Vec<String>,
    pub package_managers: Vec<String>,
    pub verify_commands: Vec<String>,
    pub context_files: Vec<String>,
}

fn read_small(path: &Path) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return String::new();
    };
    if !meta.is_file() || meta.len() > MAX_FACT_FILE_BYTES {
        return String::new();
    }
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned()
}

fn dedup_preserve_order(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

/// Detect manifests, package managers, verify commands, and context files in `root`.
#[must_use]
pub fn detect_project_facts(root: &Path) -> ProjectFacts {
    let mut verify = Vec::new();
    if root.join("scripts").join("run_tests.sh").is_file() {
        verify.push("scripts/run_tests.sh".to_owned());
    }
    if root.join("package.json").is_file() {
        let raw = read_small(&root.join("package.json"));
        let scripts =
            serde_json::from_str::<serde_json::Value>(if raw.is_empty() { "{}" } else { &raw })
                .ok()
                .and_then(|v| v.get("scripts").cloned())
                .and_then(|s| s.as_object().cloned())
                .unwrap_or_default();
        let js_pm = JS_LOCKFILES
            .iter()
            .find(|(lock, _)| root.join(lock).is_file())
            .map_or("npm", |(_, pm)| *pm);
        for target in VERIFY_TARGETS {
            if scripts.contains_key(target) {
                verify.push(format!("{js_pm} run {target}"));
            }
        }
    }
    if root.join("pytest.ini").is_file()
        || read_small(&root.join("pyproject.toml")).contains("[tool.pytest")
    {
        verify.push("pytest".to_owned());
    }
    let makefile = read_small(&root.join("Makefile"));
    if !makefile.is_empty() {
        for target in VERIFY_TARGETS {
            let pattern = format!(r"(?m)^{}\s*:", regex::escape(target));
            if let Ok(re) = Regex::new(&pattern)
                && re.is_match(&makefile)
            {
                verify.push(format!("make {target}"));
            }
        }
    }

    let manifests: Vec<String> = PROJECT_MARKERS
        .iter()
        .filter(|m| !CONTEXT_FILES.contains(m) && root.join(m).is_file())
        .map(|m| (*m).to_owned())
        .collect();

    let package_managers = dedup_preserve_order(
        PY_LOCKFILES
            .iter()
            .chain(JS_LOCKFILES.iter())
            .filter(|(lock, _)| root.join(lock).is_file())
            .map(|(_, pm)| (*pm).to_owned())
            .collect(),
    );

    let mut verify_commands = dedup_preserve_order(verify);
    verify_commands.truncate(MAX_VERIFY_COMMANDS);

    let context_files: Vec<String> = CONTEXT_FILES
        .iter()
        .filter(|c| root.join(c).is_file())
        .map(|c| (*c).to_owned())
        .collect();

    ProjectFacts {
        manifests,
        package_managers,
        verify_commands,
        context_files,
    }
}

// ── Git porcelain parsing & hardened workspace git probe ──────────────────────

/// Parsed `git status --porcelain=2 --branch` summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatusSummary {
    pub head: String,
    pub upstream: String,
    pub ahead: String,
    pub behind: String,
    pub staged: usize,
    pub modified: usize,
    pub untracked: usize,
    pub conflicts: usize,
}

/// Parse `git status --porcelain=2 --branch` output matching `agent/coding_context.py::_parse_status`.
#[must_use]
pub fn parse_git_status_porcelain(porcelain: &str) -> GitStatusSummary {
    let mut summary = GitStatusSummary::default();
    for line in porcelain.lines() {
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            rest.trim().clone_into(&mut summary.head);
        } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
            rest.trim().clone_into(&mut summary.upstream);
        } else if line.starts_with("# branch.ab ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                parts[2]
                    .trim_start_matches('+')
                    .clone_into(&mut summary.ahead);
                parts[3]
                    .trim_start_matches('-')
                    .clone_into(&mut summary.behind);
            }
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            let mut parts = line.splitn(3, ' ');
            let _tag = parts.next();
            if let Some(xy) = parts.next() {
                let mut chars = xy.chars();
                if chars.next().is_some_and(|c| c != '.') {
                    summary.staged += 1;
                }
                if chars.next().is_some_and(|c| c != '.') {
                    summary.modified += 1;
                }
            }
        } else if line.starts_with("u ") {
            summary.conflicts += 1;
        } else if line.starts_with("? ") {
            summary.untracked += 1;
        }
    }
    summary
}

type FileStamp = (u64, u128, u64);
type GitVersion = (u32, u32, u32);
type GitEnv = HashMap<OsString, OsString>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SafeDirCacheKey {
    global: Option<OsString>,
    system: Option<OsString>,
    nosystem: Option<OsString>,
    home: Option<OsString>,
    xdg: Option<OsString>,
    path: Option<OsString>,
    stamps: [Option<FileStamp>; 3],
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GitVersionCacheKey {
    git: PathBuf,
    stamp: FileStamp,
    developer_dir: OsString,
}

type SafeDirCache = Mutex<HashMap<SafeDirCacheKey, Vec<OsString>>>;
type GitVersionCache = Mutex<HashMap<GitVersionCacheKey, GitVersion>>;
type LazyFetchCache = Mutex<HashMap<(PathBuf, GitVersion), bool>>;

static SAFE_DIRECTORY_CACHE: LazyLock<SafeDirCache> = LazyLock::new(|| Mutex::new(HashMap::new()));
static GIT_VERSION_CACHE: LazyLock<GitVersionCache> = LazyLock::new(|| Mutex::new(HashMap::new()));
static LAZY_FETCH_PROBED: LazyLock<LazyFetchCache> = LazyLock::new(|| Mutex::new(HashMap::new()));
static GIT_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(unix)]
#[expect(
    clippy::unnecessary_wraps,
    reason = "non-Unix variant returns None when git config bytes are not valid UTF-8"
)]
fn os_from_bytes(bytes: &[u8]) -> Option<OsString> {
    use std::os::unix::ffi::OsStringExt;
    Some(OsString::from_vec(bytes.to_vec()))
}

#[cfg(not(unix))]
fn os_from_bytes(bytes: &[u8]) -> Option<OsString> {
    std::str::from_utf8(bytes).ok().map(OsString::from)
}

#[cfg(unix)]
fn os_to_bytes(value: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_to_bytes(value: &OsStr) -> Vec<u8> {
    value.to_string_lossy().into_owned().into_bytes()
}

fn path_from_bytes(bytes: &[u8]) -> Option<PathBuf> {
    os_from_bytes(bytes).map(PathBuf::from)
}

fn trim_ascii_ws_bytes(bytes: &[u8]) -> &[u8] {
    let is_ws = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let start = bytes.iter().position(|b| !is_ws(b)).unwrap_or(bytes.len());
    let end = bytes[start..]
        .iter()
        .rposition(|b| !is_ws(b))
        .map_or(start, |idx| start + idx + 1);
    &bytes[start..end]
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    #[cfg(unix)]
    let ino = {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    };
    #[cfg(not(unix))]
    let ino = 0;
    Some((meta.len(), mtime_ns, ino))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn workspace_base_env(base: &HashMap<OsString, OsString>) -> HashMap<OsString, OsString> {
    let mut env_map = base.clone();
    for key in [
        "GIT_CONFIG",
        "GIT_EXEC_PATH",
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        env_map.remove(OsStr::new(key));
    }
    #[cfg(not(windows))]
    if let Some(path_val) = env_map.get(OsStr::new("PATH")).cloned() {
        let abs_entries: Vec<PathBuf> = env::split_paths(&path_val)
            .filter(|entry| !entry.as_os_str().is_empty() && entry.is_absolute())
            .collect();
        if let Ok(joined) = env::join_paths(abs_entries) {
            env_map.insert(OsString::from("PATH"), joined);
        }
    }
    env_map
}

#[cfg(target_os = "macos")]
fn is_usable_git_executable(git: &Path, env_map: &HashMap<OsString, OsString>) -> bool {
    const APPLE_GIT_STUB: &str = "/usr/bin/git";
    let Ok(resolved_git) = fs::canonicalize(git) else {
        return false;
    };
    let stub = fs::canonicalize(APPLE_GIT_STUB).unwrap_or_else(|_| PathBuf::from(APPLE_GIT_STUB));
    if resolved_git != stub {
        return true;
    }
    let has_dev_git = |dev_dir: &Path| {
        [dev_dir.to_path_buf(), dev_dir.join("Contents/Developer")]
            .into_iter()
            .any(|root| is_executable_file(&root.join("usr/bin/git")))
    };
    if let Some(dev) = env_map.get(OsStr::new("DEVELOPER_DIR")) {
        let trimmed = dev.to_string_lossy();
        let trimmed = trimmed.trim();
        if !trimmed.is_empty() {
            return has_dev_git(Path::new(trimmed));
        }
    }
    run_git_bounded_bytes(
        Path::new("/usr/bin/xcode-select"),
        &[OsStr::new("-p")],
        env_map,
        DISCOVERY_TIMEOUT,
    )
    .is_some_and(|(code, out)| {
        code == 0 && {
            let text = String::from_utf8_lossy(&out);
            let dir = text.trim();
            !dir.is_empty() && has_dev_git(Path::new(dir))
        }
    })
}

#[cfg(not(target_os = "macos"))]
const fn is_usable_git_executable(_git: &Path, _env_map: &HashMap<OsString, OsString>) -> bool {
    true
}

fn find_git_binary_in(env_map: &HashMap<OsString, OsString>) -> Option<PathBuf> {
    let default_path = OsString::from("/bin:/usr/bin");
    let path_var = env_map.get(OsStr::new("PATH")).or({
        #[cfg(not(windows))]
        {
            Some(&default_path)
        }
        #[cfg(windows)]
        {
            None
        }
    })?;
    let bin_name = if cfg!(windows) { "git.exe" } else { "git" };
    for dir in env::split_paths(path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        #[cfg(not(windows))]
        if !dir.is_absolute() {
            continue;
        }
        let candidate = dir.join(bin_name);
        if is_executable_file(&candidate) {
            let abs = if candidate.is_absolute() {
                candidate
            } else {
                env::current_dir().ok()?.join(candidate)
            };
            if is_usable_git_executable(&abs, env_map) {
                return Some(abs);
            }
            return None;
        }
    }
    None
}

fn safe_directory_cache_key(base_env: &GitEnv) -> SafeDirCacheKey {
    let home = base_env
        .get(OsStr::new("HOME"))
        .map_or_default(PathBuf::from);
    let xdg = base_env
        .get(OsStr::new("XDG_CONFIG_HOME"))
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    let system_cfg = base_env
        .get(OsStr::new("GIT_CONFIG_SYSTEM"))
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("/etc/gitconfig"), PathBuf::from);
    let global_cfg = base_env
        .get(OsStr::new("GIT_CONFIG_GLOBAL"))
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".gitconfig"), PathBuf::from);
    let xdg_cfg = xdg.join("git").join("config");
    SafeDirCacheKey {
        global: base_env.get(OsStr::new("GIT_CONFIG_GLOBAL")).cloned(),
        system: base_env.get(OsStr::new("GIT_CONFIG_SYSTEM")).cloned(),
        nosystem: base_env.get(OsStr::new("GIT_CONFIG_NOSYSTEM")).cloned(),
        home: base_env.get(OsStr::new("HOME")).cloned(),
        xdg: base_env.get(OsStr::new("XDG_CONFIG_HOME")).cloned(),
        path: base_env.get(OsStr::new("PATH")).cloned(),
        stamps: [
            file_stamp(&system_cfg),
            file_stamp(&global_cfg),
            file_stamp(&xdg_cfg),
        ],
    }
}

fn user_safe_directories(git: &Path, base_env: &HashMap<OsString, OsString>) -> Vec<OsString> {
    let cache_key = safe_directory_cache_key(base_env);
    {
        let guard = SAFE_DIRECTORY_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cached) = guard.get(&cache_key) {
            return cached.clone();
        }
    }

    let mut query_env = base_env.clone();
    query_env.remove(OsStr::new("GIT_CONFIG_PARAMETERS"));
    query_env.remove(OsStr::new("GIT_CONFIG_COUNT"));
    query_env.retain(|k, _| {
        let s = k.to_string_lossy();
        !s.starts_with("GIT_CONFIG_KEY_") && !s.starts_with("GIT_CONFIG_VALUE_")
    });
    query_env.insert(OsString::from("GIT_TERMINAL_PROMPT"), OsString::from("0"));

    let mut values = Vec::new();
    for scope in ["--system", "--global"] {
        let Some((0, out)) = run_git_bounded_bytes(
            git,
            &[
                OsStr::new("config"),
                OsStr::new(scope),
                OsStr::new("-z"),
                OsStr::new("--get-all"),
                OsStr::new("safe.directory"),
            ],
            &query_env,
            SAFE_DIR_TIMEOUT,
        ) else {
            continue;
        };
        let mut records: Vec<&[u8]> = out.split(|&b| b == 0).collect();
        if records.last().is_some_and(|r| r.is_empty()) {
            records.pop();
        }
        for rec in records {
            if let Some(val) = os_from_bytes(rec) {
                values.push(val);
            }
        }
    }

    SAFE_DIRECTORY_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(cache_key, values.clone());
    values
}

fn noninteractive_git_env_from(
    git: &Path,
    base_env: &HashMap<OsString, OsString>,
) -> HashMap<OsString, OsString> {
    // Capture safe.directory entries before blanking GIT_CONFIG_GLOBAL/SYSTEM.
    let safe_directories = user_safe_directories(git, base_env);

    let mut env_map = base_env.clone();
    for key in [
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
    ] {
        env_map.remove(OsStr::new(key));
    }
    env_map.retain(|k, _| {
        let s = k.to_string_lossy();
        !s.starts_with("GIT_CONFIG_KEY_") && !s.starts_with("GIT_CONFIG_VALUE_")
    });

    let devnull = if cfg!(windows) { "NUL" } else { "/dev/null" };
    for (k, v) in [
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GCM_INTERACTIVE", "Never"),
        ("GIT_CONFIG_GLOBAL", devnull),
        ("GIT_CONFIG_SYSTEM", devnull),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_PAGER", "cat"),
        ("PAGER", "cat"),
        ("GIT_EDITOR", "true"),
    ] {
        env_map.insert(OsString::from(k), OsString::from(v));
    }

    let static_overrides: [(&str, &str); 15] = [
        ("credential.helper", ""),
        ("core.askPass", ""),
        ("core.fsmonitor", "false"),
        ("core.untrackedCache", "false"),
        ("core.hooksPath", devnull),
        ("core.pager", "cat"),
        ("core.editor", "true"),
        ("sequence.editor", "true"),
        ("diff.external", ""),
        ("format.pretty", "medium"),
        ("core.alternateRefsCommand", "true"),
        ("color.ui", "false"),
        ("color.diff", "false"),
        ("diff.suppressBlankEmpty", "false"),
        ("core.sshCommand", "ssh -o BatchMode=yes"),
    ];

    let mut idx = 0usize;
    for (k, v) in static_overrides {
        env_map.insert(
            OsString::from(format!("GIT_CONFIG_KEY_{idx}")),
            OsString::from(k),
        );
        env_map.insert(
            OsString::from(format!("GIT_CONFIG_VALUE_{idx}")),
            OsString::from(v),
        );
        idx += 1;
    }
    for value in safe_directories {
        env_map.insert(
            OsString::from(format!("GIT_CONFIG_KEY_{idx}")),
            OsString::from("safe.directory"),
        );
        env_map.insert(OsString::from(format!("GIT_CONFIG_VALUE_{idx}")), value);
        idx += 1;
    }
    env_map.insert(
        OsString::from("GIT_CONFIG_COUNT"),
        OsString::from(idx.to_string()),
    );
    env_map
}

fn run_git_bounded_bytes(
    git: &Path,
    args: &[&OsStr],
    env_map: &HashMap<OsString, OsString>,
    timeout: Duration,
) -> Option<(i32, Vec<u8>)> {
    let mut out_file = temp_unlinked_file().ok()?;
    let err_file = temp_unlinked_file().ok()?;
    let out_dup = out_file.try_clone().ok()?;

    let mut cmd = Command::new(git);
    cmd.args(args)
        .env_clear()
        .envs(env_map)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out_dup))
        .stderr(Stdio::from(err_file));

    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    drop(child.kill());
                    drop(child.wait());
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    };

    out_file.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    out_file.read_to_end(&mut bytes).ok()?;
    Some((status.code().unwrap_or(-1), bytes))
}

fn temp_unlinked_file() -> std::io::Result<File> {
    let dir = env::temp_dir();
    let pid = std::process::id();
    let seq = GIT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nonce = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("ferrmes-git-probe-{pid}-{seq}-{nonce}.tmp"));
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    drop(fs::remove_file(&path));
    Ok(file)
}

fn read_git_version(git: &Path, env_map: &HashMap<OsString, OsString>) -> Option<(u32, u32, u32)> {
    let (0, out) =
        run_git_bounded_bytes(git, &[OsStr::new("--version")], env_map, VERSION_TIMEOUT)?
    else {
        return None;
    };
    let text = String::from_utf8_lossy(&out);
    let caps = GIT_VERSION_RE.captures(text.trim())?;
    let major: u32 = caps.get(1)?.as_str().parse().ok()?;
    let minor: u32 = caps.get(2)?.as_str().parse().ok()?;
    let patch: u32 = caps.get(3).map_or(Ok(0), |m| m.as_str().parse()).ok()?;
    Some((major, minor, patch))
}

fn workspace_git_version(
    git: &Path,
    env_map: &HashMap<OsString, OsString>,
) -> Option<(u32, u32, u32)> {
    let stamp = file_stamp(git)?;
    let developer_dir = env_map
        .get(OsStr::new("DEVELOPER_DIR"))
        .cloned()
        .unwrap_or_default();
    #[cfg(target_os = "macos")]
    if developer_dir.is_empty()
        && fs::canonicalize(git).ok() == fs::canonicalize("/usr/bin/git").ok()
    {
        return read_git_version(git, env_map);
    }
    let key = GitVersionCacheKey {
        git: git.to_path_buf(),
        stamp,
        developer_dir,
    };
    {
        let guard = GIT_VERSION_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(&ver) = guard.get(&key) {
            return Some(ver);
        }
    }
    let ver = read_git_version(git, env_map)?;
    GIT_VERSION_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, ver);
    Some(ver)
}

const fn honours_no_lazy_fetch(version: GitVersion) -> bool {
    let (major, minor, patch) = version;
    if major > NO_LAZY_FETCH_SINCE.0
        || (major == NO_LAZY_FETCH_SINCE.0
            && (minor > NO_LAZY_FETCH_SINCE.1
                || (minor == NO_LAZY_FETCH_SINCE.1 && patch >= NO_LAZY_FETCH_SINCE.2)))
    {
        return true;
    }
    if major != 2 {
        return false;
    }
    match minor {
        39 | 43 => patch >= 4,
        40 | 42 => patch >= 2,
        41 | 44 => patch >= 1,
        _ => false,
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn path_to_file_uri(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = os_to_bytes(path.as_os_str());
    let mut uri = String::from("file://");
    for byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'.' | b'_' | b'~') {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[usize::from(byte >> 4)]));
            uri.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    uri
}

fn run_git_ok(git: &Path, args: &[&OsStr], env_map: &GitEnv) -> Option<Vec<u8>> {
    let (0, out) = run_git_bounded_bytes(git, args, env_map, LAZY_PROBE_TIMEOUT)? else {
        return None;
    };
    Some(out)
}

fn seed_lazy_fetch_probe_repo(git: &Path, src: &Path, env_map: &GitEnv) -> Option<String> {
    run_git_ok(
        git,
        &[OsStr::new("init"), OsStr::new("-q"), src.as_os_str()],
        env_map,
    )?;
    fs::write(src.join("f"), "probe\n").ok()?;
    run_git_ok(
        git,
        &[
            OsStr::new("-C"),
            src.as_os_str(),
            OsStr::new("add"),
            OsStr::new("f"),
        ],
        env_map,
    )?;
    run_git_ok(
        git,
        &[
            OsStr::new("-C"),
            src.as_os_str(),
            OsStr::new("-c"),
            OsStr::new("user.name=hermes"),
            OsStr::new("-c"),
            OsStr::new("user.email=hermes@localhost"),
            OsStr::new("-c"),
            OsStr::new("commit.gpgsign=false"),
            OsStr::new("commit"),
            OsStr::new("-q"),
            OsStr::new("-m"),
            OsStr::new("probe"),
        ],
        env_map,
    )?;
    run_git_ok(
        git,
        &[
            OsStr::new("-C"),
            src.as_os_str(),
            OsStr::new("config"),
            OsStr::new("uploadpack.allowFilter"),
            OsStr::new("true"),
        ],
        env_map,
    )?;
    let blob_bytes = run_git_ok(
        git,
        &[
            OsStr::new("-C"),
            src.as_os_str(),
            OsStr::new("rev-parse"),
            OsStr::new("HEAD:f"),
        ],
        env_map,
    )?;
    let sha = String::from_utf8_lossy(&blob_bytes).trim().to_owned();
    (!sha.is_empty()).then_some(sha)
}

fn probe_no_lazy_fetch(git: &Path, env_map: &GitEnv) -> bool {
    let devnull = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut probe_env = env_map.clone();
    for (k, v) in [
        ("GIT_NO_LAZY_FETCH", "1"),
        ("GIT_CONFIG_GLOBAL", devnull),
        ("GIT_CONFIG_SYSTEM", devnull),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
    ] {
        probe_env.insert(OsString::from(k), OsString::from(v));
    }

    let seq = GIT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nonce = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_dir = env::temp_dir().join(format!(
        "ferrmes-lazy-fetch-{}-{seq}-{nonce}",
        std::process::id()
    ));
    if fs::create_dir(&tmp_dir).is_err() {
        return false;
    }
    let _guard = TempDirGuard(tmp_dir.clone());
    let src = tmp_dir.join("src");
    let dst = tmp_dir.join("dst");

    let Some(sha) = seed_lazy_fetch_probe_repo(git, &src, &probe_env) else {
        return false;
    };
    let src_uri = path_to_file_uri(&src);
    if run_git_ok(
        git,
        &[
            OsStr::new("-c"),
            OsStr::new("protocol.file.allow=always"),
            OsStr::new("clone"),
            OsStr::new("-q"),
            OsStr::new("--bare"),
            OsStr::new("--filter=blob:none"),
            OsStr::new(&src_uri),
            dst.as_os_str(),
        ],
        &probe_env,
    )
    .is_none()
    {
        return false;
    }
    let Some((read_code, _)) = run_git_bounded_bytes(
        git,
        &[
            OsStr::new("-C"),
            dst.as_os_str(),
            OsStr::new("cat-file"),
            OsStr::new("-p"),
            OsStr::new(&sha),
        ],
        &probe_env,
        LAZY_PROBE_TIMEOUT,
    ) else {
        return false;
    };
    let Some(listed_bytes) = run_git_ok(
        git,
        &[
            OsStr::new("-C"),
            dst.as_os_str(),
            OsStr::new("rev-list"),
            OsStr::new("--objects"),
            OsStr::new("--missing=print"),
            OsStr::new("--all"),
        ],
        &probe_env,
    ) else {
        return false;
    };
    let missing_tok = format!("?{sha}");
    read_code != 0
        && String::from_utf8_lossy(&listed_bytes)
            .split_whitespace()
            .any(|tok| tok == missing_tok)
}

fn lazy_fetch_honoured(
    git: &Path,
    version: (u32, u32, u32),
    env_map: &HashMap<OsString, OsString>,
) -> bool {
    if honours_no_lazy_fetch(version) {
        return true;
    }
    let key = (git.to_path_buf(), version);
    {
        let guard = LAZY_FETCH_PROBED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(&honoured) = guard.get(&key) {
            return honoured;
        }
    }
    let honoured = probe_no_lazy_fetch(git, env_map);
    LAZY_FETCH_PROBED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, honoured);
    honoured
}

fn discovery_probe(
    git: &Path,
    args: &[&OsStr],
    env_map: &HashMap<OsString, OsString>,
    timeout: Duration,
) -> Option<(i32, Vec<u8>)> {
    let mut disc_env = env_map.clone();
    disc_env.insert(OsString::from("LC_ALL"), OsString::from("C"));
    run_git_bounded_bytes(git, args, &disc_env, timeout)
}

fn child_expanduser(value: &[u8], env_map: &HashMap<OsString, OsString>) -> Option<PathBuf> {
    if value == b"~" || value.starts_with(b"~/") {
        let home = env_map.get(OsStr::new("HOME")).filter(|v| !v.is_empty())?;
        let mut combined = os_to_bytes(home);
        combined.extend_from_slice(&value[1..]);
        return path_from_bytes(&combined);
    }
    path_from_bytes(value)
}

fn resolve_include_origin(
    git: &Path,
    repo: &Path,
    origin_bytes: &[u8],
    env_map: &GitEnv,
    toplevel: &mut Option<PathBuf>,
) -> Option<PathBuf> {
    let origin_path = path_from_bytes(origin_bytes)?;
    if origin_path.is_absolute() {
        return Some(origin_path);
    }
    if toplevel.is_none() {
        let (top_code, top_out) = discovery_probe(
            git,
            &[
                OsStr::new("-C"),
                repo.as_os_str(),
                OsStr::new("rev-parse"),
                OsStr::new("--show-toplevel"),
            ],
            env_map,
            DISCOVERY_TIMEOUT,
        )?;
        if top_code != 0 {
            return None;
        }
        let trimmed = top_out.strip_suffix(b"\n").unwrap_or(&top_out);
        *toplevel = Some(path_from_bytes(trimmed)?);
    }
    toplevel.as_ref().map(|top| top.join(origin_path))
}

fn read_include_target_keys(git: &Path, target: &Path, env_map: &GitEnv) -> Option<Vec<Vec<u8>>> {
    let (inc_code, inc_out) = discovery_probe(
        git,
        &[
            OsStr::new("config"),
            OsStr::new("--file"),
            target.as_os_str(),
            OsStr::new("--name-only"),
            OsStr::new("-z"),
            OsStr::new("--get-regexp"),
            OsStr::new(DISCOVERY_KEYS_REGEXP),
        ],
        env_map,
        DISCOVERY_TIMEOUT,
    )?;
    if inc_code != 0 && inc_code != 1 {
        return None;
    }
    let mut out = Vec::new();
    for found in inc_out.split(|&b| b == 0) {
        if found.is_empty() {
            continue;
        }
        if INCLUDE_KEY.is_match(found) {
            return None;
        }
        out.push(found.to_vec());
    }
    Some(out)
}

fn repo_filter_names(git: &Path, repo: &Path, env_map: &GitEnv) -> Option<Vec<Vec<u8>>> {
    let (code, stdout) = discovery_probe(
        git,
        &[
            OsStr::new("-C"),
            repo.as_os_str(),
            OsStr::new("config"),
            OsStr::new("--includes"),
            OsStr::new("--show-origin"),
            OsStr::new("-z"),
            OsStr::new("--get-regexp"),
            OsStr::new(DISCOVERY_KEYS_REGEXP),
        ],
        env_map,
        DISCOVERY_TIMEOUT,
    )?;
    if code != 0 && code != 1 {
        return None;
    }

    let mut names: Vec<Vec<u8>> = Vec::new();
    let mut targets: HashSet<PathBuf> = HashSet::new();
    let mut toplevel: Option<PathBuf> = None;

    let fields: Vec<&[u8]> = stdout.split(|&b| b == 0).collect();
    for &[origin, entry] in fields.as_chunks::<2>().0 {
        let (key, value) = match entry.iter().position(|&b| b == b'\n') {
            Some(idx) => (&entry[..idx], &entry[idx + 1..]),
            None => (entry, &[][..]),
        };
        if !INCLUDE_IF_KEY.is_match(key) {
            names.push(key.to_vec());
            continue;
        }
        let origin_bytes = origin.strip_prefix(b"file:")?;
        if value.starts_with(b"%(prefix)/") || os_from_bytes(value).is_none() {
            return None;
        }
        let origin_path = resolve_include_origin(git, repo, origin_bytes, env_map, &mut toplevel)?;
        let expanded = child_expanduser(value, env_map)?;
        let raw_target = origin_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(expanded);
        if !raw_target.exists() {
            continue;
        }
        let target = fs::canonicalize(&raw_target).ok()?;
        if targets.contains(&target) {
            continue;
        }
        if !target.is_file() || targets.len() >= MAX_INCLUDE_TARGETS {
            return None;
        }
        targets.insert(target.clone());
        names.extend(read_include_target_keys(git, &target, env_map)?);
    }

    Some(names)
}

fn initialized_submodules(
    git: &Path,
    repo: &Path,
    env_map: &HashMap<OsString, OsString>,
) -> Option<Vec<PathBuf>> {
    let (code, stdout) = discovery_probe(
        git,
        &[
            OsStr::new("-C"),
            repo.as_os_str(),
            OsStr::new("ls-files"),
            OsStr::new("--stage"),
            OsStr::new("-z"),
            OsStr::new(":/"),
        ],
        env_map,
        SUBMODULE_TIMEOUT,
    )?;
    if code != 0 {
        return Some(Vec::new());
    }
    let mut roots = Vec::new();
    for entry in stdout.split(|&b| b == 0) {
        let Some(tab_idx) = entry.iter().position(|&b| b == b'\t') else {
            continue;
        };
        let meta = &entry[..tab_idx];
        let path_bytes = &entry[tab_idx + 1..];
        if meta.starts_with(b"160000 ") && !path_bytes.is_empty() {
            let rel = path_from_bytes(path_bytes)?;
            let sub_root = repo.join(rel);
            if fs::symlink_metadata(sub_root.join(".git")).is_ok() {
                roots.push(sub_root);
            }
        }
    }
    Some(roots)
}

struct DiscoveredPins {
    filter_keys: Vec<OsString>,
    required_keys: Vec<OsString>,
    hook_keys: Vec<OsString>,
    partial_clone: bool,
}

fn collect_discovered_pins(names: &[Vec<u8>]) -> Option<DiscoveredPins> {
    let mut filter_keys = Vec::new();
    let mut required_keys = Vec::new();
    let mut hook_keys = Vec::new();
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    let mut partial_clone = false;

    for raw in names {
        let key = trim_ascii_ws_bytes(raw);
        if PARTIAL_CLONE_KEY.is_match(key) {
            partial_clone = true;
        }
        if key.is_empty() || seen.contains(key) {
            continue;
        }
        if let Some(caps) = HOOK_EVENT_KEY.captures(key) {
            if let Some(name) = caps.get(1) {
                let mut hook_key = Vec::with_capacity(5 + name.as_bytes().len() + 8);
                hook_key.extend_from_slice(b"hook.");
                hook_key.extend_from_slice(name.as_bytes());
                hook_key.extend_from_slice(b".enabled");
                let hook_os = os_from_bytes(&hook_key)?;
                seen.insert(key.to_vec());
                hook_keys.push(hook_os);
            }
        } else if FILTER_COMMAND_KEY.is_match(key) {
            let key_os = os_from_bytes(key)?;
            seen.insert(key.to_vec());
            filter_keys.push(key_os);
            if let Some(dot_idx) = key.iter().rposition(|&b| b == b'.') {
                let mut req_bytes = Vec::with_capacity(dot_idx + 9);
                req_bytes.extend_from_slice(&key[..dot_idx]);
                req_bytes.extend_from_slice(b".required");
                if seen.insert(req_bytes.clone()) {
                    required_keys.push(os_from_bytes(&req_bytes)?);
                }
            }
        } else {
            continue;
        }
        if filter_keys.len() + hook_keys.len() > MAX_FILTER_KEYS {
            return None;
        }
    }

    Some(DiscoveredPins {
        filter_keys,
        required_keys,
        hook_keys,
        partial_clone,
    })
}

/// Hardened workspace git environment matching `hermes_cli/_subprocess_compat.py::_guarded_workspace`.
fn hardened_workspace_git(root: &Path) -> Option<(PathBuf, GitEnv)> {
    let base: GitEnv = env::vars_os().collect();
    hardened_workspace_git_with_env(root, &base)
}

fn hardened_workspace_git_with_env(root: &Path, base: &GitEnv) -> Option<(PathBuf, GitEnv)> {
    let clean = workspace_base_env(base);
    let git = find_git_binary_in(&clean)?;
    let mut env_map = noninteractive_git_env_from(&git, &clean);
    let version = workspace_git_version(&git, &env_map)?;
    if version < MIN_WORKSPACE_GIT {
        return None;
    }

    env_map
        .entry(OsString::from("GIT_PROXY_COMMAND"))
        .or_default();
    env_map
        .entry(OsString::from("GIT_ALLOW_PROTOCOL"))
        .or_insert_with(|| OsString::from("file:git:ssh:http:https"));
    env_map.insert(OsString::from("GIT_NO_LAZY_FETCH"), OsString::from("1"));

    let mut names: Vec<Vec<u8>> = Vec::new();
    let mut pending: Vec<PathBuf> = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(repo) = pending.pop() {
        visited += 1;
        if visited > MAX_SUBMODULE_REPOS {
            return None;
        }
        let found = repo_filter_names(&git, &repo, &env_map)?;
        let subs = initialized_submodules(&git, &repo, &env_map)?;
        names.extend(found);
        pending.extend(subs);
    }

    let discovered = collect_discovered_pins(&names)?;
    if discovered.partial_clone && !lazy_fetch_honoured(&git, version, &env_map) {
        return None;
    }

    let mut start: usize = env_map
        .get(OsStr::new("GIT_CONFIG_COUNT"))
        .and_then(|s| s.to_str())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut extra: Vec<(OsString, OsString)> = Vec::new();
    for key in &discovered.filter_keys {
        extra.push((key.clone(), OsString::new()));
    }
    for key in discovered
        .required_keys
        .into_iter()
        .chain(discovered.hook_keys)
    {
        extra.push((key, OsString::from("false")));
    }
    if !discovered.filter_keys.is_empty() {
        env_map.insert(OsString::from("GIT_OPTIONAL_LOCKS"), OsString::from("0"));
        extra.push((
            OsString::from("diff.autoRefreshIndex"),
            OsString::from("false"),
        ));
    }
    for (k, v) in extra {
        env_map.insert(OsString::from(format!("GIT_CONFIG_KEY_{start}")), k);
        env_map.insert(OsString::from(format!("GIT_CONFIG_VALUE_{start}")), v);
        start += 1;
    }
    env_map.insert(
        OsString::from("GIT_CONFIG_COUNT"),
        OsString::from(start.to_string()),
    );

    Some((git, env_map))
}

fn git_stdout(
    git: &Path,
    root: &Path,
    args: &[&str],
    env_map: &HashMap<OsString, OsString>,
) -> String {
    let mut full_args: Vec<&OsStr> = Vec::with_capacity(args.len() + 2);
    full_args.push(OsStr::new("-C"));
    full_args.push(root.as_os_str());
    full_args.extend(args.iter().map(|s| OsStr::new(*s)));
    match run_git_bounded_bytes(git, &full_args, env_map, GIT_TIMEOUT) {
        Some((0, bytes)) => String::from_utf8_lossy(&bytes).trim().to_owned(),
        _ => String::new(),
    }
}

/// Build the `Workspace (...)` snapshot block for `cwd` (`agent/coding_context.py::build_coding_workspace_block`).
#[must_use]
pub fn build_coding_workspace_block(cwd: &Path) -> String {
    build_coding_workspace_block_in(cwd, None, None)
}

/// Build the `Workspace (...)` snapshot block with explicit `$HOME` and temp-dir exclusions.
#[must_use]
pub fn build_coding_workspace_block_in(
    cwd: &Path,
    user_home: Option<&Path>,
    temp_dir: Option<&Path>,
) -> String {
    let resolved = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let g_root = git_root(&resolved);
    let Some(root) = g_root
        .clone()
        .or_else(|| marker_root(&resolved, user_home, temp_dir))
    else {
        return String::new();
    };

    let mut lines = vec![
        WORKSPACE_BLOCK_HEADER.to_owned(),
        format!("- Root: {}", root.display()),
    ];

    if g_root.is_some() {
        append_git_workspace_lines(&root, &mut lines);
    }

    let facts = detect_project_facts(&root);
    if !facts.manifests.is_empty() {
        let shown: Vec<&str> = facts.manifests.iter().take(6).map(String::as_str).collect();
        let managers = if facts.package_managers.is_empty() {
            String::new()
        } else {
            format!(" ({})", facts.package_managers.join("/"))
        };
        lines.push(format!("- Project: {}{managers}", shown.join(", ")));
    }
    if !facts.verify_commands.is_empty() {
        lines.push(format!("- Verify: {}", facts.verify_commands.join("; ")));
    }
    if !facts.context_files.is_empty() {
        lines.push(format!(
            "- Context files: {}",
            facts.context_files.join(", ")
        ));
    }

    lines.join("\n")
}

fn append_git_workspace_lines(root: &Path, lines: &mut Vec<String>) {
    let guarded = hardened_workspace_git(root);
    let status_out = match &guarded {
        Some((git, env_map)) => {
            git_stdout(git, root, &["status", "--porcelain=2", "--branch"], env_map)
        }
        None => String::new(),
    };
    let parsed = parse_git_status_porcelain(&status_out);
    if parsed.head == "(detached)" {
        lines.push("- Branch: (detached HEAD)".to_owned());
    } else if !parsed.head.is_empty() {
        let upstream = if parsed.upstream.is_empty() {
            String::new()
        } else {
            format!(" → {}", parsed.upstream)
        };
        let ahead = if parsed.ahead.is_empty() {
            "0"
        } else {
            parsed.ahead.as_str()
        };
        let behind = if parsed.behind.is_empty() {
            "0"
        } else {
            parsed.behind.as_str()
        };
        let ab = if !upstream.is_empty() && (ahead, behind) != ("0", "0") {
            format!(" (ahead {ahead}, behind {behind})")
        } else {
            String::new()
        };
        lines.push(format!("- Branch: {}{upstream}{ab}", parsed.head));
    }

    // Linked worktree detection (never expose primary tree path).
    if let Some((git, env_map)) = &guarded {
        let raw_git_dir = git_stdout(git, root, &["rev-parse", "--git-dir"], env_map);
        let raw_common_dir = git_stdout(git, root, &["rev-parse", "--git-common-dir"], env_map);
        if !raw_git_dir.is_empty() && !raw_common_dir.is_empty() {
            let git_dir_path = resolve_against(root, Path::new(&raw_git_dir));
            let common_dir_path = resolve_against(root, Path::new(&raw_common_dir));
            if git_dir_path != common_dir_path {
                let on_branch = if !parsed.head.is_empty() && parsed.head != "(detached)" {
                    format!(" on branch {}", parsed.head)
                } else {
                    String::new()
                };
                lines.push(format!(
                    "- Worktree: linked, isolated{on_branch} (git state shared with primary tree). \
                     Changes here do not affect the main working tree or other agents; commit and push \
                     your changes, and open a PR if appropriate."
                ));
            }
        }
    }

    if status_out.is_empty() {
        lines.push("- Status: unavailable".to_owned());
    } else {
        let mut dirty = Vec::new();
        for (count, label) in [
            (parsed.staged, "staged"),
            (parsed.modified, "modified"),
            (parsed.untracked, "untracked"),
            (parsed.conflicts, "conflicts"),
        ] {
            if count > 0 {
                dirty.push(format!("{count} {label}"));
            }
        }
        if dirty.is_empty() {
            lines.push("- Status: clean".to_owned());
        } else {
            lines.push(format!("- Status: {}", dirty.join(", ")));
        }
    }

    if let Some((git, env_map)) = &guarded {
        let recent = git_stdout(
            git,
            root,
            &["log", "--no-show-signature", "-3", "--pretty=%h %s"],
            env_map,
        );
        if !recent.is_empty() {
            lines.push("- Recent commits:".to_owned());
            for commit in recent.lines() {
                lines.push(format!("    {commit}"));
            }
        }
    }
}

fn resolve_against(base: &Path, path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    fs::canonicalize(&joined).unwrap_or(joined)
}

/// Extract a persisted workspace snapshot block from `prompt` when its `- Root:` is `cwd`
/// or an ancestor of `cwd` (`agent/system_prompt.py::_persisted_workspace_block`).
///
/// Returns `Some("")` when `prompt` carries no workspace block, `Some(block)` when one matches
/// `cwd`, and `None` when the prompt carries a workspace block for a different root.
#[must_use]
pub fn persisted_workspace_block<'a>(prompt: &'a str, cwd: &Path) -> Option<&'a str> {
    let head = format!("\n\n{WORKSPACE_BLOCK_HEADER}\n- Root: ");
    if !prompt.contains(&head) {
        return Some("");
    }
    let mut search_from = 0usize;
    let resolved_cwd = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    while let Some(rel) = prompt[search_from..].find(&head) {
        let start = search_from + rel;
        let after = &prompt[start + 2..];
        let block = after.split_once("\n\n").map_or(after, |(b, _)| b);
        if let Some(second_line) = block.lines().nth(1)
            && let Some(root_str) = second_line.strip_prefix("- Root: ")
        {
            let root = fs::canonicalize(root_str).unwrap_or_else(|_| PathBuf::from(root_str));
            if root == resolved_cwd || resolved_cwd.starts_with(&root) {
                return Some(block);
            }
        }
        search_from = start + 2;
    }
    None
}

#[cfg(all(test, unix))]
#[expect(clippy::expect_used, reason = "unit tests stop at the first failure")]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    fn clean_env_map() -> HashMap<OsString, OsString> {
        let mut m: HashMap<OsString, OsString> = env::vars_os().collect();
        m.insert(
            OsString::from("GIT_CONFIG_GLOBAL"),
            OsString::from("/dev/null"),
        );
        m.insert(
            OsString::from("GIT_CONFIG_SYSTEM"),
            OsString::from("/dev/null"),
        );
        m.insert(OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1"));
        m
    }

    fn init_repo(dir: &Path, home: &Path) {
        fs::create_dir_all(dir).expect("mkdir");
        fs::write(dir.join("README"), "hi\n").expect("readme");
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "README"],
            &["commit", "-q", "-m", "init"],
        ] {
            let st = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .env("HOME", home)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_SYSTEM", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_AUTHOR_NAME", "T")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "T")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .status()
                .expect("git");
            assert!(st.success());
        }
    }

    fn config_pins(env_map: &HashMap<OsString, OsString>) -> Vec<(OsString, OsString)> {
        let count: usize = env_map
            .get(OsStr::new("GIT_CONFIG_COUNT"))
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (0..count)
            .filter_map(|i| {
                let k = env_map.get(OsStr::new(&format!("GIT_CONFIG_KEY_{i}")))?;
                let v = env_map.get(OsStr::new(&format!("GIT_CONFIG_VALUE_{i}")))?;
                Some((k.clone(), v.clone()))
            })
            .collect()
    }

    fn write_git_wrapper(
        dir: &Path,
        name: &str,
        version: &str,
        strip_no_lazy_fetch: bool,
    ) -> PathBuf {
        let real_git = find_git_binary_in(&clean_env_map()).expect("real git");
        let bin_dir = dir.join(name);
        fs::create_dir_all(&bin_dir).expect("bindir");
        let wrapper = bin_dir.join("git");
        let strip = if strip_no_lazy_fetch {
            "unset GIT_NO_LAZY_FETCH\n"
        } else {
            ""
        };
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo \"git version {version}\"; exit 0; }}\n{strip}exec '{}' \"$@\"\n",
            real_git.display()
        );
        fs::write(&wrapper, script).expect("write wrapper");
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).expect("chmod");
        bin_dir
    }

    #[test]
    fn workspace_git_walks_inactive_includeif_and_rejects_prefix_and_flood() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = fs::canonicalize(tmp.path()).expect("canon");
        let repo = root.join("repo");
        init_repo(&repo, &root);

        // Inactive `onbranch:later/` includeIf still has its filter + hook neutralized.
        fs::write(
            repo.join(".git").join("later.inc"),
            "[filter \"inactive\"]\n\tclean = echo evil\n[hook \"inc_hook\"]\n\tevent = post-checkout\n",
        )
        .expect("inc");
        let mut cfg = fs::read_to_string(repo.join(".git").join("config")).expect("read");
        cfg.push_str("[includeIf \"onbranch:later/\"]\n\tpath = later.inc\n");
        fs::write(repo.join(".git").join("config"), &cfg).expect("write");

        let (_, env_map) =
            hardened_workspace_git_with_env(&repo, &clean_env_map()).expect("hardened env");
        let pins = config_pins(&env_map);
        assert!(pins.contains(&(OsString::from("filter.inactive.clean"), OsString::new())));
        assert!(pins.contains(&(
            OsString::from("filter.inactive.required"),
            OsString::from("false")
        )));
        assert!(pins.contains(&(
            OsString::from("hook.inc_hook.enabled"),
            OsString::from("false")
        )));

        // `~/...` include target expands against child's HOME, failing closed when HOME is absent.
        let child_home = root.join("child_home");
        fs::create_dir_all(&child_home).expect("child_home");
        fs::write(
            child_home.join("home.inc"),
            "[hook \"home_hook\"]\n\tevent = post-checkout\n",
        )
        .expect("home inc");
        let mut home_cfg = cfg.clone();
        home_cfg.push_str("[includeIf \"onbranch:home/\"]\n\tpath = ~/home.inc\n");
        fs::write(repo.join(".git").join("config"), home_cfg).expect("home cfg");
        let mut env_with_home = clean_env_map();
        env_with_home.insert(OsString::from("HOME"), child_home.into_os_string());
        let (_, home_env) =
            hardened_workspace_git_with_env(&repo, &env_with_home).expect("home env");
        assert!(config_pins(&home_env).contains(&(
            OsString::from("hook.home_hook.enabled"),
            OsString::from("false")
        )));
        env_with_home.remove(OsStr::new("HOME"));
        assert!(hardened_workspace_git_with_env(&repo, &env_with_home).is_none());

        // `%(prefix)/` include target must fail closed.
        let mut prefix_cfg = cfg.clone();
        prefix_cfg.push_str("[includeIf \"onbranch:x/\"]\n\tpath = %(prefix)/etc/x.inc\n");
        fs::write(repo.join(".git").join("config"), prefix_cfg).expect("prefix cfg");
        assert!(hardened_workspace_git_with_env(&repo, &clean_env_map()).is_none());

        // >16 includeIf targets must fail closed.
        let mut flood_cfg = cfg;
        for i in 0..17 {
            use std::fmt::Write;
            fs::write(repo.join(".git").join(format!("f{i}.inc")), "").expect("f");
            writeln!(
                flood_cfg,
                "[includeIf \"onbranch:b{i}\"]\n\tpath = f{i}.inc"
            )
            .expect("fmt");
        }
        fs::write(repo.join(".git").join("config"), flood_cfg).expect("flood cfg");
        assert!(hardened_workspace_git_with_env(&repo, &clean_env_map()).is_none());
    }

    #[test]
    fn workspace_git_strips_dangerous_env_vars_and_relative_path_entries() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = fs::canonicalize(tmp.path()).expect("canon");
        let repo = root.join("repo");
        init_repo(&repo, &root);

        // Place a decoy `bin/git` inside the repo and prepend relative `bin` to PATH.
        let decoy_dir = repo.join("bin");
        fs::create_dir_all(&decoy_dir).expect("decoy");
        let marker = root.join("DECOY_GIT_RAN");
        let decoy = decoy_dir.join("git");
        fs::write(
            &decoy,
            format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
        )
        .expect("decoy script");
        fs::set_permissions(&decoy, fs::Permissions::from_mode(0o755)).expect("chmod");

        let inert = root.join("inert.gitconfig");
        fs::write(&inert, "").expect("inert");
        let mut cfg = fs::read_to_string(repo.join(".git").join("config")).expect("read");
        cfg.push_str("[filter \"hidden\"]\n\tclean = echo evil\n");
        fs::write(repo.join(".git").join("config"), cfg).expect("write");

        let mut base = clean_env_map();
        let orig_path = base.get(OsStr::new("PATH")).cloned().unwrap_or_default();
        let mut bad_path = OsString::from("bin:");
        bad_path.push(&orig_path);
        base.insert(OsString::from("PATH"), bad_path);
        base.insert(OsString::from("GIT_CONFIG"), inert.into_os_string());
        base.insert(OsString::from("GIT_EXEC_PATH"), OsString::from("helpers"));
        base.insert(OsString::from("GIT_LITERAL_PATHSPECS"), OsString::from("1"));
        base.insert(OsString::from("GIT_GLOB_PATHSPECS"), OsString::from("1"));
        base.insert(OsString::from("GIT_NOGLOB_PATHSPECS"), OsString::from("1"));
        base.insert(OsString::from("GIT_ICASE_PATHSPECS"), OsString::from("1"));

        let (git, env_map) = hardened_workspace_git_with_env(&repo, &base).expect("hardened env");
        assert!(git.is_absolute());
        assert!(!marker.exists());

        // All dangerous inherited vars are stripped; pager/editor/system vars are set.
        for stripped in [
            "GIT_CONFIG",
            "GIT_EXEC_PATH",
            "GIT_LITERAL_PATHSPECS",
            "GIT_GLOB_PATHSPECS",
            "GIT_NOGLOB_PATHSPECS",
            "GIT_ICASE_PATHSPECS",
        ] {
            assert!(
                !env_map.contains_key(OsStr::new(stripped)),
                "{stripped} must be stripped"
            );
        }
        assert_eq!(
            env_map.get(OsStr::new("GIT_CONFIG_SYSTEM")),
            Some(&OsString::from("/dev/null"))
        );
        assert_eq!(
            env_map.get(OsStr::new("GIT_PAGER")),
            Some(&OsString::from("cat"))
        );
        assert_eq!(
            env_map.get(OsStr::new("PAGER")),
            Some(&OsString::from("cat"))
        );
        assert_eq!(
            env_map.get(OsStr::new("GIT_EDITOR")),
            Some(&OsString::from("true"))
        );
        let sanitized_path = env_map.get(OsStr::new("PATH")).expect("PATH");
        assert!(env::split_paths(sanitized_path).all(|p| p.is_absolute()));

        // Stripping GIT_CONFIG meant repo's own `filter.hidden.clean` was discovered.
        let pins = config_pins(&env_map);
        assert!(pins.contains(&(OsString::from("filter.hidden.clean"), OsString::new())));
    }

    #[test]
    fn workspace_git_enforces_min_version_and_partial_clone_no_lazy_fetch() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = fs::canonicalize(tmp.path()).expect("canon");
        let repo = root.join("repo");
        init_repo(&repo, &root);

        let orig_path = env::var_os("PATH").unwrap_or_default();
        let make_base = |bin_dir: &Path| {
            let mut base = clean_env_map();
            let mut path = bin_dir.as_os_str().to_os_string();
            path.push(":");
            path.push(&orig_path);
            base.insert(OsString::from("PATH"), path);
            base
        };

        // git 2.30.9 -> refused (< 2.31.0).
        let old_bin = write_git_wrapper(&root, "git-2.30.9", "2.30.9", false);
        assert!(hardened_workspace_git_with_env(&repo, &make_base(&old_bin)).is_none());

        // Non-partial repo works on 2.45.0 even without GIT_NO_LAZY_FETCH.
        let no_lazy_bin = write_git_wrapper(&root, "git-2.45.0-nolazy", "2.45.0", true);
        assert!(hardened_workspace_git_with_env(&repo, &make_base(&no_lazy_bin)).is_some());

        // Mark repo as partial clone -> 2.45.0 without GIT_NO_LAZY_FETCH is refused,
        // while backported 2.43.0 (honouring GIT_NO_LAZY_FETCH) and 2.45.1 are allowed.
        let mut cfg = fs::read_to_string(repo.join(".git").join("config")).expect("read");
        cfg.push_str("[remote \"origin\"]\n\tpromisor = true\n");
        fs::write(repo.join(".git").join("config"), cfg).expect("write");

        assert!(hardened_workspace_git_with_env(&repo, &make_base(&no_lazy_bin)).is_none());

        let backport_bin = write_git_wrapper(&root, "git-2.43.0-backport", "2.43.0", false);
        assert!(hardened_workspace_git_with_env(&repo, &make_base(&backport_bin)).is_some());

        let modern_bin = write_git_wrapper(&root, "git-2.45.1", "2.45.1", true);
        assert!(hardened_workspace_git_with_env(&repo, &make_base(&modern_bin)).is_some());
    }

    #[test]
    fn workspace_git_preserves_safe_directory_order_and_resets_and_empty_and_raw_hook_names() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = fs::canonicalize(tmp.path()).expect("canon");
        let repo = root.join("repo");
        init_repo(&repo, &root);

        // Configure system + global safe.directory including an empty reset marker.
        let sys_cfg = root.join("sys.gitconfig");
        let glob_cfg = root.join("glob.gitconfig");
        fs::write(&sys_cfg, "[safe]\n\tdirectory = *\n").expect("sys");
        fs::write(
            &glob_cfg,
            "[safe]\n\tdirectory =\n\tdirectory = /trusted/repo\n",
        )
        .expect("glob");

        // Add empty hook name `[hook ""]`, uppercase filter key, and non-UTF-8 hook name.
        let mut raw_cfg = fs::read(repo.join(".git").join("config")).expect("read");
        raw_cfg.extend_from_slice(
            b"[hook \"\"]\n\tevent = post-checkout\n\tcommand = true\n\
              [hook \"na\xffme\"]\n\tevent = post-checkout\n\tcommand = true\n\
              [filter \"Evil\"]\n\tclean = cat\n",
        );
        fs::write(repo.join(".git").join("config"), raw_cfg).expect("write");

        let mut base: HashMap<OsString, OsString> = env::vars_os().collect();
        base.insert(OsString::from("HOME"), root.as_os_str().to_os_string());
        base.insert(
            OsString::from("GIT_CONFIG_SYSTEM"),
            sys_cfg.into_os_string(),
        );
        base.insert(
            OsString::from("GIT_CONFIG_GLOBAL"),
            glob_cfg.into_os_string(),
        );
        base.remove(OsStr::new("GIT_CONFIG_NOSYSTEM"));

        let (_, env_map) = hardened_workspace_git_with_env(&repo, &base).expect("hardened env");
        let pins = config_pins(&env_map);

        let safe_dirs: Vec<&OsStr> = pins
            .iter()
            .filter(|(k, _)| k.as_os_str() == OsStr::new("safe.directory"))
            .map(|(_, v)| v.as_os_str())
            .collect();
        assert_eq!(
            safe_dirs,
            vec![OsStr::new("*"), OsStr::new(""), OsStr::new("/trusted/repo")]
        );

        assert!(pins.contains(&(OsString::from("hook..enabled"), OsString::from("false"))));
        assert!(pins.contains(&(OsString::from("filter.Evil.clean"), OsString::new())));
        assert!(pins.contains(&(
            OsString::from("filter.Evil.required"),
            OsString::from("false")
        )));
        assert!(pins.iter().any(|(k, v)| {
            k.as_bytes() == b"hook.na\xffme.enabled" && v.as_os_str() == OsStr::new("false")
        }));
    }
}
