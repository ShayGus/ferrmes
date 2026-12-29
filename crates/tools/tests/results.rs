//! Results of tools against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`): the budgets, the shorter forms of
//! long results, what counts as a failure, the texts of errors, and the code for a browser as a person sees it.
//!
//! `test-kit/tools_calls_oracle.py` wrote the answers in `hermes/results_and_limits.json` and `hermes/browser_input.json`
//! with the real functions of Hermes.

mod hermes;
mod logged;

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::Path,
    sync::Arc,
};

use ferrmes_redact::{KnownSecrets, Sureness};
use ferrmes_tools::{
    BudgetConfig, SyncToolHandler, ToolContext, ToolOutput, ToolOutputLimits, ToolRegistration,
    ToolRegistry, TurnToolResult, bound_error_text, bound_json_error_result,
    budget_for_context_window, build_persisted_message, detect_tool_failure, enforce_turn_budget,
    expired_archive_fields, extract_persisted_path, file_mutation_result_landed, generate_preview,
    has_failure_marker, head_tail_split, hide_known_secrets, is_guardrail_refusal, is_rate_limited,
    mask_typed_browser_text, maybe_persist_tool_result, pageable_archive_text,
    redact_tool_args_for_display,
    registry::{MAX_TOOL_ERROR_CHARS, tool_error_with_extra},
    results::{
        CHARS_PER_TOKEN, DEFAULT_MCP_RESULT_SIZE_CHARS, DEFAULT_PREVIEW_SIZE_CHARS,
        DEFAULT_RESULT_SIZE_CHARS, DEFAULT_TURN_BUDGET_CHARS, FILE_MUTATING_TOOL_NAMES,
        GUARDRAIL_REFUSAL_KEY, HEAD_RATIO, MCP_TOOL_PREFIX, PERSISTED_OUTPUT_CLOSING_TAG,
        PERSISTED_OUTPUT_TAG, PINNED_INFINITE_TOOLS, classify_tool_failure, pageable_text,
    },
    safe_result_filename, sanitize_tool_error, shape_failure_error, spill_tool_output,
    spillover::{Archives, archives_in},
    truncate_head_tail, truncation_notice,
};
use hermes::{Outcome, list, matches_hermes, text};
use logged::logged;
use serde_json::{Map, Value, json};
use tracing::Level;

const RESULTS: &str = include_str!("hermes/results_and_limits.json");
const BROWSER_INPUT: &str = include_str!("hermes/browser_input.json");

/// A long text is a list of texts and of pairs `[text, times]`.
fn long_text(given: &Value) -> Result<String, Box<dyn Error>> {
    let Some(parts) = given.as_array() else {
        return Ok(given.as_str().ok_or("no text")?.to_owned());
    };
    let whole = parts.iter().map(|part| match part {
        Value::String(text) => Some(text.clone()),
        pair => Some(pair[0].as_str()?.repeat(pair[1].as_u64()?.try_into().ok()?)),
    });
    Ok(whole.collect::<Option<String>>().ok_or("no text")?)
}

fn size(value: &Value) -> Result<usize, Box<dyn Error>> {
    Ok(usize::try_from(value.as_u64().ok_or("no number")?)?)
}

fn number_or_none(value: &Value) -> Result<Option<usize>, Box<dyn Error>> {
    (!value.is_null()).then(|| size(value)).transpose()
}

fn config(case: &Value) -> Result<BudgetConfig, Box<dyn Error>> {
    let given = &case["config"];
    let usual = BudgetConfig::default();
    let or = |name: &str, usual| number_or_none(&given[name]).map(|size| size.unwrap_or(usual));
    let overrides = given["tool_overrides"].as_object().into_iter().flatten();
    Ok(BudgetConfig {
        default_result_size: or("default_result_size", usual.default_result_size)?,
        turn_budget: or("turn_budget", usual.turn_budget)?,
        preview_size: or("preview_size", usual.preview_size)?,
        mcp_result_size: or("mcp_result_size", usual.mcp_result_size)?,
        tool_overrides: overrides
            .map(|(tool, value)| Ok((tool.clone(), size(value)?)))
            .collect::<Result<_, Box<dyn Error>>>()?,
    })
}

