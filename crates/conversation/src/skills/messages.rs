//! The messages that load skills: the text of each `SKILL.md`, and before it a note for the agent.

use std::{fs, path::Path};

use ferrmes_commands::function;
use serde_json::{Value, json};

use super::{
    commands::{are_off, near, own},
    folders::Fields,
};
use crate::{
    loose::{dict, text, to_text},
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Set, Tuple, is_true},
    },
    step::{Step, except},
};

const AMBIGUOUS: &str = "Ambiguous skill name ";

/// The message, the names of the skills in it, and the names that no skill has.
pub type Loaded = Tuple<(String, Vec<String>, Vec<String>)>;

pub const RULES: &[Rule] = &[
    function!("agent.skill_commands:_load_skill_payload", |call| {
        let (id, task): (Option<String>, Value) =
            (call.get("skill_identifier")?, call.get("task_id")?);
        read(&near(&call), strip(&id.unwrap_or_default()), &task).await
    }),
    plain!(
        "agent.skill_commands:ambiguous_skill_label",
        &[],
        |call, identifier: String, payload: Value| { ambiguous(&identifier, &payload) }
    ),
    function!("agent.skill_commands:_missing_skill_label", |call| {
        let id: String = call.get("identifier")?;
        missing_label(&near(&call), &id).await
    }),
    plain!(
        "agent.skill_commands:format_missing_skills",
        &[],
        |call, missing: Vec<String>| {
            let (mut texts, unknown): (Vec<_>, Vec<_>) = missing
                .into_iter()
                .partition(|name| name.starts_with(AMBIGUOUS));
            if !unknown.is_empty() {
                texts.push(format!("Unknown skill(s): {}", unknown.join(", ")));
            }
            texts.join("; ")
        }
    ),
    function!("agent.skill_commands:_build_skill_message", |call| {
        let skill = Skill {
            fields: call.get("loaded_skill")?,
            folder: call.get("skill_dir")?,
            note: call.get("activation_note")?,
            task: call.get("session_id")?,
        };
        let (instruction, runtime): (Value, Value) =
            (call.get("user_instruction")?, call.get("runtime_note")?);
        skill
            .message(&near(&call), &text(&instruction), &text(&runtime))
            .await
    }),
    function!("agent.skill_commands:_render_skill_block", |call| {
        let loaded = Live::argument(&call, "loaded");
        let (note, task): (Value, Value) = (call.get("activation_note")?, call.get("task_id")?);
        let mut named: Fields = call.get("message_kwargs")?;
        named.insert("session_id".to_owned(), task.clone());
        block(&loaded, &note, &task, named).await
    }),
    function!("agent.skill_commands:_disabled_skill_names", |call| {
        let app: Value = call.get("platform")?;
        let find = near(&call).other("agent.skill_utils:get_disabled_skill_names");
        let names = find
            .call_named::<Set<String>>("", (), json!({"platform": app}))
            .await;
        except(names).map(|names| {
            names.unwrap_or(Set {
                items: Vec::new(),
                is_frozen: false,
            })
        })
    }),
    function!(
        "agent.skill_commands:build_skill_invocation_message",
        |call| {
            let [key, instruction, task, runtime] = [
                call.get("cmd_key")?,
                call.get("user_instruction")?,
                call.get("task_id")?,
                call.get("runtime_note")?,
            ];
            for_one(
                &near(&call),
                &key,
                json!({"user_instruction": instruction, "runtime_note": runtime}),
                &task,
            )
            .await
        }
    ),
    function!(
        "agent.skill_commands:split_stacked_skill_commands",
        |call| {
            let (rest, interactive): (Option<String>, Value) =
                (call.get("rest")?, call.get("interactive")?);
            first_skills(&near(&call), rest.unwrap_or_default(), &interactive)
                .await
                .map(|items| Tuple { items })
        }
    ),
    function!(
        "agent.skill_commands:build_stacked_skill_invocation_message",
        |call| {
            let keys: Vec<String> = call.get("cmd_keys")?;
            let (instruction, task): (Value, Value) =
                (call.get("user_instruction")?, call.get("task_id")?);
            for_more(&near(&call), keys, &text(&instruction), &task).await
        }
    ),
    function!(
        "agent.skill_commands:build_preloaded_skills_prompt",
        |call| {
            let ids: Vec<Option<String>> = call.get("skill_identifiers")?;
            let known: Option<Set<String>> = call.get("excluded_loaded_names")?;
            let task: Value = call.get("task_id")?;
            for_start(
                &near(&call),
                ids,
                known.map_or_default(|known| known.items),
                &task,
            )
            .await
        }
    ),
];

