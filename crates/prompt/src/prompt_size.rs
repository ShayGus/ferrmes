//! `hermes prompt-size` offline breakdown calculation and plain-text rendering.
//!
//! Ported from `hermes_cli/prompt_size.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{collections::HashMap, fs, hash::BuildHasher, path::PathBuf, sync::LazyLock};

use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::{
    system_prompt::{PromptBuildInput, build_system_prompt},
    tokens::{format_commas, format_kb, python_json_dumps},
};

const SKILL_LINE_PREFIX: &str = "- ";
const SKILLS_TABLE_LIMIT: usize = 20;

static SKILLS_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    Regex::new(r"(?s)<available_skills>.*?</available_skills>").expect("valid skills block regex")
});

static NAMES_ONLY_LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "static regex is valid by construction")]
    Regex::new(r"^  .+ \[names only\]: (?P<names>.+)$").expect("valid names-only regex")
});

/// Character and UTF-8 byte count of a prompt text block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TextSize {
    pub chars: usize,
    pub bytes: usize,
}

impl TextSize {
    /// Measure `text` in Unicode scalar chars (`len(str)` in Python) and UTF-8 bytes.
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self {
            chars: text.chars().count(),
            bytes: text.len(),
        }
    }
}

/// Summary of the tool schemas array (`tools[]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ToolSchemasSize {
    pub count: usize,
    pub json_bytes: usize,
}

/// Per-toolset schema-byte attribution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolsetBreakdownEntry {
    pub toolset: String,
    pub tool_count: usize,
    pub json_bytes: usize,
}

/// Per-skill byte breakdown parsed from `<available_skills>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkillBreakdownEntry {
    pub name: String,
    pub index_line_bytes: usize,
    pub index_line_total_bytes: usize,
    pub index_line_shared_bytes: usize,
    pub index_line_skill_count: usize,
    pub skill_md_bytes: Option<u64>,
    pub path: String,
}

/// Complete `hermes prompt-size` measurement payload matching `hermes_cli/prompt_size.py::compute_prompt_breakdown`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PromptSizeBreakdown {
    pub platform: String,
    pub model: String,
    pub system_prompt: TextSize,
    pub skills_index: TextSize,
    pub memory: TextSize,
    pub user_profile: TextSize,
    pub tools: ToolSchemasSize,
    pub sections: Vec<(String, usize, usize)>,
    pub skills_breakdown: Vec<SkillBreakdownEntry>,
    pub toolsets_breakdown: Vec<ToolsetBreakdownEntry>,
    /// What the person must hear about files that did not fit. Hermes prints these lines and has no field for them.
    #[serde(skip)]
    pub warnings: Vec<String>,
}

/// Inputs to [`compute_prompt_breakdown`].
#[derive(Clone, Debug)]
pub struct PromptSizeInput {
    /// Prompt assembly inputs for the inspection build.
    pub prompt: PromptBuildInput,
    /// OpenAI-format tool definitions (`tools[]`) attached to the session.
    pub tools: Vec<Value>,
    /// Mapping from canonical tool name to canonical toolset name (unknown tools group under `"(unknown)"`).
    pub tool_to_toolset: HashMap<String, String>,
    /// Optional memory block text (empty when memory is not enabled).
    pub memory_block: String,
    /// Optional user profile block text (empty when user profile is not enabled).
    pub user_block: String,
    /// Optional mapping from skill name to on-disk `SKILL.md` path (empty when skills are excluded).
    pub skill_md_paths: HashMap<String, PathBuf>,
}

fn tool_name(tool: &Value) -> &str {
    tool.get("function")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| tool.get("name").and_then(Value::as_str))
        .unwrap_or("")
}

/// Compute per-toolset schema-byte breakdown sorted largest-first, tie-broken by toolset name.
#[must_use]
pub fn compute_toolsets_breakdown<S: BuildHasher>(
    tools: &[Value],
    tool_to_toolset: &HashMap<String, String, S>,
) -> Vec<ToolsetBreakdownEntry> {
    let mut groups: HashMap<String, ToolsetBreakdownEntry> = HashMap::new();
    for tool in tools {
        let name = tool_name(tool);
        let toolset = tool_to_toolset
            .get(name)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "(unknown)".to_owned());
        let entry = groups
            .entry(toolset.clone())
            .or_insert_with(|| ToolsetBreakdownEntry {
                toolset,
                tool_count: 0,
                json_bytes: 0,
            });
        entry.tool_count += 1;
        entry.json_bytes += python_json_dumps(tool).len();
    }
    let mut list: Vec<ToolsetBreakdownEntry> = groups.into_values().collect();
    list.sort_by(|a, b| {
        b.json_bytes
            .cmp(&a.json_bytes)
            .then_with(|| a.toolset.cmp(&b.toolset))
    });
    list
}

