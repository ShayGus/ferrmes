//! The files that a tool made in this turn. The model has to name such a file in its answer. This code adds a file that
//! the model forgot, and repairs the path of a screenshot that the model wrote wrong.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use super::{Result, tags::take_files};
use crate::gateway::{
    delivery::{caught, objects::said},
    pattern::{Pattern, group},
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{Plain, Set, Tuple, is_true, to_text},
    },
};

const TAG: &str = "MEDIA:";
const VOICE: &str = "[[audio_as_voice]]";
const SCREEN: &str = "computer_use";

/// The path of a file with a known ending, after the tag.
static TAGGED: Pattern = Pattern::new(
    r"MEDIA:((?:[A-Za-z]:[/\\]|/|~\/)\S+\.(?:png|jpe?g|gif|webp|mp4|mov|avi|mkv|webm|ogg|opus|mp3|wav|m4a|flac|epub|pdf|zip|rar|7z|docx?|xlsx?|pptx?|txt|csv|apk|ipa))",
    "i",
);
/// The same path in a field of JSON. There it can have spaces.
static IN_FIELD: Pattern = Pattern::new(
    r"(?:[A-Za-z]:[/\\]|/|~\/).+\.(?:png|jpe?g|gif|webp|mp4|mov|avi|mkv|webm|ogg|opus|mp3|wav|m4a|flac|epub|pdf|zip|rar|7z|docx?|xlsx?|pptx?|txt|csv|apk|ipa)",
    "i",
);
static FULL: Pattern = Pattern::new(r"(?:[A-Za-z]:[/\\]|/|\\\\)", "");
static SCREEN_NAME: Pattern = Pattern::new(r"computer_use_[0-9a-f]{32}\.(?:png|jpe?g)", "i");
static SCREEN_LINE: Pattern = Pattern::new(
    r"\(shareable screenshot saved to (?P<path>(?:[A-Za-z]:[/\\]|/|\\\\)[^\r\n]*?computer_use_[0-9a-f]{32}\.(?:png|jpe?g))\)",
    "i",
);

type Message = Map<String, Value>;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.run_media_append:_json_payload_media_paths",
        &[],
        |call, tool_name: Option<String>, content: String| {
            paths_in(tool_name.as_deref().unwrap_or_default(), &content)
        }
    ),
    flow!(
        "gateway.run_media_append:_collect_auto_append_media_tags",
        &[],
        |call,
         messages: Vec<Message>,
         history_offset: usize,
         history_media_paths: Option<Set<String>>| async {
            let new = messages.get(history_offset..).unwrap_or(&messages);
            let old = history_media_paths.map(|paths| paths.items);
            let found = forgotten(&any(call), new, &old.unwrap_or_default()).await?;
            Ok(Tuple { items: found })
        }
    ),
    flow!(
        "gateway.run_media_append:_collect_history_media_paths",
        &[],
        |call, agent_history: Vec<Message>| async {
            let items = already_sent(&any(call), &agent_history).await?;
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.media_repair:tool_name_by_call_id",
        &[],
        |call, messages: Vec<Message>| async { tools(&any(call), &messages).await }
    ),
    flow!(
        "gateway.media_repair:_underlying_tool_name",
        &[],
        |call, name: String, arguments: Value| async {
            real_tool(&any(call), name, &arguments).await
        }
    ),
    plain!(
        "gateway.media_repair:_computer_use_capture_basename",
        &[],
        |call, path: Value| {
            let path = Some(path).filter(is_true).and_then(|path| to_text(&path));
            screen_name(&path.unwrap_or_default())
        }
    ),
    plain!(
        "gateway.media_repair:_current_turn_messages",
        &[],
        |call, messages: Vec<Value>, history_offset: usize| this_turn(&messages, history_offset)
    ),
    flow!(
        "gateway.media_repair:_canonical_capture_paths",
        &[],
        |call, turn_messages: Vec<Message>| async {
            let paths = screens_of(&any(call), &turn_messages).await?;
            Ok(paths)
        }
    ),
    flow!(
        "gateway.media_repair:repair_explicit_computer_use_media_paths",
        &[],
        |call, response: String, messages: Value, history_offset: Value| async {
            let work = "gateway.media_repair:_repair_explicit_computer_use_media_paths_inner";
            let args = (&response, messages, history_offset);
            let text = Live::argument(call, "response");
            let fixed = caught(text.function::<String>(work, args).await)?;
            Ok(fixed.unwrap_or_else(|_| {
                tracing::debug!("computer_use media path repair failed");
                response
            }))
        }
    ),
    flow!(
        "gateway.media_repair:_repair_explicit_computer_use_media_paths_inner",
        &[],
        |call, response: String, messages: Vec<Value>, history_offset: usize| async {
            if !response.contains(TAG) {
                return Ok(response);
            }
            let any = any(call);
            let turn = this_turn(&messages, history_offset).iter();
            let turn: Vec<Message> = turn.filter_map(|one| one.as_object().cloned()).collect();
            let known = screens_of(&any, &turn).await?;
            if known.is_empty() {
                return Ok(response);
            }
            let mut fixed = response.clone();
            for (written, _) in take_files(&any, response).await?.0 {
                let name = screen_name(&written);
                if let Some((_, path)) = known.get_key_value(&name)
                    && *path != written
                {
                    fixed = fixed.replace(&written, path);
                }
            }
            Ok(fixed)
        }
    ),
];