/// What `skill_view` says about a skill, its folder and its name.
async fn payload<'a>(near: &Live<'a>, id: &str, task: &Value) -> Step<Option<Live<'a>>> {
    own(near, "_load_skill_payload")
        .make_named("", [id], json!({"task_id": task}))
        .await
}

async fn view(near: &Live<'_>, id: &str, named: Value) -> Step<Value> {
    let name: String = near
        .function("agent.skill_utils:normalize_skill_lookup_name", [id])
        .await?;
    let text: String = near
        .other("tools.skills_tool:skill_view")
        .call_named("", [&name], named)
        .await?;
    let mut answer: Value = near
        .function("agent.skill_commands:json.loads", [text])
        .await?;
    if let Value::Object(answer) = &mut answer {
        answer.entry("name").or_insert_with(|| name.into());
    }
    Ok(answer)
}

async fn read(
    near: &Live<'_>,
    id: &str,
    task: &Value,
) -> Step<Option<Tuple<(Value, Option<HermesPath>, String)>>> {
    if are_off(near).await? || id.is_empty() {
        return Ok(None);
    }
    let answer = view(near, id, json!({"task_id": task, "preprocess": false})).await;
    let Ok(answer) = except(answer)? else {
        return Ok(None);
    };
    if !is_true(&answer["success"]) {
        return Ok(None);
    }
    let folder = match text(&answer["skill_dir"]) {
        folder if !folder.is_empty() => Some(folder.into()),
        _ => match Path::new(&text(&answer["path"])).parent() {
            Some(parent) => {
                let folder = near
                    .function::<HermesPath>("tools.skills_tool:_skills_dir", ())
                    .await;
                except(folder)?.ok().map(|folder| folder.path.join(parent))
            }
            None => None,
        },
    };
    let name = to_text(&answer["name"]);
    Ok(Some(Tuple {
        items: (answer, folder.map(|path| HermesPath { path }), name),
    }))
}

fn ambiguous(id: &str, payload: &Value) -> Option<String> {
    let names = dict(payload)?
        .get("load_names")?
        .as_array()
        .filter(|names| !names.is_empty())?;
    let names: Vec<_> = names.iter().map(to_text).collect();
    Some(format!("{AMBIGUOUS}{id}: use one of {}", names.join(", ")))
}

async fn missing_label(near: &Live<'_>, id: &str) -> Step<String> {
    let answer = view(near, id, json!({"preprocess": false})).await;
    let label = except(answer)?
        .ok()
        .and_then(|answer| ambiguous(id, &answer));
    Ok(label.unwrap_or_else(|| id.to_owned()))
}

struct Skill {
    fields: Fields,
    folder: Option<HermesPath>,
    note: String,
    task: Value,
}

impl Skill {
    fn field(&self, name: &str) -> &Value {
        self.fields.get(name).unwrap_or(&Value::Null)
    }

    /// The files of the skill beside `SKILL.md`, as paths in its folder.
    fn files(&self) -> Vec<String> {
        let linked = self.field("linked_files").as_object().into_iter().flatten();
        let linked = linked.filter_map(|(_, files)| files.as_array()).flatten();
        let files: Vec<_> = linked
            .map(|file| to_text(file).trim_start_matches("./").to_owned())
            .collect();
        let Some(folder) = self.folder.as_ref().filter(|_| files.is_empty()) else {
            return files;
        };
        let mut files = Vec::new();
        for part in ["references", "templates", "scripts", "assets"] {
            let mut found = Vec::new();
            add_files(&folder.path.join(part), &mut found);
            found.sort();
            let found = found
                .iter()
                .filter_map(|file| file.strip_prefix(&folder.path).ok());
            files.extend(found.map(|file| file.to_string_lossy().into_owned()));
        }
        files
    }