/// Compute per-skill index-byte and on-disk `SKILL.md` breakdown from `<available_skills>`.
#[must_use]
pub fn compute_skills_breakdown<S: BuildHasher>(
    skills_block: &str,
    skill_md_paths: &HashMap<String, PathBuf, S>,
) -> Vec<SkillBreakdownEntry> {
    let mut entries = Vec::new();

    let mut append_entry = |name: String,
                            index_line_bytes: usize,
                            index_line_total_bytes: usize,
                            index_line_shared_bytes: usize,
                            index_line_skill_count: usize| {
        let path = skill_md_paths.get(&name);
        let skill_md_bytes = path.and_then(|p| fs::metadata(p).ok()).map(|m| m.len());
        entries.push(SkillBreakdownEntry {
            name,
            index_line_bytes,
            index_line_total_bytes,
            index_line_shared_bytes,
            index_line_skill_count,
            skill_md_bytes,
            path: path.map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
        });
    };

    for line in skills_block.lines() {
        let line_bytes = line.len();
        if let Some(caps) = NAMES_ONLY_LINE_RE.captures(line) {
            let names: Vec<&str> = caps
                .name("names")
                .map_or("", |m| m.as_str())
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .collect();
            if !names.is_empty() {
                let name_bytes: Vec<usize> = names.iter().map(|n| n.len()).collect();
                let sum_names: usize = name_bytes.iter().sum();
                let shared_pool = line_bytes.saturating_sub(sum_names);
                let shared_base = shared_pool / names.len();
                let shared_rem = shared_pool % names.len();
                for (idx, name) in names.iter().enumerate() {
                    let shared = shared_base + usize::from(idx < shared_rem);
                    append_entry(
                        (*name).to_owned(),
                        name_bytes[idx] + shared,
                        line_bytes,
                        shared,
                        names.len(),
                    );
                }
            }
        } else if let Some(rest) = line.trim_start().strip_prefix(SKILL_LINE_PREFIX) {
            let name = rest.split_once(": ").map_or(rest, |(n, _)| n).trim();
            if !name.is_empty() {
                append_entry(name.to_owned(), line_bytes, line_bytes, 0, 1);
            }
        }
    }

    entries.sort_by(|a, b| {
        b.skill_md_bytes
            .unwrap_or(0)
            .cmp(&a.skill_md_bytes.unwrap_or(0))
            .then_with(|| a.name.cmp(&b.name))
    });
    entries
}

/// Compute the full `hermes prompt-size` breakdown offline.
#[must_use]
pub fn compute_prompt_breakdown(input: &PromptSizeInput) -> PromptSizeBreakdown {
    let assembled = build_system_prompt(&input.prompt);
    let stable = &assembled.tiers.stable;
    let context = &assembled.tiers.context;
    let volatile = &assembled.tiers.volatile;

    let skills_index = SKILLS_BLOCK_RE
        .find(volatile)
        .or_else(|| SKILLS_BLOCK_RE.find(stable))
        .map_or("", |m| m.as_str());

    let tools_json = python_json_dumps(&Value::Array(input.tools.clone()));
    let sections = vec![
        (
            "stable (identity/guidance/skills)".to_owned(),
            stable.chars().count(),
            stable.len(),
        ),
        (
            "context (AGENTS.md/cwd files)".to_owned(),
            context.chars().count(),
            context.len(),
        ),
        (
            "volatile (memory/profile/timestamp)".to_owned(),
            volatile.chars().count(),
            volatile.len(),
        ),
    ];

    PromptSizeBreakdown {
        platform: input.prompt.platform.clone(),
        model: input.prompt.model.clone(),
        system_prompt: TextSize::of(&assembled.full),
        skills_index: TextSize::of(skills_index),
        memory: TextSize::of(&input.memory_block),
        user_profile: TextSize::of(&input.user_block),
        tools: ToolSchemasSize {
            count: input.tools.len(),
            json_bytes: tools_json.len(),
        },
        sections,
        skills_breakdown: compute_skills_breakdown(skills_index, &input.skill_md_paths),
        toolsets_breakdown: compute_toolsets_breakdown(&input.tools, &input.tool_to_toolset),
        warnings: assembled.warnings,
    }
}

