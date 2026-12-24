//! How the work of a tool looks for the person: one line with a sign, a verb and a short form of what the tool gets, the
//! reason when it fails, and the changed lines of a file: `agent.display`.

mod edits;
mod failures;
mod preview;
mod shell;

use ferrmes_commands::function;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{
    held::int,
    python::{NoValue, first_letters, json_dumps_utf8, parse, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Plain, Tuple, is_true},
    },
    skins::texts,
    step::{Step, except, read_each},
};
use edits::Before;

pub(super) const RULES: &[Rule] = &[
    function!("agent.display:_get_skin", |call| {
        let skin = Live::name(&call, "hermes_cli.skin_engine:get_active_skin");
        except(skin.make("", ()).await).map(|skin| skin.ok().flatten().map(|skin| json!(skin)))
    }),
    function!("agent.display:set_tool_preview_max_len", |call| {
        let count: Value = call.get("n")?;
        async {
            let count = int(Some(&count))?.max(0);
            keep(&near(&call), "_tool_preview_max_len", count).await
        }
        .await
    }),
    function!("agent.display:get_tool_preview_max_len", |call| {
        near(&call).field::<i64>("").await
    }),
    function!("agent.display:set_friendly_tool_labels", |call| {
        let is_on = is_true(&call.get("enabled")?);
        keep(&near(&call), "_friendly_tool_labels", is_on).await
    }),
    function!("agent.display:verbose_tool_args_text", |call| {
        let (count, is_code): (usize, bool) = (call.get("max_len")?, call.get("code_block")?);
        let args: Value = call.get("args")?;
        all_args(&near(&call), args, count, is_code).await
    }),
    function!("agent.display:get_tool_emoji", |call| {
        let (tool, default): (String, Value) = (call.get("tool_name")?, call.get("default")?);
        sign(&near(&call), &tool, default).await
    }),
    function!("agent.display:build_tool_preview", |call| {
        let (tool, count): (String, Option<i64>) = (call.get("tool_name")?, call.get("max_len")?);
        let args: Value = call.get("args")?;
        show(&call).preview(&tool, &args, count).await
    }),
    function!("agent.display:prepare_tool_preview", |call| {
        let (tool, count): (String, i64) = (call.get("tool_name")?, call.get("max_len")?);
        let (args, fallback): (Value, String) = (call.get("args")?, call.get("fallback")?);
        prepared(&show(&call), &tool, &args, fallback, count)
            .await
            .map(|preview| json!(preview))
    }),
    function!("agent.display:tool_labels_for_call", |call| {
        let (tool, args): (String, Value) = (call.get("tool_name")?, call.get("args")?);
        show(&call)
            .labels(&tool, &args)
            .await
            .map(|labels| labels.map_or(json!([]), |labels| json!(labels)))
    }),
    function!("agent.display:get_tool_verb", |call| {
        let tool: String = call.get("tool_name")?;
        let show = show(&call);
        async {
            match show.is_friendly().await? {
                true => show.verb(&tool).await,
                false => Ok(None),
            }
        }
        .await
    }),
    function!("agent.display:tool_verb_connector", |call| {
        let tool: String = call.get("tool_name")?;
        show(&call).connector(&tool).await
    }),
    plain!(
        "agent.display:verb_drops_preview",
        &[],
        |call, tool_name: String| { is_verb_alone(&tool_name) }
    ),
    function!("agent.display:build_status_phrase", |call| {
        let (tool, count): (String, usize) = (call.get("tool_name")?, call.get("max_len")?);
        let args: Value = call.get("args")?;
        status(&show(&call), &tool, &args, count).await
    }),
    function!("agent.display:_detect_tool_failure", |call| {
        let (tool, result): (String, Value) = (call.get("tool_name")?, call.get("result")?);
        let reason = failures::reason(&show(&call), &tool, &result).await;
        reason.map(|reason| Tuple {
            items: (reason.is_some(), reason.unwrap_or_default()),
        })
    }),
    function!("agent.display:edit_runs_on_local_backend", |call| {
        let (args, task): (Value, String) = (call.get("function_args")?, call.get("task_id")?);
        edits::is_here(&near(&call), &args, &task).await
    }),
    function!("agent.display:_snapshot_text", |call| {
        let file: HermesPath = call.get("path")?;
        let most = Live::name(&call, "agent.display:_MAX_SNAPSHOT_BYTES");
        most.field::<usize>("")
            .await
            .map(|most| edits::content(&file.path, most))
    }),
    function!("agent.display:capture_local_edit_snapshot", |call| {
        let (tool, args): (String, Value) = (call.get("tool_name")?, call.get("function_args")?);
        let task: Option<String> = call.get("task_id")?;
        edits::before(&near(&call), &tool, &args, task)
            .await
            .map(|before| before.map(|before| json!(before)))
    }),
    function!("agent.display:extract_edit_diff", |call| {
        let (tool, result): (String, Option<String>) =
            (call.get("tool_name")?, call.get("result")?);
        let before: Option<Before> = call.get("snapshot")?;
        edits::diff(&near(&call), &tool, result, before).await
    }),
    function!("agent.display:_summarize_rendered_diff_sections", |call| {
        let (files, lines): (usize, usize) = (call.get("max_files")?, call.get("max_lines")?);
        let diff: String = call.get("diff")?;
        edits::shown(&show(&call), &diff, files, lines).await
    }),
    function!("agent.display:render_edit_diff_with_delta", |call| {
        let tool: String = call.get("tool_name")?;
        edits::print(&show(&call), &tool).await
    }),
];