    /// The settings of the skill with their values, so that the agent does not have to look for them.
    async fn settings(&self, near: &Live<'_>) -> Step<Vec<String>> {
        let own = [self.field("raw_content"), self.field("content")]
            .into_iter()
            .find(|text| is_true(text));
        let head: Tuple<(Value, Value)> = near
            .function(
                "agent.skill_utils:parse_frontmatter",
                [own.map_or_default(to_text)],
            )
            .await?;
        let settings: Value = near
            .function(
                "agent.skill_utils:extract_skill_config_vars",
                [head.items.0],
            )
            .await?;
        let values: Fields = near
            .function("agent.skill_utils:resolve_skill_config_values", [settings])
            .await?;
        if values.is_empty() {
            return Ok(Vec::new());
        }
        let home: String = near
            .function("agent.skill_commands:display_hermes_home", ())
            .await?;
        let mut lines = vec![
            String::new(),
            format!("[Skill config (from {home}/config.yaml):"),
        ];
        lines.extend(values.iter().map(|(key, value)| {
            let value = if is_true(value) {
                to_text(value)
            } else {
                "(not set)".to_owned()
            };
            format!("  {key} = {value}")
        }));
        lines.push("]".to_owned());
        Ok(lines)
    }

    async fn message(&self, near: &Live<'_>, instruction: &str, runtime: &str) -> Step<String> {
        let settings: Value = near
            .function("agent.skill_commands:_load_skills_config", ())
            .await?;
        let content = near
            .other("agent.skill_commands:preprocess_skill_content")
            .call_named::<String>(
                "",
                (text(self.field("content")), &self.folder, &self.task),
                json!({"skills_cfg": settings}),
            );
        let content = content.await?;
        let mut parts = vec![self.note.clone(), String::new(), strip(&content).to_owned()];
        let folder = self
            .folder
            .as_ref()
            .map(|folder| folder.path.to_string_lossy());
        if let Some(folder) = &folder {
            parts.extend([
                String::new(),
                format!("[Skill directory: {folder}]"),
                "Resolve any relative paths in this skill (e.g. `scripts/foo.js`, `templates/config.yaml`) against \
                 that directory, then run them with the terminal tool using the absolute path."
                    .to_owned(),
            ]);
        }
        parts.extend(except(self.settings(near).await)?.unwrap_or_default());
        if let Some(note) = self.setup_note() {
            parts.extend([String::new(), format!("[Skill setup note: {note}]")]);
        }
        let files = self.files();
        if let (Some(folder), Some(path), false) = (&folder, &self.folder, files.is_empty()) {
            let root: HermesPath = near.function("tools.skills_tool:_skills_dir", ()).await?;
            let name = match path.path.strip_prefix(&root.path) {
                Ok(name) => name.to_string_lossy().into_owned(),
                Err(_) if is_true(self.field("name")) => to_text(self.field("name")),
                Err(_) => path
                    .path
                    .file_name()
                    .map_or_default(|name| name.to_string_lossy().into_owned()),
            };
            parts.extend([
                String::new(),
                "[This skill has supporting files (paths relative to the skill directory above):]"
                    .to_owned(),
            ]);
            parts.extend(files.iter().map(|file| format!("- {file}")));
            let end: String = near
                .other("agent.skill_commands:_SUPPORTING_FILES_END")
                .field("")
                .await?;
            parts.push(format!(
                "\nLoad any of these with skill_view(name=\"{name}\", file_path=\"<path>\"), or run scripts directly \
                 by absolute path (e.g. `node {folder}{end}"
            ));
        }
        let mut stable = None;
        if !instruction.is_empty() {
            let start: String = near
                .other("agent.skill_commands:_SINGLE_SKILL_INSTRUCTION")
                .field("")
                .await?;
            parts.push(String::new());
            // Everything before the words of the person stays the same, so the provider can keep it.
            stable = Some(format!("{}\n{start}", parts.join("\n")));
            parts.push(format!("{start}{instruction}"));
        }
        if !runtime.is_empty() {
            parts.extend([String::new(), format!("[Runtime note: {runtime}]")]);
        }
        if let Some(stable) = stable {
            near.function::<Value>("agent.skill_commands:register_stable_prefix", [stable])
                .await?;
        }
        Ok(parts.join("\n"))
    }

    fn setup_note(&self) -> Option<String> {
        if is_true(self.field("setup_skipped")) {
            let note = "Required environment setup was skipped. Continue loading the skill and explain any reduced \
                        functionality if it matters.";
            return Some(note.to_owned());
        }
        let note = Some(self.field("setup_note")).filter(|_| is_true(self.field("setup_needed")));
        let notes = [Some(self.field("gateway_setup_hint")), note];
        notes
            .into_iter()
            .flatten()
            .find(|note| is_true(note))
            .map(to_text)
    }
}

