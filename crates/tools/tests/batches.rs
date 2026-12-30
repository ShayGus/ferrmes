//! The plan of a batch of tool calls, the marks around its results and the native blocks of its calls, against Hermes
//! Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! The cases are in `hermes/batch_planning.json`. They are the ones of `test_tool_batch_segmentation.py`,
//! `test_tool_dispatch_helpers.py`, `test_guardrail_sidecar_prune.py` and `test_local_tool_batches.py` and some more.
//! `test-kit/tools_rounds_oracle.py` asked the real functions of Hermes.

use std::{
    collections::{BTreeSet, HashMap},
    error::Error,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_tools::{
    BatchPlanPolicy, BatchSegmentKind, IncomingToolCall, ThreatScan, ToolOutput,
    batch::{
        NEVER_PARALLEL_TOOLS, PARALLEL_SAFE_BRIDGE_LOOKUPS, PARALLEL_SAFE_TOOLS,
        canonical_scope_path, detect_upstream_elision, extract_parallel_scope_paths, paths_overlap,
    },
    is_destructive_command, is_untrusted_tool, plan_tool_batch_segments, prune_native_tool_blocks,
    pruned_arguments_block, replace_native_tool_blocks, should_parallelize_tool_batch,
    sync_native_tool_ids, tool_output_risk, wrap_tool_result_output,
};
use pretty_assertions::assert_eq;
use serde_json::{Map, Value, json};

mod hermes;
#[path = "hermes/words.rs"]
mod words;

use hermes::{Outcome, list, matches_hermes, text};
use words::{filled, shortened};

const BATCHES: &str = include_str!("hermes/batch_planning.json");

fn call(call: &Value) -> Result<IncomingToolCall, Box<dyn Error>> {
    let mut made = IncomingToolCall::new(
        text(call, "id")?,
        text(call, "name")?,
        text(call, "arguments")?,
    );
    made.call_id = call["call_id"].as_str().map(str::to_owned);
    Ok(made)
}

fn calls(of: &[Value]) -> Result<Vec<IncomingToolCall>, Box<dyn Error>> {
    of.iter().map(call).collect()
}

/// The words that Hermes itself fills in: the marks of its context compressor.
fn with_marks(value: &Value) -> Result<Value, Box<dyn Error>> {
    let file: Value = serde_json::from_str(BATCHES)?;
    let marks = file["tables"]["words"].as_object().ok_or("no words")?;
    let marks = marks
        .iter()
        .filter_map(|(word, mark)| Some((word.as_str(), mark.as_str()?)));
    filled(value, &marks.collect::<Vec<_>>())
}

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

/// What a case says about its tools.
struct Tools<'a>(&'a Value);

impl Tools<'_> {
    fn has(&self, key: &str, tool: &str) -> bool {
        list(self.0, key).contains(&json!(tool))
    }
}

impl BatchPlanPolicy for Tools<'_> {
    fn requires_extended_deadline(&self, tool: &str) -> bool {
        self.has("slow", tool)
    }

    fn is_mcp_parallel_safe(&self, tool: &str) -> bool {
        self.has("mcp_parallel", tool)
    }

    fn is_context_engine_tool(&self, tool: &str) -> bool {
        self.has("engine", tool)
    }
}

/// Hermes: `_plan_tool_batch_segments` and `_should_parallelize_tool_batch`.
#[test]
fn a_batch_is_split_at_its_barriers_and_at_its_writes() -> Outcome {
    matches_hermes(BATCHES, "plan", |case| {
        let calls = calls(list(case, "calls"))?;
        let cwd = Some(Path::new("/hermes-batch"));
        let segments = plan_tool_batch_segments(&calls, cwd, &Tools(case)).into_iter();
        let segments = segments.map(|segment| {
            let ids: Vec<String> = segment.calls.into_iter().map(|call| call.id).collect();
            match segment.kind {
                BatchSegmentKind::Parallel => json!(["parallel", ids]),
                BatchSegmentKind::Sequential => json!(["sequential", ids]),
            }
        });
        Ok(json!({
            "segments": segments.collect::<Vec<_>>(),
            "parallel": should_parallelize_tool_batch(&calls, cwd, &Tools(case)),
        }))
    })
}