fn any(call: &Call) -> Live<'_> {
    Live::name(call, "tools.deferral:TOOL_CALL_NAME")
}

/// The field with the finished file, for the tools that answer with JSON. The first one with a path counts.
fn fields_of(tool: &str) -> Option<&'static [&'static str]> {
    match tool {
        "image_generate" => Some(&["host_image", "image", "agent_visible_image"]),
        "video_generate" => Some(&["video"]),
        _ => None,
    }
}

fn paths_in(tool: &str, content: &str) -> Vec<String> {
    let Some(fields) = fields_of(tool) else {
        return Vec::new();
    };
    let Ok(Value::Object(answer)) = serde_json::from_str(content) else {
        return Vec::new();
    };
    if !answer.get("success").is_some_and(is_true) {
        return Vec::new();
    }
    let paths = fields
        .iter()
        .filter_map(|field| answer.get(*field)?.as_str());
    let paths = paths.filter(|path| !path.is_empty());
    paths.map(str::to_owned).collect()
}

fn role(message: &Message) -> &str {
    message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The number of the call that a message answers.
fn call_of(message: &Message) -> String {
    let number = said(message, "tool_call_id");
    if number.is_empty() {
        said(message, "call_id")
    } else {
        number
    }
}

/// The name of the tool for each call in these messages.
async fn tools(any: &Live<'_>, messages: &[Message]) -> Result<Message> {
    let mut tools = Message::new();
    for message in messages
        .iter()
        .filter(|message| role(message) == "assistant")
    {
        let calls = message.get("tool_calls").and_then(Value::as_array);
        for made in calls.into_iter().flatten().filter_map(Value::as_object) {
            let mut number = said(made, "id");
            if number.is_empty() {
                number = said(made, "call_id");
            }
            let nothing = Message::new();
            let function = made.get("function").and_then(Value::as_object);
            let function = function.unwrap_or(&nothing);
            let mut name = said(function, "name");
            if name.is_empty() {
                name = said(made, "name");
            }
            if !number.is_empty() && !name.is_empty() {
                let args = function.get("arguments").unwrap_or(&Value::Null);
                tools.insert(number, real_tool(any, name, args).await?.into());
            }
        }
    }
    Ok(tools)
}

/// The model starts some tools through another tool. This gives the one that ran.
async fn real_tool(any: &Live<'_>, name: String, args: &Value) -> Result<String> {
    if any.field::<String>("").await? != name {
        return Ok(name);
    }
    let args = match args {
        Value::String(text) => match serde_json::from_str(text) {
            // The model wrote them, so a name such as `$new` must not reach Python as it is.
            Ok(args) => Plain(args).into(),
            Err(_) => return Ok(name),
        },
        args => args.clone(),
    };
    let args = Some(args).filter(Value::is_object).unwrap_or(json!({}));
    let read = "tools.deferral:normalize_tool_call_entries";
    let Tuple {
        items: (entries, problem),
    }: Tuple<(Value, Value)> = any.function(read, [args]).await?;
    // Tools of this computer never run several at once this way.
    let tool = match entries.as_array().map(Vec::as_slice) {
        Some([one]) if !is_true(&problem) => one.get("name").and_then(Value::as_str),
        _ => None,
    };
    Ok(tool.map_or(name, str::to_owned))
}

/// The files of the tools that make files, as tags for the answer. The second value says that one is a voice message.
async fn forgotten(
    any: &Live<'_>,
    messages: &[Message],
    old: &[String],
) -> Result<(Vec<String>, bool)> {
    let tools = tools(any, messages).await?;
    let (mut tags, mut is_voice) = (Vec::new(), false);
    for message in messages {
        if !matches!(role(message), "tool" | "function") {
            continue;
        }
        let Some(tool) = tools.get(&call_of(message)).and_then(Value::as_str) else {
            continue;
        };
        let content = said(message, "content");
        // The text of such a tool also has the words of the user, and a tag there is not a file.
        if fields_of(tool).is_some() {
            let mut paths = paths_in(tool, &content).into_iter();
            let path = paths.find(|path| IN_FIELD.fits(path).is_some() && !old.contains(path));
            tags.extend(path.map(|path| format!("{TAG}{path}")));
        } else if matches!(tool, "text_to_speech" | "text_to_speech_tool") {
            let paths = tagged(&content).into_iter();
            let paths = paths.filter(|path| !old.contains(path));
            tags.extend(paths.map(|path| format!("{TAG}{path}")));
            is_voice |= content.contains(TAG) && content.contains(VOICE);
        }
    }
    Ok((tags, is_voice))
}

fn tagged(content: &str) -> Vec<String> {
    let paths = TAGGED.all(content).map(|found| {
        let path = strip(group(&found, 1).unwrap_or_default());
        path.trim_end_matches(['"', ',', '}']).to_owned()
    });
    paths.filter(|path| !path.is_empty()).collect()
}

/// The files that earlier turns sent.
async fn already_sent(any: &Live<'_>, messages: &[Message]) -> Result<Vec<String>> {
    let tools = tools(any, messages).await?;
    let mut paths = HashSet::new();
    for message in messages {
        let role = role(message);
        if !matches!(role, "assistant" | "tool" | "function") {
            continue;
        }
        let content = said(message, "content");
        if role != "assistant" {
            let tool = tools.get(&call_of(message)).and_then(Value::as_str);
            if let Some(tool) = tool.filter(|tool| fields_of(tool).is_some()) {
                paths.extend(paths_in(tool, &content).into_iter().next());
                continue;
            }
        }
        if content.contains(TAG) {
            paths.extend(tagged(&content));
            let files = take_files(any, content).await?.0;
            paths.extend(files.into_iter().map(|(path, _)| path));
        }
    }
    Ok(paths.into_iter().collect())
}

/// The name of a screenshot in small letters, or nothing for another file.
fn screen_name(path: &str) -> String {
    let path = strip(path).trim_matches(['`', '"', '\'']);
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    if SCREEN_NAME.fits(name).is_some() {
        name.to_lowercase()
    } else {
        String::new()
    }
}

/// The paths of the screenshots in an answer of the tool. It is JSON, a list of parts, or text.
/// This is `gateway.media_repair:_iter_computer_use_capture_paths` of Hermes.
fn screens(content: &Value, paths: &mut Vec<String>) {
    match content {
        Value::String(text) => {
            let text = strip(text);
            if text.starts_with(['{', '[']) {
                // In JSON text each `\` is there twice, so a search in the text gives a wrong path.
                if let Ok(content) = serde_json::from_str(text) {
                    screens(&content, paths);
                }
            } else {
                let found = SCREEN_LINE.all(text);
                let found = found.filter_map(|found| Some(strip(group(&found, 1)?).to_owned()));
                paths.extend(found);
            }
        }
        Value::Array(parts) => parts.iter().for_each(|part| screens(part, paths)),
        Value::Object(content) => {
            let about = content
                .get("meta")
                .and_then(|about| about.get("screenshot_path"));
            let holders = [content.get("screenshot_path"), about];
            let found = holders.into_iter().flatten().filter_map(Value::as_str);
            paths.extend(found.map(str::to_owned));
            for field in ["content", "text", "text_summary", "summary"] {
                if let Some(part) = content.get(field) {
                    screens(part, paths);
                }
            }
        }
        _ => {}
    }
}

/// The messages since the start of this turn. After a compression the count can be wrong, and then the last message of
/// the user is the start.
fn this_turn(messages: &[Value], count: usize) -> &[Value] {
    messages.get(count..).unwrap_or_else(|| {
        let is_user = |message: &Value| message.get("role").is_some_and(|role| role == "user");
        let start = messages.iter().rposition(is_user);
        start.map_or(&[], |start| &messages[start..])
    })
}

/// The name and the path of each screenshot of this turn.
async fn screens_of(any: &Live<'_>, messages: &[Message]) -> Result<BTreeMap<String, String>> {
    let tools = tools(any, messages).await?;
    let mut known = BTreeMap::new();
    for message in messages {
        if !matches!(role(message), "tool" | "function") {
            continue;
        }
        let mut tool = said(message, "name");
        if tool.is_empty() {
            tool = said(message, "tool_name");
        }
        if tool.is_empty() {
            tool = said(&tools, &call_of(message));
        }
        if tool != SCREEN {
            continue;
        }
        let mut paths = Vec::new();
        if let Some(content) = message.get("content") {
            screens(content, &mut paths);
        }
        for path in paths {
            let name = screen_name(&path);
            if !name.is_empty() && FULL.fits_at(&path, 0).is_some() {
                known.insert(name, path);
            }
        }
    }
    Ok(known)
}
