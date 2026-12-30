//! What a local viewer shows about a tool call. `test-kit/tools_display_oracle.py` explains the cases and wrote the
//! answers of Hermes.

mod hermes;

use std::{error::Error, fs, os::unix::fs::symlink, path::Path, process::Command, sync::Arc};

use ferrmes_tools::{
    context::ToolContext,
    display::{
        DiffColors, EditFolders, EditSnapshot, bounded_args, bounded_result, build_tool_preview,
        inline_diff,
    },
    json_fmt::{json_to_python_value, json_to_value},
    traits::ToolOutput,
};
use ferrmes_types::{Json, JsonObject, python_text};
use hermes::{Outcome, list, matches_hermes, text};
use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

/// The cases with each repeated text in full, for `%{line %n|300}`. A text with half of a surrogate pair has the form of
/// [`python_text`].
fn cases() -> Result<String, Box<dyn Error>> {
    let repeat = Regex::new(r"%\{([^{|}]+)\|(\d+)\}")?;
    let in_full = |found: &Captures<'_>| -> String {
        (1..=found[2].parse().unwrap_or(0))
            .map(|number: usize| found[1].replace("%n", &number.to_string()))
            .collect()
    };
    let cases = json_to_python_value(&Json::parse(include_str!("hermes/display.json"))?);
    let filled = each_text(&cases, &|text| {
        repeat.replace_all(text, in_full).into_owned()
    });
    Ok(filled.to_string())
}

fn each_text(value: &Value, change: &impl Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => change(text).into(),
        Value::Array(items) => items.iter().map(|item| each_text(item, change)).collect(),
        Value::Object(map) => map
            .iter()
            .map(|(key, item)| (change(key), each_text(item, change)))
            .collect(),
        _ => value.clone(),
    }
}

fn map(value: &Value) -> Result<&Map<String, Value>, Box<dyn Error>> {
    Ok(value.as_object().ok_or("no object")?)
}

#[test]
fn the_arguments_of_a_call_stay_below_the_limit() -> Outcome {
    matches_hermes(&cases()?, "bounded_args", |case| {
        Ok(bounded_args(map(&case["args"])?).into_owned().into())
    })
}

#[test]
fn the_result_of_a_call_stays_below_the_limit() -> Outcome {
    matches_hermes(&cases()?, "bounded_result", |case| {
        let given = &case["result"];
        let result = match given.as_str() {
            Some(text) => ToolOutput::Text(text.to_owned()),
            None => ToolOutput::Multimodal {
                content: list(given, "content").to_vec(),
                text_summary: text(given, "text_summary")?.to_owned(),
            },
        };
        let is_error = case["is_error"] == true;
        Ok(bounded_result(&result, is_error).into())
    })
}

fn preview(tool_name: &str, args: &Value, max_len: usize) -> Result<Value, Box<dyn Error>> {
    let ctx = context();
    Ok(build_tool_preview(tool_name, map(args)?, max_len, &ctx).into())
}

fn context() -> ToolContext {
    ToolContext::new("/work".into(), "/home/hermes".into())
}

#[test]
fn a_call_has_a_short_text() -> Outcome {
    matches_hermes(&cases()?, "build_tool_preview", |case| {
        let max_len = case["max_len"].as_u64().unwrap_or(0).try_into()?;
        preview(text(case, "tool")?, &case["args"], max_len)
    })
}

#[test]
fn a_command_is_shown_without_what_prepares_it() -> Outcome {
    matches_hermes(&cases()?, "terminal_preview", |case| {
        let command = python_text::to_python(text(case, "command")?);
        let args = JsonObject::from_iter([("command".into(), Json::from(&*command))]);
        let given = json_to_value(&Json::from(&args));
        let mut ctx = context();
        ctx.exact_args = Some(Arc::new(args));
        Ok(build_tool_preview("terminal", map(&given)?, 0, &ctx).into())
    })
}

/// Makes the files of a case, or removes them.
fn write(work: &Path, files: &Value) -> Outcome {
    for (path, file) in files.as_object().into_iter().flatten() {
        let path = work.join(path);
        fs::create_dir_all(path.parent().ok_or("a file has no folder")?)?;
        if file.is_null() {
            fs::remove_file(path)?;
        } else if let Some(text) = file.as_str() {
            fs::write(path, text)?;
        } else if let Some(target) = file["link"].as_str() {
            symlink(target, path)?;
        } else if let Some(digits) = file["hex"].as_str() {
            let bytes = (0..digits.len()).step_by(2);
            let bytes = bytes.map(|at| u8::from_str_radix(&digits[at..at + 2], 16));
            fs::write(path, bytes.collect::<Result<Vec<_>, _>>()?)?;
        } else if file["folder"] == true {
            fs::create_dir(path)?;
        } else {
            assert_eq!(file["pipe"], true, "unknown file {file}");
            assert!(Command::new("mkfifo").arg(path).status()?.success());
        }
    }
    Ok(())
}

#[test]
fn an_edit_shows_the_lines_that_it_changed() -> Outcome {
    matches_hermes(&cases()?, "inline_diff", |case| {
        let folder = tempfile::tempdir()?;
        let root = folder.path().canonicalize()?;
        let root_name = root.to_str().ok_or("the folder has no usual name")?;
        let case = each_text(case, &|text| text.replace("$T", root_name));
        let (work, home) = (root.join("work"), root.join("home"));
        for folder in [&work, &home, &root.join("other")] {
            fs::create_dir(folder)?;
        }
        let or_work = |key: &str| case[key].as_str().map_or(work.as_path(), Path::new);
        let folders = EditFolders {
            chat: or_work("chat"),
            home: &home,
            process: or_work("process"),
        };
        let tool_name = text(&case, "tool")?;

        write(&work, &case["files"])?;
        let snapshot = EditSnapshot::capture(tool_name, map(&case["args"])?, folders);
        write(&work, &case["after"])?;
        let diff = inline_diff(
            tool_name,
            text(&case, "result")?,
            snapshot.as_ref(),
            &DiffColors::default(),
        );
        Ok(diff.map(|diff| diff.replace(root_name, "$T")).into())
    })
}

#[test]
fn a_diff_has_the_colors_of_the_skin() -> Outcome {
    let diff =
        "--- a/app.py\n+++ b/app.py\n@@ -1,2 +1,2 @@\n import os\n-DEBUG = True\n+DEBUG = False\n";
    let result = json!({"success": true, "diff": diff}).to_string();
    matches_hermes(&cases()?, "diff_colors", |case| {
        let colors = DiffColors::of_skin(map(&case["colors"])?);
        Ok(inline_diff("patch", &result, None, &colors).into())
    })
}