/// The setting for the length of a preview. 0 is no limit.
fn near(call: &Call) -> Live<'_> {
    Live::name(call, "agent.display:_tool_preview_max_len")
}

fn show(call: &Call) -> Show<'_> {
    Show { near: near(call) }
}

async fn keep(near: &Live<'_>, name: &str, value: impl Serialize) -> Step<()> {
    near.other("agent.display:__dict__")
        .put("", name, value)
        .await
}

/// The first letters of a text and `...`, together not longer than the limit. 0 is no limit.
pub(super) fn shorten(text: &str, limit: i64) -> String {
    let Some(limit) = usize::try_from(limit).ok().filter(|limit| *limit > 0) else {
        return text.into();
    };
    if text.chars().nth(limit).is_none() {
        text.into()
    } else if limit <= 3 {
        ".".repeat(limit)
    } else {
        format!("{}...", first_letters(text, limit - 3))
    }
}

/// The value of a JSON text, or `None` when it is none.
async fn parsed(near: &Live<'_>, text: &str) -> Step<Option<Value>> {
    match parse(text) {
        Ok(value) => Ok(Some(Plain(value).into())),
        Err(NoValue::Broken) => Ok(None),
        Err(NoValue::OnlyPython) => near.function("agent.display:safe_json_loads", [text]).await,
    }
}

/// All that a tool gets, as JSON. In a block of code a chat app shows it as it is, with real line ends.
async fn all_args(near: &Live<'_>, args: Value, count: usize, is_code: bool) -> Step<String> {
    let known = serde_json::from_value::<Plain>(args.clone()).ok();
    let mut text = match known.and_then(|Plain(args)| json_dumps_utf8(&args).ok()) {
        Some(text) => text,
        None => {
            let named = json!({"ensure_ascii": false, "default": near.other("builtins:str")});
            near.other("json:dumps")
                .call_named("", [args], named)
                .await?
        }
    };
    if count > 0 && text.chars().nth(count).is_some() {
        text = format!("{}...", first_letters(&text, count.saturating_sub(3)));
    }
    if !is_code || text.contains("```") {
        return Ok(text);
    }
    let mut shown = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match (letter, letter == '\\') {
            (_, true) => match letters.next() {
                Some('n') => shown.push('\n'),
                Some('t') => shown.push('\t'),
                other => shown.extend([letter].into_iter().chain(other)),
            },
            _ => shown.push(letter),
        }
    }
    Ok(format!("```\n{shown}\n```"))
}

/// The signs of the tools in the skin.
async fn own_signs(near: &Live<'_>) -> Step<Map<String, Value>> {
    let skin = near.made_by("agent.display:_get_skin", ()).await?;
    let Some(skin) = skin else {
        return Ok(Map::new());
    };
    let signs: Value = skin.field("tool_emojis").await?;
    Ok(texts(&signs).unwrap_or_default())
}

async fn sign(near: &Live<'_>, tool: &str, default: Value) -> Step<Value> {
    let own = own_signs(near).await?.remove(tool).filter(is_true);
    if let Some(own) = own {
        return Ok(own);
    }
    let tools = near.other("tools.registry:registry");
    let named = json!({"default": ""});
    let sign = except(tools.call_named::<Value>("get_emoji", [tool], named).await)?;
    Ok(sign.ok().filter(is_true).unwrap_or(default))
}

/// Verbs that need no more words.
fn is_verb_alone(tool: &str) -> bool {
    matches!(tool, "skills_list" | "session_search")
}

/// The tools of Hermes with a verb of their own.
const WITH_VERB: [&str; 24] = [
    "web_search",
    "web_extract",
    "browser_navigate",
    "browser_click",
    "browser_type",
    "read_file",
    "write_file",
    "patch",
    "search_files",
    "terminal",
    "execute_code",
    "image_generate",
    "video_generate",
    "text_to_speech",
    "vision_analyze",
    "session_search",
    "skill_view",
    "skills_list",
    "skill_manage",
    "delegate_task",
    "cronjob_manage",
    "clarify",
    "memory",
    "todo_list",
];

/// The texts of this module, in the language of the person.
struct Show<'a> {
    near: Live<'a>,
}

impl<'a> Show<'a> {
    async fn t(&self, key: &str, values: Value) -> Step<String> {
        self.near
            .other("agent.display:t")
            .call_named("", [key], values)
            .await
    }

    async fn is_friendly(&self) -> Step<bool> {
        let is_on = self.near.other("agent.display:_friendly_tool_labels");
        is_on.field("").await
    }

