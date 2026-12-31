//! The functions that only read texts, against Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! `test-kit/terminal_oracle.py` wrote the answers in `tests/hermes/texts.json` with the real functions of Hermes. The
//! task asks for the exact behavior of Hermes, and most cases are the ones of its own tests.

#[path = "../tests/hermes/mod.rs"]
mod hermes;

use std::collections::BTreeSet;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ferrmes_approval::detection::shell_heredoc::strip_inert_heredoc_bodies;
use ferrmes_redact::KnownSecrets;
use ferrmes_yaml::{Yaml, safe_load};
use serde_json::{Map, Value, json};

use crate::capture::{Capture, CaptureSettings};
use crate::env_policy::{NamedKeys, is_always_hidden, is_internal_secret, is_provider_key};
use crate::evidence::{self, Project, Run, classify};
use crate::questions::{Questions, Size};
use crate::script::{CommandScript, Dump, Markers, command_script, first_script, quote_cd_target};
use crate::sudo::Form;
use crate::{EnvMap, Host, TerminalTool, askpass, errors, guidance, hints, home, script, sudo};
use hermes::{Outcome, list, text};

const TEXTS: &str = include_str!("../tests/hermes/texts.json");

type Answer = Result<Value, Box<dyn Error>>;

fn matches_hermes(list: &str, answer: impl Fn(&Value) -> Answer) -> Outcome {
    hermes::matches_hermes(TEXTS, list, answer)
}

/// The cases of a function that reads one command.
fn reads_command<T: Into<Value>>(list: &str, answer: impl Fn(&str) -> T) -> Outcome {
    matches_hermes(list, |case| Ok(answer(text(case, "command")?).into()))
}

fn code(case: &Value) -> Result<i32, Box<dyn Error>> {
    Ok(i32::try_from(
        case["exit_code"].as_i64().ok_or("no exit code")?,
    )?)
}

fn names(case: &Value, key: &str) -> BTreeSet<String> {
    let names = list(case, key).iter();
    names.filter_map(Value::as_str).map(str::to_owned).collect()
}

#[test]
fn names_of_folders() -> Outcome {
    matches_hermes("validate_workdir", |case| {
        Ok(guidance::workdir_refusal(text(case, "workdir")?).into())
    })?;
    matches_hermes("quote_cwd_for_cd", |case| {
        Ok(quote_cd_target(text(case, "cwd")?).into())
    })
}

#[test]
fn commands_that_belong_in_the_background() -> Outcome {
    reads_command("command_requires_pipe_stdin", guidance::needs_pipe)?;
    reads_command(
        "foreground_background_guidance",
        guidance::foreground_advice,
    )?;
    reads_command("trailing_amp_background_command", |command| {
        guidance::without_last_sign(command)
    })?;
    reads_command("strip_inert_heredoc_bodies", |command| {
        strip_inert_heredoc_bodies(command, true)
    })
}

#[test]
fn notes_about_a_failure() -> Outcome {
    matches_hermes("interpret_exit_code", |case| {
        Ok(hints::meaning_of_exit(text(case, "command")?, code(case)?).into())
    })?;
    matches_hermes("annotate_masked_success", |case| {
        Ok(hints::hidden_failure(text(case, "command")?, text(case, "output")?).into())
    })?;
    matches_hermes("annotate_failure", |case| {
        Ok(hints::next_step(code(case)?, text(case, "output")?).into())
    })
}

#[test]
fn escape_sequences() -> Outcome {
    matches_hermes("strip_ansi", |case| {
        Ok(hints::strip_ansi(text(case, "text")?).into())
    })
}