/// Render [`PromptSizeBreakdown`] as plain text matching `hermes_cli/prompt_size.py::render_breakdown`.
#[must_use]
pub fn render_breakdown(data: &PromptSizeBreakdown) -> String {
    let model_label = if data.model.is_empty() {
        "unset"
    } else {
        data.model.as_str()
    };
    let sp = data.system_prompt;
    let tools = data.tools;

    let mut lines: Vec<String> = vec![
        format!(
            "Prompt-size breakdown (platform={}, model={model_label})",
            data.platform
        ),
        String::new(),
        format!(
            "  System prompt total : {:>8} B  ({}, {} chars)",
            format_commas(sp.bytes as u64),
            format_kb(sp.bytes),
            format_commas(sp.chars as u64),
        ),
        String::new(),
        "  Major blocks:".to_owned(),
    ];

    for (label, size) in [
        ("skills index", data.skills_index),
        ("memory", data.memory),
        ("user profile", data.user_profile),
    ] {
        lines.push(format!(
            "    {label:<19}: {:>8} B  ({})",
            format_commas(size.bytes as u64),
            format_kb(size.bytes),
        ));
    }

    lines.push(String::new());
    lines.push("  Prompt tiers:".to_owned());
    for (label, _chars, bytes) in &data.sections {
        lines.push(format!(
            "    {label:<36}: {:>8} B  ({})",
            format_commas(*bytes as u64),
            format_kb(*bytes),
        ));
    }

    lines.push(String::new());
    lines.push(format!(
        "  Tool schemas         : {:>8} B  ({}, {} tools)",
        format_commas(tools.json_bytes as u64),
        format_kb(tools.json_bytes),
        tools.count,
    ));

    if !data.toolsets_breakdown.is_empty() {
        lines.push(String::new());
        lines.push("  Toolsets by size (tool-schema JSON, largest first):".to_owned());
        lines.push(format!(
            "    {:<22} {:>5}  {:>10}",
            "toolset", "tools", "schema"
        ));
        for ts in &data.toolsets_breakdown {
            lines.push(format!(
                "    {:<22} {:>5}  {:>8} B  ({})",
                ts.toolset,
                ts.tool_count,
                format_commas(ts.json_bytes as u64),
                format_kb(ts.json_bytes),
            ));
        }
    }

    if !data.skills_breakdown.is_empty() {
        append_skills_table(&mut lines, &data.skills_breakdown);
    }

    lines.join("\n")
}

fn append_skills_table(lines: &mut Vec<String>, skills: &[SkillBreakdownEntry]) {
    lines.push(String::new());
    lines.push(
        "  Skills by size (SKILL.md on-disk = read cost; index cost = attributed always-on bytes, largest first):"
            .to_owned(),
    );
    lines.push(format!(
        "    {:<28} {:>10}  {:>10}",
        "skill", "SKILL.md", "index cost"
    ));
    let shown_count = skills.len().min(SKILLS_TABLE_LIMIT);
    for sk in &skills[..shown_count] {
        let md_str = match sk.skill_md_bytes {
            Some(md) => format!("{:>8} B", format_commas(md)),
            None => format!("{:>10}", "n/a"),
        };
        let name = if sk.name.chars().count() <= 28 {
            sk.name.clone()
        } else {
            let prefix: String = sk.name.chars().take(27).collect();
            format!("{prefix}…")
        };
        lines.push(format!(
            "    {name:<28} {md_str}  {:>8} B",
            format_commas(sk.index_line_bytes as u64),
        ));
    }
    let remaining = skills.len().saturating_sub(shown_count);
    if remaining > 0 {
        lines.push(format!(
            "    … and {remaining} more (use --json for the full list)"
        ));
    }
}