/// The tools of a case with the size that each of them allows for its result.
fn registry(case: &Value) -> Result<ToolRegistry, Box<dyn Error>> {
    let registry = ToolRegistry::new();
    for (name, size) in case["registered"].as_object().into_iter().flatten() {
        let handler = SyncToolHandler::new(|_, _| Ok(ToolOutput::Text(String::new())));
        let schema = json!({"description": name});
        let mut tool = ToolRegistration::new(&**name, "tests", schema, Arc::new(handler));
        tool.max_result_size_chars = if size == "inf" {
            Some(f64::INFINITY)
        } else {
            size.as_f64()
        };
        assert!(registry.register(tool, false)?);
    }
    Ok(registry)
}

fn secrets(case: &Value) -> KnownSecrets {
    let secrets = KnownSecrets::new();
    let sources = case["sources"].as_object().into_iter().flatten();
    let sources: Vec<_> = sources
        .filter_map(|(name, value)| Some((&**name, value.as_str()?)))
        .collect();
    secrets.publish("secret-sources", &sources, Sureness::Setting);
    for value in list(case, "vault") {
        secrets.add_vault_value(value.as_str().unwrap_or_default());
    }
    secrets
}

/// A list of parts is a result with an image, where a part can have a long text.
fn output(content: &Value, text_summary: String) -> Result<ToolOutput, Box<dyn Error>> {
    let is_part = |part: &Value| part.is_object() || part.is_number();
    let Some(parts) = content.as_array().filter(|parts| parts.iter().all(is_part)) else {
        return Ok(ToolOutput::Text(long_text(content)?));
    };
    let mut content = parts.clone();
    for part in &mut content {
        if let Some(text) = part.get_mut("text")
            && text.is_array()
        {
            *text = long_text(text)?.into();
        }
    }
    Ok(ToolOutput::Multimodal {
        content,
        text_summary,
    })
}

/// Runs in a new Hermes home. The answer also has the files and the log lines, with `HOME` for the path. The number of
/// saved characters counts the path too, so it changes to the one for `HOME`.
fn in_home(
    case: &Value,
    ask: impl FnOnce(&Archives) -> Result<Value, Box<dyn Error>>,
) -> Result<Value, Box<dyn Error>> {
    let home = tempfile::tempdir()?;
    if case["has_folder"] == false {
        fs::write(home.path().join("cache"), "")?;
    }
    let archives = Archives::new(home.path().to_owned());
    let (result, mut log) = logged(Level::INFO, || ask(&archives));
    let path = home.path().to_str().ok_or("the path is no text")?;
    for line in &mut log {
        if let Some((start, saved)) = line[2]
            .as_str()
            .filter(|line| line.contains("persisted a text part"))
            .and_then(|line| line.strip_suffix(" chars)")?.rsplit_once('('))
        {
            let saved: i64 = saved.parse()?;
            let saved = saved + i64::try_from(path.len())? - 4;
            line[2] = format!("{start}({saved} chars)").into();
        }
    }
    let answer = json!({"result": result?, "files": files(home.path())?, "log": log});
    Ok(serde_json::from_str(
        &answer.to_string().replace(path, "HOME"),
    )?)
}

fn files(home: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let mut files = BTreeMap::new();
    for folder in ["cache/pruned", "cache/spillover"] {
        for file in fs::read_dir(home.join(folder)).into_iter().flatten() {
            let file = file?;
            let name = format!("{folder}/{}", file.file_name().to_string_lossy());
            files.insert(name, fs::read_to_string(file.path())?);
        }
    }
    Ok(files)
}

/// The limits and names of `tools/results.py`, which other tests here do not reach with their small sizes.
#[test]
fn the_limits_are_the_ones_of_hermes() -> Outcome {
    let file: Value = serde_json::from_str(RESULTS)?;
    let tables = &file["tables"];
    let numbers = json!([
        CHARS_PER_TOKEN,
        DEFAULT_RESULT_SIZE_CHARS,
        DEFAULT_TURN_BUDGET_CHARS,
        DEFAULT_PREVIEW_SIZE_CHARS,
        DEFAULT_MCP_RESULT_SIZE_CHARS,
        MAX_TOOL_ERROR_CHARS,
        HEAD_RATIO,
    ]);
    assert_eq!(numbers, tables["numbers"]);
    let texts = json!([
        MCP_TOOL_PREFIX,
        PERSISTED_OUTPUT_TAG,
        PERSISTED_OUTPUT_CLOSING_TAG,
        GUARDRAIL_REFUSAL_KEY,
    ]);
    assert_eq!(texts, tables["texts"]);
    let mut writers = FILE_MUTATING_TOOL_NAMES;
    writers.sort_unstable();
    assert_eq!(json!(writers), tables["file_mutating_tools"]);
    let pinned = PINNED_INFINITE_TOOLS.map(|tool| (tool.to_owned(), json!("inf")));
    let pinned: Map<String, Value> = pinned.into_iter().collect();
    assert_eq!(Value::Object(pinned), tables["pinned_thresholds"]);
    Ok(())
}