    async fn verb(&self, tool: &str) -> Step<Option<String>> {
        if !WITH_VERB.contains(&tool) {
            return Ok(None);
        }
        self.t(&format!("display.verb.{tool}"), json!({}))
            .await
            .map(Some)
    }

    /// The word between a verb and the preview.
    async fn connector(&self, tool: &str) -> Step<String> {
        let kind = match tool {
            "web_search" | "search_files" => "search",
            _ => "default",
        };
        self.t(&format!("display.verb_connector.{kind}"), json!({}))
            .await
    }

    /// The names and signs of the tools that a call runs. It is `None` when Hermes cannot tell.
    async fn labels(&self, tool: &str, args: &Value) -> Step<Option<Live<'a>>> {
        let near = &self.near;
        let args = if is_true(args) {
            args.clone()
        } else {
            json!({})
        };
        let find = near.other("tools.tool_labels:labels_for_call");
        let labels = match except(find.part_of("", (tool, args)).await)? {
            Ok(labels) => labels,
            Err(error) => {
                let text = "bridge labels failed for %s: %s";
                near.other("agent.display:logger")
                    .call::<Value>("debug", (text, tool, error.text()))
                    .await?;
                return Ok(None);
            }
        };
        let own = own_signs(near).await?;
        if own.is_empty() {
            return Ok(Some(labels));
        }
        let names: Vec<(String,)> = names(&labels).await?;
        for (place, (name,)) in names.into_iter().enumerate() {
            if let (Some(sign), Some(label)) = (own.get(&name), labels.item(place).await?) {
                let label = near
                    .other("agent.display:replace")
                    .part_of_named("", [label], json!({"emoji": sign}))
                    .await?;
                labels.put("", place, label).await?;
            }
        }
        Ok(Some(labels))
    }
}

/// The names of the labels.
async fn names(labels: &Live<'_>) -> Step<Vec<(String,)>> {
    let names: Vec<String> = read_each(labels, &["name"]).await?;
    Ok(names.into_iter().map(|name| (name,)).collect())
}

/// A preview, and what its short form does not say: whether it is short, and the address of a link.
async fn prepared<'a>(
    show: &Show<'a>,
    tool: &str,
    args: &Value,
    fallback: String,
    count: i64,
) -> Step<Live<'a>> {
    let near = &show.near;
    let build = near.other("agent.display:build_tool_preview");
    let named = json!({"max_len": 0});
    let full: Option<String> = build.call_named("", (tool, args), named).await?;
    let full = full.filter(|full| !full.is_empty()).unwrap_or(fallback);
    let text = shorten(&full, count);
    let is_short = text != full;
    let address = strip(&full);
    let is_link = is_short && is_link(near, address).await?;
    let fields = json!({"text": text, "truncated": is_short, "url": is_link.then_some(address)});
    near.other("agent.display:ToolPreview")
        .part_of_named("", (), fields)
        .await
}

async fn is_link(near: &Live<'_>, address: &str) -> Step<bool> {
    let split = near.other("agent.display:urlsplit");
    match except(split.part_of("", [address]).await)? {
        Ok(parts) => {
            let (scheme, host): (String, String) =
                crate::step::read(&parts, &["scheme", "netloc"]).await?;
            Ok(matches!(scheme.to_lowercase().as_str(), "http" | "https") && !host.is_empty())
        }
        Err(error) if error.is("builtins:ValueError") => Ok(false),
        Err(error) => Err(error),
    }
}

/// What the bot does now, for the line under its name.
async fn status(show: &Show<'_>, tool: &str, args: &Value, count: usize) -> Step<Option<String>> {
    if matches!(tool, "" | "_thinking") || !show.is_friendly().await? {
        return Ok(None);
    }
    let verb = show.verb(tool).await?;
    let mut phrase = match &verb {
        Some(verb) => {
            let first = first_letters(verb, 1);
            let verb = format!("{}{}", first.to_lowercase(), &verb[first.len()..]);
            show.t("display.status_phrase.verb", json!({"verb": verb}))
                .await?
        }
        None => {
            let key = "display.status_phrase.using_tool";
            show.t(key, json!({"tool": tool})).await?
        }
    };
    if verb.is_some() && is_true(args) && !is_verb_alone(tool) {
        let build = show.near.other("agent.display:build_tool_preview");
        let preview: Option<String> = build
            .call_named("", (tool, args), json!({"max_len": null}))
            .await?;
        let line = preview.as_deref().map(crate::loose::split_lines);
        if let Some(line) = line.as_ref().and_then(|lines| lines.first()) {
            phrase = format!("{phrase}{}{}", show.connector(tool).await?, strip(line));
        }
    }
    let is_long = phrase.chars().nth(count.saturating_sub(1)).is_some();
    let phrase = if is_long {
        first_letters(&phrase, count.saturating_sub(2)).trim_end_matches(crate::python::is_space)
    } else {
        &phrase
    };
    Ok(Some(format!("{phrase}…")))
}