/// `in_folder` of the oracle: asks with the files of the case, and gives the paths with a word for each folder.
fn in_folder(
    case: &Value,
    ask: impl Fn(&Value, Option<&Path>) -> Result<Vec<PathBuf>, Box<dyn Error>>,
) -> Result<Value, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let root = folder.path().canonicalize()?;
    for name in list(case, "folders").iter().filter_map(Value::as_str) {
        fs::create_dir_all(root.join(name))?;
    }
    for name in list(case, "files").iter().filter_map(Value::as_str) {
        fs::write(root.join(name), "")?;
    }
    let mut words = vec![
        ("%root;", root),
        ("%cwd;", std::env::current_dir()?.canonicalize()?),
    ];
    let folders = words
        .iter()
        .map(|(word, path)| Some((*word, path.to_str()?)));
    let folders: Vec<_> = folders.collect::<Option<_>>().ok_or("a path is no text")?;
    for (name, target) in case["links"].as_object().into_iter().flatten() {
        let target = filled(target, &folders)?;
        symlink(
            target.as_str().ok_or("no target")?,
            folder.path().join(name),
        )?;
    }
    let asked = filled(case, &folders)?;
    let paths = ask(&asked, asked["cwd"].as_str().map(Path::new))?;
    if case.to_string().contains('~') {
        let home = std::env::home_dir().ok_or("no home folder")?;
        words.push(("%home;", home.canonicalize()?));
    }
    let with_word = |path: PathBuf| {
        let inside = words
            .iter()
            .find_map(|(word, folder)| Some((word, path.strip_prefix(folder).ok()?)));
        match inside {
            Some((word, rest)) if rest.as_os_str().is_empty() => (*word).to_owned(),
            Some((word, rest)) => format!("{word}/{}", rest.display()),
            None => path.display().to_string(),
        }
    };
    Ok(paths.into_iter().map(with_word).collect())
}

/// Hermes: `_canonical_path`.
#[test]
fn a_path_leads_to_one_place_through_dots_and_links() -> Outcome {
    matches_hermes(BATCHES, "canonical_path", |case| {
        in_folder(case, |case, cwd| {
            Ok(vec![canonical_scope_path(text(case, "path")?, cwd)])
        })
    })
}

/// Hermes: `_extract_parallel_scope_paths`, with `patch_shape` and `_extract_file_mutation_targets`.
#[test]
fn a_call_reserves_each_file_that_it_reads_or_changes() -> Outcome {
    matches_hermes(BATCHES, "scope_paths", |case| {
        in_folder(case, |case, cwd| {
            let args = case["args"].as_object().ok_or("no arguments")?;
            Ok(extract_parallel_scope_paths(text(case, "tool")?, args, cwd))
        })
    })
}

/// Hermes: `_paths_overlap`.
#[test]
fn a_folder_overlaps_what_is_in_it() -> Outcome {
    matches_hermes(BATCHES, "paths_overlap", |case| {
        let (left, right) = (text(case, "left")?, text(case, "right")?);
        Ok(json!(paths_overlap(Path::new(left), Path::new(right))))
    })
}