/// `tests/tools/test_tool_result_storage.py::TestPerToolThresholds` and `tools/results.py::BudgetConfig`.
#[test]
fn a_tool_has_its_own_size_for_a_result() -> Outcome {
    matches_hermes(RESULTS, "resolve_threshold", |case| {
        let registry = registry(case)?;
        let size = config(case)?.resolve_threshold(text(case, "tool")?, Some(&registry));
        if size.is_infinite() {
            return Ok(json!("inf"));
        }
        Ok(serde_json::from_str(&size.to_string())?)
    })
}

/// `tools/results.py::budget_for_context_window`: a small model gets smaller results.
#[test]
fn the_budget_follows_the_window_of_the_model() -> Outcome {
    matches_hermes(RESULTS, "budget_for_context_window", |case| {
        let budget = budget_for_context_window(
            number_or_none(&case["context_length"])?,
            number_or_none(&case["mcp_result_size"])?,
        );
        assert!(budget.tool_overrides.is_empty());
        Ok(json!([
            budget.default_result_size,
            budget.turn_budget,
            budget.preview_size,
            budget.mcp_result_size,
        ]))
    })
}

/// `tests/tools/test_tool_output_limits.py`: a wrong setting leads to the usual limit, never to an error.
#[test]
fn the_config_sets_the_limits_of_the_output() -> Outcome {
    let list = |limits: ToolOutputLimits| {
        json!([limits.max_bytes, limits.max_lines, limits.max_line_length])
    };
    // JSON is YAML too, so both readers get the same text.
    matches_hermes(RESULTS, "output_limits", |case| {
        let config = ferrmes_yaml::safe_load(text(case, "config")?)?;
        Ok(list(ToolOutputLimits::from_yaml(&config)))
    })?;
    matches_hermes(RESULTS, "output_limits", |case| {
        let config = serde_json::from_str(text(case, "config")?)?;
        Ok(list(ToolOutputLimits::from_json(&config)))
    })
}

/// `tools/results.py::head_tail_split` and `truncation_notice`.
#[test]
fn a_cut_text_has_more_of_its_end() -> Outcome {
    matches_hermes(RESULTS, "head_tail_split", |case| {
        Ok(json!(head_tail_split(size(&case["budget"])?)))
    })?;
    matches_hermes(RESULTS, "truncation_notice", |case| {
        Ok(json!(truncation_notice(
            size(&case["omitted"])?,
            size(&case["total"])?,
            text(case, "label")?,
            text(case, "unit")?,
        )))
    })
}

/// `tests/tools/test_tool_output_truncate.py`: one cut and one note, and no part of a known key next to the cut.
#[test]
fn a_long_output_loses_its_middle() -> Outcome {
    matches_hermes(RESULTS, "truncate_head_tail", |case| {
        Ok(json!(truncate_head_tail(
            &long_text(&case["text"])?,
            size(&case["max_chars"])?,
            text(case, "label")?,
            &secrets(case),
        )))
    })
}

/// `tests/tools/test_tool_result_storage.py::TestGeneratePreview`.
#[test]
fn a_preview_ends_after_a_whole_line() -> Outcome {
    matches_hermes(RESULTS, "generate_preview", |case| {
        let whole = long_text(&case["text"])?;
        Ok(json!(generate_preview(&whole, size(&case["max_chars"])?)))
    })
}

/// `tests/tools/test_tool_result_storage.py::TestPageableText` and `test_unpageable_json_strings_still_verbatim`.
#[test]
fn the_text_in_a_json_result_gets_its_lines_back() -> Outcome {
    matches_hermes(RESULTS, "pageable_text", |case| {
        let page = pageable_text(&long_text(&case["content"])?);
        Ok(json!({
            "text": page.text,
            "lead": page.lead,
            "trail": page.trail,
            "command_output": page.command_output,
            "preview_lead": page.preview_lead,
        }))
    })
}