/// All files in a folder and in the folders in it, without links.
fn add_files(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => add_files(&entry.path(), found),
            Ok(kind) if kind.is_file() => found.push(entry.path()),
            _ => {}
        }
    }
}

/// The text of one loaded skill. The curator counts its use.
async fn block(loaded: &Live<'_>, note: &Value, task: &Value, named: Fields) -> Step<String> {
    let parts: Tuple<(Value, Value, String)> = loaded.field("").await?;
    let (fields, folder, name) = parts.items;
    let count = loaded.other("tools.skill_usage:bump_use");
    let _ = except(
        count
            .call_named::<Value>("", [name], json!({"task_id": task}))
            .await,
    )?;
    let build = own(loaded, "_build_skill_message");
    build
        .call_named("", (fields, folder, note), named.into())
        .await
}

/// The skills to load, by their names or their paths.
#[derive(Default)]
pub struct Wanted {
    pub ids: Vec<String>,
    /// The skills that the person switched off.
    pub off: Vec<String>,
    pub off_is_missing: bool,
    /// The skills that the chat has already. They get no second text.
    pub known: Vec<String>,
    /// The commands, when `ids` has commands in place of names.
    pub commands: Option<Fields>,
}

#[derive(Default)]
pub struct Blocks {
    pub names: Vec<String>,
    pub missing: Vec<String>,
    pub off: Vec<String>,
    pub texts: Vec<String>,
}

impl Wanted {
    pub async fn blocks<'a>(
        &self,
        near: &Live<'a>,
        task: &Value,
        note: impl Fn(&str) -> String,
    ) -> Step<Blocks> {
        let mut blocks = Blocks::default();
        let mut seen: Vec<&str> = Vec::new();
        for id in self.ids.iter().filter(|id| !id.is_empty()) {
            if seen.contains(&id.as_str()) {
                continue;
            }
            seen.push(id);
            let path = match &self.commands {
                Some(commands) => commands.get(id).map(id_of),
                None => Some(id.clone()),
            };
            let loaded = match path {
                Some(path) => payload(near, &path, task).await?,
                None => None,
            };
            let Some(loaded) = loaded else {
                let label = if self.commands.is_some() {
                    id.trim_start_matches('/').to_owned()
                } else if self.off_is_missing {
                    // This text can say that two skills have the name.
                    near.function("agent.skill_commands:_missing_skill_label", [id])
                        .await?
                } else {
                    id.clone()
                };
                blocks.missing.push(label);
                continue;
            };
            let name: String = loaded.value(2).await?;
            let short = name.split_once(':').map(|(_, short)| short);
            if self
                .off
                .iter()
                .any(|off| *off == name || off == id || Some(off.as_str()) == short)
            {
                if self.off_is_missing {
                    blocks.missing.push(id.clone());
                } else {
                    blocks
                        .off
                        .push(if name.is_empty() { id.clone() } else { name });
                }
                continue;
            }
            if !self.known.contains(&name) {
                let text = own(near, "_render_skill_block").call("", (&loaded, note(&name), task));
                blocks.texts.push(text.await?);
            }
            blocks.names.push(name);
        }
        Ok(blocks)
    }
}

/// What the note before more than one skill says.
pub struct Header {
    pub subject: String,
    pub lead: Option<String>,
    pub more: String,
    pub instruction: String,
}

impl Blocks {
    pub fn message(self, header: &Header) -> Loaded {
        let mut lines = vec![
            format!(
                "[IMPORTANT: The user has invoked the {}, loading {} skills together. Treat every skill below as \
                 active guidance for this turn.]",
                header.subject,
                self.names.len()
            ),
            String::new(),
        ];
        lines.extend(header.lead.clone());
        lines.push(format!("Skills loaded: {}", self.names.join(", ")));
        if !self.missing.is_empty() {
            lines.push(format!(
                "Skills missing (skipped): {}",
                self.missing.join(", ")
            ));
        }
        if !self.off.is_empty() {
            lines.push(format!(
                "Skills disabled for this platform (skipped): {}",
                self.off.join(", ")
            ));
        }
        for (label, text) in [("Bundle", &header.more), ("User", &header.instruction)] {
            if !text.is_empty() {
                lines.extend([String::new(), format!("{label} instruction: {text}")]);
            }
        }
        let mut texts = vec![lines.join("\n")];
        texts.extend(self.texts);
        Tuple {
            items: (texts.join("\n\n"), self.names, self.missing),
        }
    }
}