#[test]
fn commands_with_sudo() -> Outcome {
    matches_hermes("rewrite_real_sudo_invocations", |case| {
        let form = if case["askpass"] == true {
            Form::Askpass
        } else {
            Form::Input
        };
        let (command, count) = sudo::rewrite(text(case, "command")?, form);
        Ok(json!([command, count]))
    })?;
    matches_hermes("sudo_wrong_password_failure", |case| {
        Ok(sudo::refuses_password(text(case, "output")?).into())
    })?;
    reads_command("has_own_stdin_or_askpass", askpass::has_own_input)?;
    reads_command("sudo_command_words", askpass::sudo_words)?;
    reads_command("has_background_sudo", askpass::has_background_sudo)?;
    matches_hermes("build_prologue", |case| {
        let count = usize::try_from(case["count"].as_u64().ok_or("no count")?)?;
        let words: Vec<String> = serde_json::from_value(case["words"].clone())?;
        let prologue = askpass::prologue(count, case["background"] == true, &words);
        let seconds = case["timeout"].as_f64().ok_or("no timeout")?;
        Ok(askpass::fill_time_limit(&prologue, seconds).into())
    })
}

#[test]
fn background_sign_after_a_list() -> Outcome {
    reads_command(
        "rewrite_compound_background",
        sudo::rewrite_compound_background,
    )
}

#[test]
fn scripts_for_the_shell() -> Outcome {
    let markers = Markers::new("chat");
    matches_hermes("wrap_command_script", |case| {
        let is_on = |key: &str| case[key] == true;
        Ok(command_script(&CommandScript {
            command: text(case, "command")?,
            cwd: text(case, "cwd")?,
            markers: &markers,
            dump: Dump {
                snapshot: text(case, "snapshot")?,
                excluded: &names(case, "excluded"),
                secret_names: &names(case, "secret_names"),
                generation: "generation",
            },
            has_snapshot: is_on("has_snapshot"),
            keeps_exports: is_on("keeps_exports"),
            falls_back: is_on("falls_back"),
        })
        .into())
    })?;
    matches_hermes("snapshot_bootstrap_script", |case| {
        let dump = Dump {
            snapshot: text(case, "snapshot")?,
            excluded: &names(case, "excluded"),
            secret_names: &names(case, "secret_names"),
            generation: "generation",
        };
        Ok(first_script(text(case, "cwd")?, &markers, &dump).into())
    })?;
    matches_hermes("split_cwd_marker", |case| {
        let found = script::split_marker(text(case, "output")?, text(case, "marker")?);
        Ok(found.map(|(value, rest)| json!([value, rest])).into())
    })
}

#[test]
fn output_that_comes_in_pieces() -> Outcome {
    let strings = |value: &Value| serde_json::from_value::<Vec<String>>(value.clone());
    matches_hermes("bounded_output", |case| {
        let folder = tempfile::tempdir()?;
        let secrets = KnownSecrets::new();
        for value in strings(&case["secrets"])? {
            secrets.add_vault_value(&value);
        }
        let number = |key: &str| {
            Ok::<_, Box<dyn Error>>(usize::try_from(case[key].as_u64().ok_or("no number")?)?)
        };
        let trailing = strings(&case["trailing"])?;
        let mut capture = Capture::new(CaptureSettings {
            max_chars: number("max_chars")?,
            spill: Some(folder.path().join("output/out-1.log")),
            leading: Some(text(case, "leading")?).filter(|mark| !mark.is_empty()),
            trailing: trailing.iter().map(String::as_str).collect(),
            watch: sudo::watch(),
            secrets: Arc::new(secrets),
        });
        let parts: Vec<(String, usize)> = serde_json::from_value(case["text"].clone())?;
        let parts = parts.iter().map(|(part, times)| part.repeat(*times));
        let whole: Vec<char> = parts.collect::<String>().chars().collect();
        for piece in whole.chunks(number("piece")?) {
            capture.push(&piece.iter().collect::<String>());
        }
        let output = capture.render(text(case, "suffix")?);
        let kept = capture.finish();
        let file = kept.file.map(|(path, _)| std::fs::read_to_string(path));
        let file = file.transpose()?.map(|text| {
            let letters: Vec<char> = text.chars().collect();
            if letters.len() < 400 {
                return json!(text);
            }
            json!([
                letters.len(),
                letters[letters.len() - 80..].iter().collect::<String>()
            ])
        });
        Ok(json!({
            "output": output, "total": capture.total_chars(), "leading": kept.leading, "marked": kept.marked,
            "seen": kept.seen, "file": file,
        }))
    })
}