/// `tools/results.py::pageable_archive_text`: `read_file` reaches each letter of an archive.
#[test]
fn an_archive_with_long_lines_is_wrapped() -> Outcome {
    matches_hermes(RESULTS, "pageable_archive_text", |case| {
        Ok(json!(pageable_archive_text(
            &long_text(&case["raw"])?,
            text(case, "path")?,
            size(&case["max_line_length"])?,
        )))
    })
}

/// `tests/tools/test_tool_result_storage.py::TestSafeResultFilename`.
#[test]
fn the_id_of_a_call_cannot_leave_the_folder() -> Outcome {
    matches_hermes(RESULTS, "safe_result_filename", |case| {
        Ok(json!(safe_result_filename(
            text(case, "id")?,
            text(case, "ext")?
        )))
    })
}

/// `tests/tools/test_tool_result_storage.py::TestBuildPersistedMessage`.
#[test]
fn the_model_reads_where_the_whole_result_is() -> Outcome {
    matches_hermes(RESULTS, "build_persisted_message", |case| {
        Ok(json!(build_persisted_message(
            text(case, "preview")?,
            case["has_more"] == true,
            size(&case["original_size"])?,
            text(case, "file_path")?,
        )))
    })
}

/// `tools/results.py::extract_persisted_path` and `expired_archive_fields`, as in
/// `test_read_file_on_pruned_archive_says_expired`.
#[test]
fn the_path_of_an_archive_is_found_again() -> Outcome {
    matches_hermes(RESULTS, "extract_persisted_path", |case| {
        Ok(json!(extract_persisted_path(text(case, "content")?)))
    })?;
    matches_hermes(RESULTS, "expired_archive_fields", |case| {
        Ok(Value::Object(expired_archive_fields(text(case, "path")?)))
    })?;
    matches_hermes(RESULTS, "archive_refs_in_text", |case| {
        let found: BTreeSet<_> = archives_in(text(case, "text")?).collect();
        Ok(json!(found))
    })
}

/// `tools/results.py::_spillover_retention_hours`, as in `test_nonfinite_retention_falls_back_and_still_sweeps`: a file
/// stays as long as a chat, and always for a day.
#[test]
fn a_file_stays_as_long_as_a_chat() -> Outcome {
    matches_hermes(RESULTS, "spillover_retention_hours", |case| {
        let archives = Archives::new("/home/hermes".into());
        let archives = match case["config"].pointer("/sessions/retention_days") {
            None => archives,
            Some(Value::String(days)) => archives.with_retention_days(Some(days.parse()?)),
            Some(days) => archives.with_retention_days(days.as_f64()),
        };
        let seconds = archives.max_age().as_secs();
        assert_eq!(seconds % 3600, 0);
        Ok(json!(seconds / 3600))
    })
}

/// `TestMaybePersistToolResult`, `TestSpillover` and `TestMcpEnvelopeSpillover` of
/// `tests/tools/test_tool_result_storage.py`.
#[test]
fn a_long_result_goes_into_a_file() -> Outcome {
    matches_hermes(RESULTS, "maybe_persist_tool_result", |case| {
        in_home(case, |archives| {
            Ok(json!(maybe_persist_tool_result(
                &long_text(&case["content"])?,
                text(case, "tool")?,
                text(case, "id")?,
                archives,
                &config(case)?,
                Some(&registry(case)?),
                case["threshold"].as_f64(),
            )))
        })
    })
}

/// `tests/agent/test_multimodal_tool_result_spill.py` and `agent/tool_executor.py::_persist_multimodal_text_parts`.
#[test]
fn a_long_text_next_to_an_image_goes_into_a_file() -> Outcome {
    matches_hermes(RESULTS, "persist_multimodal_text_parts", |case| {
        in_home(case, |archives| {
            let given = output(&case["content"], long_text(&case["text_summary"])?)?;
            let short = spill_tool_output(
                &given,
                text(case, "tool")?,
                text(case, "id")?,
                archives,
                &config(case)?,
                None,
            );
            match short {
                ToolOutput::Multimodal {
                    content,
                    text_summary,
                } => Ok(json!([content, text_summary])),
                ToolOutput::Text(_) => Err("the image is gone".into()),
            }
        })
    })?;
    let home = tempfile::tempdir()?;
    let text = ToolOutput::Text("word ".repeat(30));
    let archives = Archives::new(home.path().to_owned());
    let small = BudgetConfig {
        default_result_size: 100,
        ..BudgetConfig::default()
    };
    let short = spill_tool_output(&text, "terminal", "tc_1", &archives, &small, None);
    let path = short.as_text().and_then(extract_persisted_path);
    assert_eq!(
        fs::read_to_string(path.ok_or("no path")?)?,
        "word ".repeat(30)
    );
    Ok(())
}