/// The name for `skill_view` in the entry of a command.
fn id_of(info: &Value) -> String {
    let own = &info["skill_identifier"];
    to_text(if is_true(own) {
        own
    } else {
        &info["skill_dir"]
    })
}

async fn for_one(near: &Live<'_>, key: &Value, named: Value, task: &Value) -> Step<Option<String>> {
    let all = own(near, "get_interactive_skill_commands")
        .part_of("", ())
        .await?;
    let info: Value = all.call("get", [key]).await?;
    if !is_true(&info) {
        return Ok(None);
    }
    let Some(loaded) = payload(near, &id_of(&info), task).await? else {
        return Ok(None);
    };
    let name: String = loaded.value(2).await?;
    let note = format!(
        "[IMPORTANT: The user has invoked the \"{name}\" skill, indicating they want you to follow its instructions. \
         The full skill content is loaded below.]"
    );
    own(near, "_render_skill_block")
        .call_named("", (loaded, note, task), named)
        .await
        .map(Some)
}

/// The skills at the start of a text, such as `/one /two do this`, and the rest of the text. At most 4 more skills.
async fn first_skills(
    near: &Live<'_>,
    rest: String,
    interactive: &Value,
) -> Step<(Vec<String>, String)> {
    let (mut keys, mut rest) = (Vec::new(), rest);
    while keys.len() < 4 {
        let text = rest.trim_start_matches(crate::python::is_space);
        if !text.starts_with('/') {
            break;
        }
        let (word, tail) = text
            .split_once(crate::python::is_space)
            .unwrap_or((text, ""));
        let find = own(near, "resolve_skill_command_key");
        let key = find.call_named::<Option<String>>(
            "",
            [word.trim_start_matches('/')],
            json!({"interactive": interactive}),
        );
        let Some(key) = key.await?.filter(|key| !keys.contains(key)) else {
            break;
        };
        keys.push(key);
        rest = tail.trim_start_matches(crate::python::is_space).to_owned();
    }
    Ok((keys, strip(&rest).to_owned()))
}

async fn for_more(
    near: &Live<'_>,
    keys: Vec<String>,
    instruction: &str,
    task: &Value,
) -> Step<Option<Loaded>> {
    let commands = near
        .function("agent.skill_commands:get_interactive_skill_commands", ())
        .await?;
    let ids: Vec<_> = keys.into_iter().filter(|key| !key.is_empty()).collect();
    let typed = ids.join(" ");
    let wanted = Wanted {
        ids,
        commands: Some(commands),
        ..Wanted::default()
    };
    let note = |name: &str| format!("[Loaded as part of the stacked skill invocation \"{name}\".]");
    let blocks = wanted.blocks(near, task, note).await?;
    if blocks.texts.is_empty() {
        return Ok(None);
    }
    let header = Header {
        subject: format!("\"{typed}\" stacked skill bundle"),
        lead: None,
        more: String::new(),
        instruction: instruction.to_owned(),
    };
    Ok(Some(blocks.message(&header)))
}

/// The skills that a terminal starts with. A skill that the person switched off counts as missing.
async fn for_start(
    near: &Live<'_>,
    ids: Vec<Option<String>>,
    known: Vec<String>,
    task: &Value,
) -> Step<Loaded> {
    if are_off(near).await? {
        let ids = ids.into_iter().flatten().collect();
        return Ok(Tuple {
            items: (String::new(), Vec::new(), ids),
        });
    }
    let off: Set<String> = near
        .function("agent.skill_commands:_disabled_skill_names", ())
        .await?;
    let ids = ids
        .into_iter()
        .map(|id| strip(&id.unwrap_or_default()).to_owned())
        .collect();
    let wanted = Wanted {
        ids,
        off: off.items,
        off_is_missing: true,
        known,
        commands: None,
    };
    let note = |name: &str| {
        format!(
            "[IMPORTANT: The user launched this CLI session with the \"{name}\" skill preloaded. Treat its \
             instructions as active guidance for the duration of this session unless the user overrides them.]"
        )
    };
    let blocks = wanted.blocks(near, task, note).await?;
    Ok(Tuple {
        items: (blocks.texts.join("\n\n"), blocks.names, blocks.missing),
    })
}