#[test]
fn questions_of_a_program_to_its_terminal() -> Outcome {
    // Each letter up to U+00FF stands for one byte.
    let shown = |bytes: &[u8]| Value::String(bytes.iter().copied().map(char::from).collect());
    matches_hermes("pty_queries", |case| {
        let number = |key: &str| Ok::<_, Box<dyn Error>>(case[key].as_u64().ok_or("no size")?);
        let mut questions = Questions::new(Size {
            rows: u16::try_from(number("rows")?)?,
            columns: u16::try_from(number("columns")?)?,
        });
        let (mut output, mut reply) = (Vec::new(), Vec::new());
        for chunk in list(case, "chunks").iter().filter_map(Value::as_str) {
            let bytes: Result<Vec<u8>, _> = chunk.chars().map(u8::try_from).collect();
            let answered = questions.answer(&bytes?);
            output.push(shown(&answered.output));
            reply.push(shown(&answered.reply));
        }
        Ok(json!({"output": output, "reply": reply, "rest": shown(&questions.finish())}))
    })
}

#[test]
fn names_of_keys() -> Outcome {
    matches_hermes("key_names", |case| {
        let variable = |name: &str| case["env"][name].as_str().map(str::to_owned);
        let config = safe_load(text(case, "config")?)?;
        let from_config = NamedKeys::from_config(&config, variable);
        let names = list(case, "names").iter().filter_map(Value::as_str);
        let answers = names.map(|name| {
            let answer = json!([
                is_internal_secret(name),
                is_always_hidden(name),
                is_provider_key(name, &from_config)
            ]);
            (name.to_owned(), answer)
        });
        Ok(answers.collect::<Map<_, _>>().into())
    })
}

/// The answer in a new folder with the folders of the case. The host has the environment of the case.
fn in_new_folder(case: &Value, answer: impl Fn(&Value, Host) -> Answer) -> Answer {
    let folder = tempfile::tempdir()?;
    let root = folder.path().canonicalize()?.to_string_lossy().into_owned();
    let account = home::account_home().ok_or("no home")?;
    let account = account.to_string_lossy();
    let case = case.to_string().replace("<root>", &root);
    let case: Value = serde_json::from_str(&case)?;
    for name in list(&case, "dirs").iter().filter_map(Value::as_str) {
        fs::create_dir_all(folder.path().join(name))?;
    }
    for (name, content) in case["files"].as_object().into_iter().flatten() {
        let content = match content {
            Value::String(text) => text.clone(),
            large => {
                let (text, times): (String, usize) = serde_json::from_value(large.clone())?;
                text.repeat(times)
            }
        };
        fs::write(folder.path().join(name), content)?;
    }
    let mut host = Host::new(
        variables(&case, "env"),
        PathBuf::from("/nowhere"),
        Yaml::Null,
    );
    host.is_container = case["container"] == true;
    let answer = answer(&case, host)?.to_string();
    let answer = answer
        .replace(&root, "<root>")
        .replace(&*account, "<account>");
    Ok(serde_json::from_str(&answer)?)
}

fn variables(case: &Value, key: &str) -> EnvMap {
    let pairs = case[key].as_object().into_iter().flatten();
    pairs
        .filter_map(|(name, value)| Some((name.into(), value.as_str()?.into())))
        .collect()
}