/// `tests/tools/test_tool_result_storage.py::TestEnforceTurnBudget` and `test_turn_budget_spill_unwraps_envelope`.
#[test]
fn the_longest_results_of_a_turn_go_into_files() -> Outcome {
    matches_hermes(RESULTS, "enforce_turn_budget", |case| {
        in_home(case, |archives| {
            let messages = list(case, "messages").iter();
            let mut results = messages
                .map(|message| {
                    Ok(TurnToolResult {
                        tool_call_id: message["tool_call_id"].as_str().unwrap_or("").to_owned(),
                        tool_name: text(message, "name")?.to_owned(),
                        output: output(&message["content"], String::new())?,
                    })
                })
                .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
            enforce_turn_budget(&mut results, archives, &config(case)?);
            Ok(results
                .iter()
                .map(|result| result.output.to_content_value())
                .collect())
        })
    })
}

/// `enforce_turn_budget` of Hermes reads messages, and a message has no summary beside its parts. Here the summary is
/// still there, and one that repeats the text would put it back into a later request.
#[test]
fn a_summary_that_repeats_a_long_text_gets_its_note_too() -> Outcome {
    let home = tempfile::tempdir()?;
    let page = "The page lists 12 rows.\n".repeat(200);
    let picture = json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}});
    let result = |id: &str, summary: &str| TurnToolResult {
        tool_call_id: id.to_owned(),
        tool_name: "browser_exec".to_owned(),
        output: ToolOutput::Multimodal {
            content: vec![json!({"type": "text", "text": page}), picture.clone()],
            text_summary: summary.to_owned(),
        },
    };
    let mut results = [
        result("call_1", &page),
        result("call_2", "a picture of the page"),
    ];
    let budget = BudgetConfig {
        turn_budget: 100,
        ..BudgetConfig::default()
    };

    enforce_turn_budget(
        &mut results,
        &Archives::new(home.path().to_owned()),
        &budget,
    );

    let [repeats, own] = results.map(|result| result.output);
    let ToolOutput::Multimodal { content, .. } = &repeats else {
        return Err("the picture is gone".into());
    };
    assert!(repeats.text_summary().starts_with(PERSISTED_OUTPUT_TAG));
    assert_eq!(content[0]["text"], repeats.text_summary());
    assert_eq!(own.text_summary(), "a picture of the page");
    Ok(())
}

/// `agent/tool_dispatch_helpers.py::_redact_secret_source_content`: only the keys from a password manager.
#[test]
fn a_result_loses_the_keys_of_a_password_manager() -> Outcome {
    matches_hermes(RESULTS, "redact_secret_source_content", |case| {
        let given = output(&case["content"], String::new())?;
        Ok(hide_known_secrets(given, &secrets(case)).to_content_value())
    })
}

/// `agent/display.py::redact_tool_args_for_display`.
#[test]
fn a_person_does_not_see_what_the_model_types_into_a_page() -> Outcome {
    let context = ToolContext::new("/work".into(), "/home/hermes".into());
    matches_hermes(RESULTS, "redact_tool_args_for_display", |case| {
        let args = case["args"].as_object().ok_or("no arguments")?;
        let shown = redact_tool_args_for_display(text(case, "tool")?, args, &context);
        Ok(Value::Object(shown))
    })
}

/// `tools/results.py::is_guardrail_refusal`.
#[test]
fn a_refused_repeated_call_is_known_by_its_field() -> Outcome {
    matches_hermes(RESULTS, "is_guardrail_refusal", |case| {
        Ok(json!(is_guardrail_refusal(text(case, "result")?)))
    })
}