/// Hermes: `_NEVER_PARALLEL_TOOLS`, `_PARALLEL_SAFE_TOOLS` and `_PARALLEL_SAFE_BRIDGE_LOOKUPS`.
#[test]
fn the_plan_knows_the_same_tools() -> Outcome {
    let file: Value = serde_json::from_str(BATCHES)?;
    for (table, names) in [
        ("never_parallel_tools", NEVER_PARALLEL_TOOLS.as_slice()),
        ("parallel_safe_tools", &PARALLEL_SAFE_TOOLS),
        (
            "parallel_safe_bridge_lookups",
            &PARALLEL_SAFE_BRIDGE_LOOKUPS,
        ),
    ] {
        let sorted: BTreeSet<&str> = names.iter().copied().collect();
        assert_eq!(json!(sorted), file["tables"][table], "{table}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// What a call and its result say
// ---------------------------------------------------------------------------

/// Hermes: `_is_destructive_command`.
#[test]
fn a_command_that_can_remove_a_file_is_known() -> Outcome {
    matches_hermes(BATCHES, "is_destructive_command", |case| {
        Ok(json!(is_destructive_command(text(case, "command")?)))
    })
}

/// Hermes: `_pruned_arguments_block`, with the marks that the context compressor of Hermes makes.
#[test]
fn a_copied_mark_of_the_context_compressor_stops_a_call_that_changes_something() -> Outcome {
    matches_hermes(BATCHES, "pruned_arguments_block", |case| {
        let args = with_marks(&case["args"])?;
        Ok(json!(pruned_arguments_block(text(case, "tool")?, &args)))
    })
}

/// Hermes: `_is_untrusted_tool`.
#[test]
fn the_tools_that_read_foreign_texts_are_known() -> Outcome {
    matches_hermes(BATCHES, "is_untrusted_tool", |case| {
        Ok(json!(is_untrusted_tool(text(case, "tool")?)))
    })
}

/// Hermes: `_detect_upstream_elision`.
#[test]
fn a_long_result_says_when_its_server_left_something_out() -> Outcome {
    matches_hermes(BATCHES, "detect_upstream_elision", |case| {
        let content = filled(&case["content"], &[])?;
        let content = content.as_str().ok_or("no content")?;
        Ok(json!(detect_upstream_elision(content)))
    })
}

/// Hermes: the `content` and `_tool_output_risk` of `make_tool_result_message`.
///
/// The scanner is a part of another package. Here it answers what the one of Hermes answered, and the test compares
/// which texts it got.
#[test]
fn a_foreign_text_is_marked_and_scanned_before() -> Outcome {
    matches_hermes(BATCHES, "tool_message", |case| {
        let (tool, source) = (text(case, "tool")?, case["source"].as_str());
        let content = filled(&case["content"], &[])?;
        let answers = filled(&case["expected"]["scanned"], &[])?;
        let scanned = Arc::new(Mutex::new(Vec::new()));
        let scan: ThreatScan = {
            let scanned = Arc::clone(&scanned);
            Arc::new(move |text| {
                let findings = answers
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|answer| answer[0] == text)
                    .map_or(json!([]), |answer| answer[1].clone());
                let mut scanned = scanned.lock().unwrap_or_else(PoisonError::into_inner);
                scanned.push(json!([text, findings]));
                serde_json::from_value(findings).unwrap_or_default()
            })
        };
        let output = match content.as_str() {
            Some(text) => ToolOutput::from(text),
            None => ToolOutput::Multimodal {
                content: content.as_array().ok_or("no parts")?.clone(),
                text_summary: String::new(),
            },
        };
        let risk = tool_output_risk(tool, &output, source, &scan);
        let wrapped = wrap_tool_result_output(tool, output, source).to_content_value();
        shortened(&json!({
            "content": wrapped,
            "scanned": *scanned.lock().unwrap_or_else(PoisonError::into_inner),
            "risk": risk,
        }))
    })
}

/// A model without pictures gets the summary in the place of the parts. Hermes chooses before `make_tool_result_message`,
/// so there the summary is a result of its own.
#[test]
fn the_summary_beside_a_picture_is_marked_like_a_text() -> Outcome {
    let file: Value = serde_json::from_str(BATCHES)?;
    let mut summaries = 0;
    for case in list(&file, "tool_message") {
        let content = filled(&case["content"], &[])?;
        let Some(summary) = content.as_str() else {
            continue;
        };
        let output = ToolOutput::Multimodal {
            content: Vec::new(),
            text_summary: summary.to_owned(),
        };
        let wrapped = wrap_tool_result_output(text(case, "tool")?, output, case["source"].as_str());
        let expected = hermes::brand_oracle::apply_json(filled(&case["expected"]["content"], &[])?);
        assert_eq!(wrapped.to_wire_value()["text_summary"], expected);
        summaries += 1;
    }
    assert!(summaries > 0, "no case has a text");
    Ok(())
}

// ---------------------------------------------------------------------------
// The blocks of Anthropic and Bedrock
// ---------------------------------------------------------------------------

fn native_blocks(
    case: &Value,
    change: impl Fn(&mut Map<String, Value>) -> Outcome,
) -> Result<Value, Box<dyn Error>> {
    let mut data = case["provider_data"].as_object().ok_or("no data")?.clone();
    change(&mut data)?;
    Ok(Value::Object(data))
}

/// Hermes: `prune_native_tool_blocks`.
#[test]
fn the_native_block_of_a_dropped_call_goes_too() -> Outcome {
    matches_hermes(BATCHES, "prune_native_tool_blocks", |case| {
        native_blocks(case, |data| {
            let (emitted, kept) = (calls(list(case, "emitted"))?, calls(list(case, "kept"))?);
            prune_native_tool_blocks(data, &emitted, &kept);
            Ok(())
        })
    })
}

/// Hermes: `sync_native_tool_ids`.
#[test]
fn a_native_block_gets_the_new_id_of_its_call() -> Outcome {
    matches_hermes(BATCHES, "sync_native_tool_ids", |case| {
        native_blocks(case, |data| {
            let original: Vec<String> = serde_json::from_value(case["original"].clone())?;
            sync_native_tool_ids(data, &original, &calls(list(case, "calls"))?);
            Ok(())
        })
    })
}

/// Hermes: `replace_native_tool_blocks`.
#[test]
fn a_native_block_gives_its_place_to_the_calls_in_it() -> Outcome {
    matches_hermes(BATCHES, "replace_native_tool_blocks", |case| {
        native_blocks(case, |data| {
            let replacements = case["replacements"].as_object().ok_or("no calls")?;
            let replacements = replacements
                .iter()
                .map(|(id, of)| Ok((id.clone(), calls(of.as_array().ok_or("no list")?)?)));
            let replacements: Result<HashMap<_, _>, Box<dyn Error>> = replacements.collect();
            replace_native_tool_blocks(data, &replacements?);
            Ok(())
        })
    })
}