#[test]
fn home_and_temporary_folder_of_a_command() -> Outcome {
    matches_hermes("apply_subprocess_home_env", |case| {
        in_new_folder(case, |case, host| {
            let mut env = host.env.clone();
            env.extend(variables(case, "child"));
            home::apply_home(&host, &mut env);
            let names = [
                "HOME",
                "HERMES_REAL_HOME",
                "TMPDIR",
                "TMP",
                "TEMP",
                "HERMES_SCRATCH_DIR",
            ];
            let value = |name| {
                env.get(OsStr::new(name))
                    .map(|value| value.to_string_lossy())
            };
            Ok(names
                .map(|name| (name.to_owned(), json!(value(name))))
                .into_iter()
                .collect::<Map<_, _>>()
                .into())
        })
    })?;
    matches_hermes("path_home", |case| {
        in_new_folder(case, |_, host| {
            Ok(match home::user_folder(&host) {
                Ok(folder) => folder.to_string_lossy().into(),
                Err(error) => format!("{}: {error}", errors::class_of(&error)).into(),
            })
        })
    })
}

/// The model reads whether its command was a check of the project, and whether it passed (`tests/agent/
/// test_verification_evidence.py` of Hermes).
#[test]
fn checks_of_a_project() -> Outcome {
    matches_hermes("classify_verification_command", |case| {
        in_new_folder(case, |case, host| {
            let cwd = text(case, "cwd")?;
            let project = Project::around(cwd, &host);
            let proof = |run: &Value| -> Answer {
                let (command, code, pipeline): (String, i32, Option<Vec<i64>>) =
                    serde_json::from_value(run.clone())?;
                let run = Run {
                    command: &command,
                    cwd,
                    code,
                    pipeline: pipeline.as_deref(),
                };
                let check = project
                    .as_ref()
                    .and_then(|project| classify(&run, project, &host));
                Ok(json!(check.map(|check| [
                    check.status().to_owned(),
                    check.kind.to_owned(),
                    check.scope().to_owned(),
                    check.command,
                ])))
            };
            let proofs: Result<Vec<_>, _> = list(case, "runs").iter().map(proof).collect();
            let project = project.as_ref();
            Ok(json!({
                "project": project.map(|project| json!([project.root, project.checks])),
                "proofs": proofs?,
            }))
        })
    })
}

/// Only a chat with the question at the end of a turn keeps what its commands prove (`tests/agent/
/// test_verification_stop.py` of Hermes).
#[test]
fn question_at_the_end_of_a_turn() -> Outcome {
    matches_hermes("verify_on_stop_enabled", |case| {
        let config = safe_load(text(case, "config")?)?;
        let mut host = Host::new(variables(case, "env"), PathBuf::from("/nowhere"), config);
        // A chat of a gateway sets both, and a name without a value is empty.
        if let Some(session) = case["session"].as_object() {
            host.session_env = ["platform", "source"]
                .map(|name| {
                    let value = session.get(name).and_then(Value::as_str);
                    let variable = format!("HERMES_SESSION_{}", name.to_uppercase());
                    (variable, Some(value.unwrap_or_default().to_owned()))
                })
                .into();
        }
        Ok(evidence::is_on(&host).into())
    })
}

#[test]
fn entry_in_the_registry() -> Outcome {
    let host = Host::new(EnvMap::new(), PathBuf::from("/nowhere"), Yaml::Null);
    let entry = Arc::new(TerminalTool::new(move |_| host.clone())).registration();
    let floor = entry.deadline_floor.as_ref().ok_or("no deadline")?;
    let compat_args: BTreeSet<_> = entry.compat_args.iter().collect();
    matches_hermes("registration", |case| {
        let floors: Vec<_> = list(case, "args").iter().map(|args| floor(args)).collect();
        Ok(json!({
            "schema": entry.schema,
            "toolset": entry.toolset,
            "emoji": entry.emoji,
            "max_result_size_chars": entry.max_result_size_chars,
            "compat_args": compat_args,
            "deadline_floors": floors,
        }))
    })
}