/// `tools/results.py::has_failure_marker` and `shape_failure_error`.
#[test]
fn a_failure_is_known_by_its_words_or_its_shape() -> Outcome {
    matches_hermes(RESULTS, "has_failure_marker", |case| {
        Ok(json!(has_failure_marker(&long_text(&case["result"])?)))
    })?;
    matches_hermes(RESULTS, "shape_failure_error", |case| {
        let data = case["data"].as_object().ok_or("no object")?;
        Ok(json!(shape_failure_error(data)))
    })
}

/// `tools/results.py::is_rate_limited`.
#[test]
fn a_backend_that_wants_a_pause_is_known() -> Outcome {
    matches_hermes(RESULTS, "is_rate_limited", |case| {
        Ok(json!(is_rate_limited(&long_text(&case["result"])?)))
    })
}

/// `tests/tools/test_tool_result_classification.py::test_write_file_with_nested_lint_error_counts_as_landed`.
#[test]
fn a_written_file_is_no_failure() -> Outcome {
    matches_hermes(RESULTS, "file_mutation_result_landed", |case| {
        let (tool, result) = (text(case, "tool")?, text(case, "result")?);
        Ok(json!(file_mutation_result_landed(tool, result)))
    })
}

/// `agent/display.py::_detect_tool_failure`, with the end of the line on the screen.
#[test]
fn a_failure_ends_its_line_with_a_reason() -> Outcome {
    matches_hermes(RESULTS, "detect_tool_failure", |case| {
        let (tool, result) = (text(case, "tool")?, case["result"].as_str());
        let answer = classify_tool_failure(tool, result);
        if let Some(result) = result {
            let output = ToolOutput::Text(result.to_owned());
            assert_eq!(detect_tool_failure(tool, &output), answer);
        }
        Ok(json!(answer))
    })?;
    let image = ToolOutput::Multimodal {
        content: vec![json!({"type": "text", "text": "Error: in the picture"})],
        text_summary: "Error: in the picture".to_owned(),
    };
    assert_eq!(
        detect_tool_failure("browser_exec", &image),
        (false, String::new())
    );
    Ok(())
}

/// `tests/test_sanitize_tool_error.py`.
#[test]
fn an_error_has_no_tags_that_a_model_obeys() -> Outcome {
    matches_hermes(RESULTS, "sanitize_tool_error", |case| {
        Ok(json!(sanitize_tool_error(&long_text(&case["text"])?)))
    })
}

/// `tools/registry.py::tool_error`, `_bound_error_text` and `_bound_json_error_result`.
#[test]
fn an_error_is_never_too_long() -> Outcome {
    matches_hermes(RESULTS, "tool_error", |case| {
        let extra = case["extra"].as_object().ok_or("no object")?.clone();
        let message = long_text(&case["message"])?;
        Ok(json!(tool_error_with_extra(&message, extra)))
    })?;
    matches_hermes(RESULTS, "bound_error_text", |case| {
        Ok(json!(bound_error_text(&long_text(&case["text"])?)))
    })?;
    matches_hermes(RESULTS, "bound_json_error_result", |case| {
        Ok(json!(bound_json_error_result(&long_text(&case["result"])?)))
    })
}

/// `test_browser_exec_typed_password_never_reaches_display` and
/// `test_browser_exec_display_keeps_selectors_urls_and_untyped_strings` of `tests/agent/test_display.py`.
#[test]
fn a_person_does_not_see_what_code_types_into_a_page() -> Outcome {
    matches_hermes(BROWSER_INPUT, "mask_typed_browser_text", |case| {
        Ok(json!(mask_typed_browser_text(text(case, "code")?)))
    })
}

/// `cr-comment-quote-walk-fallback` of the same test. Python stops its walk at 1000 levels and hides each text. This
/// walk goes on, so the two show different texts, but never the password.
#[test]
fn long_code_does_not_show_a_password_either() {
    let styles: Vec<_> = (0..900).map(|index| format!("'.c{index}{{}}'")).collect();
    let styles = styles.join(" + ");
    let long_text = "x".repeat(1024 * 1024);
    for before in [
        format!("# don't echo the password\rcss = {styles}"),
        format!("css = {}1{}", "(".repeat(5000), ")".repeat(5000)),
        format!("css = '{long_text}'"),
    ] {
        let code = format!("{before}\rfill_input('#password', 'Hunter2Correct!')\r");
        let shown = mask_typed_browser_text(&code);
        assert!(!shown.contains("Hunter2Correct!"));
        assert!(shown.ends_with(", '***')\r"));
    }
}
