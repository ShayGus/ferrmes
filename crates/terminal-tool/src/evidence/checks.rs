//! Which check of the project a command ran.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::home::temporary_folder;
use crate::host::Host;
use crate::paths::{real, tidy};
use crate::text::{Pattern, Quotes, python_strip};

use super::Run;
use super::project::Project;
use super::segments::{Segment, code_of, split};

/// The model gives a script of its own one of these names when the project has no checks.
const OWN_SCRIPTS: [&str; 2] = ["hermes-verify-", "hermes-ad-hoc-"];
const SOURCE_ENDS: [&str; 8] = [".py", ".js", ".jsx", ".ts", ".tsx", ".rs", ".go", ".java"];
const TEST_STARTS: [&str; 4] = ["test_", "tests", "spec", "__tests__"];
/// The first group with a word in the command names its kind.
const KINDS: [(&[&str], &str); 4] = [
    (&["lint", "eslint", "ruff"], "lint"),
    (&["typecheck", "tsc", "mypy", "pyright", "ty"], "typecheck"),
    (&["build"], "build"),
    (&["fmt", "format"], "format"),
];
const PYTEST_FORMS: [&[&str]; 5] = [
    &["python", "-m", "pytest"],
    &["python3", "-m", "pytest"],
    &["uv", "run", "pytest"],
    &["poetry", "run", "pytest"],
    &["pipenv", "run", "pytest"],
];

/// A program that starts another one and gives its exit code. With an option that is not here, it may start nothing.
struct Wrapper {
    name: &'static str,
    flags: &'static [&'static str],
    /// The options with a value.
    valued: &'static [&'static str],
}

const WRAPPERS: [Wrapper; 4] = [
    Wrapper {
        name: "timeout",
        flags: &[
            "-p",
            "--preserve-status",
            "-f",
            "--foreground",
            "-v",
            "--verbose",
        ],
        valued: &["-s", "--signal", "-k", "--kill-after"],
    },
    Wrapper {
        name: "nice",
        flags: &[],
        valued: &["-n", "--adjustment"],
    },
    Wrapper {
        name: "nohup",
        flags: &[],
        valued: &[],
    },
    Wrapper {
        name: "stdbuf",
        flags: &[],
        valued: &["-i", "-o", "-e", "--input", "--output", "--error"],
    },
];

// `$` of Python also stands before a new line at the end.
static DURATION: Pattern = Pattern::new(r"^\d+(?:\.\d+)?[smhd]?\n?$");
static WINDOWS_END: Pattern = Pattern::new(r"\.(?i:exe|bat|cmd)(\n?)$");
static INTERPRETER: Pattern =
    Pattern::new(r"^(?:python|python3|py|node|bash|sh|ruby|perl)(?:[0-9]+(?:\.[0-9]+)*)?\n?$");
static VERSION: Pattern = Pattern::new(r"[0-9.]+(\n?)$");
/// The options of Python that change nothing about what runs.
static HARMLESS_FLAG: Pattern = Pattern::new(r"^-(?:[IBuEsSOd]+|3(?:\.\d+)?|[WX].*)\n?$");

/// A check that ran.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Check {
    /// The command as the project names it.
    pub(crate) command: String,
    pub(crate) kind: &'static str,
    /// Only a part of the project.
    pub(crate) is_targeted: bool,
    pub(crate) has_passed: bool,
}

impl Check {
    pub(crate) fn status(&self) -> &'static str {
        if self.has_passed { "passed" } else { "failed" }
    }

    pub(crate) fn scope(&self) -> &'static str {
        if self.is_targeted { "targeted" } else { "full" }
    }
}

/// The check that the command ran. Nothing when it ran none, and when the shell hides whether it passed.
pub(crate) fn classify(run: &Run<'_>, project: &Project, host: &Host) -> Option<Check> {
    let segments = split(run.command, Quotes::Removed);
    let known = project.checks.iter().find_map(|check| {
        let (arguments, code) = run_of(check, &segments, run)?;
        Some(Check {
            command: check.clone(),
            kind: kind_of(check),
            is_targeted: arguments.iter().any(|argument| is_target(argument)),
            has_passed: code == 0,
        })
    });
    if known.is_some() || !project.checks.is_empty() {
        return known;
    }
    runs_own_script(run, &segments, project, host).then(|| Check {
        command: "ad-hoc verification script".to_owned(),
        kind: "ad_hoc",
        is_targeted: true,
        has_passed: run.code == 0,
    })
}

/// The arguments and the exit code of the first part that runs this check.
fn run_of(check: &str, segments: &[Segment], run: &Run<'_>) -> Option<(Vec<String>, i64)> {
    let forms = forms_of(check);
    segments.iter().enumerate().find_map(|(number, segment)| {
        let code = code_of(segments, number, run.code, run.pipeline)?;
        let words = comparable(without_prefix(&segment.words));
        let form = forms.iter().find(|form| words.starts_with(form))?;
        Some((words[form.len()..].to_vec(), code))
    })
}

/// The ways to write a check, in the form of [`comparable`].
fn forms_of(check: &str) -> Vec<Vec<String>> {
    let words: Vec<&str> = check.split(' ').collect();
    let mut forms = vec![words.clone()];
    match words[..] {
        [program @ ("npm" | "pnpm" | "yarn" | "bun"), "run", script] => {
            forms.push(vec![program, script]);
        }
        ["pytest"] => forms.extend(PYTEST_FORMS.map(<[_]>::to_vec)),
        [script] if script.contains('/') => {
            forms.extend([vec!["bash", script], vec!["sh", script]]);
        }
        _ => {}
    }
    let owned = |form: Vec<&str>| form.into_iter().map(str::to_owned).collect::<Vec<_>>();
    forms
        .into_iter()
        .map(|form| comparable(&owned(form)))
        .collect()
}

fn kind_of(check: &str) -> &'static str {
    let has = |word: &&str| check.contains(*word);
    let kind = KINDS.into_iter().find(|(words, _)| words.iter().any(has));
    match kind {
        Some((_, kind)) => kind,
        None if check.contains("check") && !check.contains("test") => "check",
        None => "test",
    }
}

/// Whether an argument names a part of the tests.
fn is_target(argument: &str) -> bool {
    let names_path = ["/", "\\", "::"].iter().any(|sign| argument.contains(sign))
        || SOURCE_ENDS.iter().any(|end| argument.ends_with(end))
        || TEST_STARTS.iter().any(|start| argument.starts_with(start));
    names_path && !argument.starts_with('-') && !argument.contains('=')
}

/// The words without what stands in front of a program: variables, `time` and programs that only start another one.
fn without_prefix(words: &[String]) -> &[String] {
    let mut rest = match words {
        [first, rest @ ..] if first == "env" => rest,
        words => words,
    };
    while let [first, after @ ..] = rest
        && first.contains('=')
        && !first.starts_with('-')
    {
        rest = after;
    }
    while let [first, after @ ..] = rest {
        rest = if matches!(first.as_str(), "command" | "time" | "noglob") {
            after
        } else if let Some(wrapper) = WRAPPERS.iter().find(|wrapper| wrapper.name == first)
            && let Some(child) = wrapper.child(after)
        {
            child
        } else {
            break;
        };
    }
    rest
}

impl Wrapper {
    /// The program that it starts, with its arguments. Nothing with an option that is not known.
    fn child<'a>(&self, mut words: &'a [String]) -> Option<&'a [String]> {
        while let Some(option) = words.first()
            && option.starts_with('-')
            && option != "--"
        {
            // The value of the last option can be missing.
            words = words.get(self.width_of(option)?..).unwrap_or_default();
        }
        if let [end, after @ ..] = words
            && end == "--"
        {
            words = after;
        }
        if self.name != "timeout" {
            return Some(words);
        }
        let (duration, after) = words.split_first()?;
        DURATION.is_match(duration).then_some(after)
    }

    /// How many words the option has: `-n 5` two, `-n5` and `--signal=KILL` one.
    fn width_of(&self, option: &str) -> Option<usize> {
        if self.flags.contains(&option) {
            return Some(1);
        }
        if self.valued.contains(&option) {
            return Some(2);
        }
        let has_value = self.valued.iter().any(|name| {
            let rest = option.strip_prefix(name);
            rest.is_some_and(|rest| !name.starts_with("--") || rest.starts_with('='))
        });
        has_value.then_some(1)
    }
}

/// The name of a program without its folder and without the end that Windows gives it.
fn program_name(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or_default();
    WINDOWS_END.replace_all(name, "$1")
}

fn is_interpreter(word: &str) -> bool {
    INTERPRETER.is_match(&program_name(word))
}

/// `python` for `./venv/bin/python3.12`, and nothing for a program that runs no scripts.
fn interpreter_family(word: &str) -> Option<String> {
    let name = program_name(word);
    if !INTERPRETER.is_match(&name) {
        return None;
    }
    let family = VERSION.replace_all(&name, "$1");
    Some(if family == "py" {
        "python".to_owned()
    } else {
        family
    })
}

/// The words in a form in which two commands can be compared: without `./` at the start, with one name for each
/// interpreter, and without the options of Python that change nothing. In another program, the same letters have another
/// meaning: `bash -s` never runs the script behind it.
fn comparable(words: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        let family = interpreter_family(word);
        let is_python = family.as_deref() == Some("python");
        result.push(family.unwrap_or_else(|| word.trim_start_matches("./").to_owned()));
        while is_python && let Some(flag) = words.next_if(|word| HARMLESS_FLAG.is_match(word)) {
            if matches!(flag.as_str(), "-W" | "-X") {
                words.next();
            }
        }
    }
    result
}

/// Whether the command runs a script that the model wrote for this check, and the shell shows its exit code.
fn runs_own_script(run: &Run<'_>, segments: &[Segment], project: &Project, host: &Host) -> bool {
    let runs_in = |segments: &[Segment]| {
        segments.iter().enumerate().any(|(number, segment)| {
            is_own_script(&segment.words, project, host)
                && code_of(segments, number, run.code, None).is_some()
        })
    };
    runs_in(segments) || runs_in(&split(run.command, Quotes::Kept))
}

fn is_own_script(words: &[String], project: &Project, host: &Host) -> bool {
    let is_script = |word: &String| is_temporary_script(word, project, host);
    let mut words = without_prefix(words);
    if words.first().is_some_and(is_script) {
        return true;
    }
    if let [first, rest @ ..] = words
        && tidy(Path::new(first))
            .file_name()
            .is_some_and(|name| name == "env")
        && rest.first().is_some_and(|word| is_interpreter(word))
    {
        words = rest;
    }
    let [program, arguments @ ..] = words else {
        return false;
    };
    // The first word that is no option must be the script.
    is_interpreter(program)
        && arguments
            .iter()
            .find(|word| is_script(word) || !word.starts_with('-'))
            .is_some_and(is_script)
}

/// Hermes's scratch folder when no temporary-directory variable is explicitly set, else `temporary_folder`.
fn scratch_folder(host: &Host) -> PathBuf {
    let has_explicit_temp = ["TMPDIR", "TEMP", "TMP"].into_iter().any(|name| {
        host.env
            .get(OsStr::new(name))
            .is_some_and(|v| !v.is_empty())
    });
    if has_explicit_temp {
        return temporary_folder(&host.env);
    }
    let home = host
        .variable("HERMES_HOME")
        .filter(|value| !python_strip(value).is_empty())
        .map_or_else(
            || host.hermes_home.clone(),
            |value| host.expand_all(python_strip(&value)),
        );
    tidy(&home).join("cache/scratch")
}

/// Whether the path is a script with one of the [`OWN_SCRIPTS`] names in the temporary folder and outside of the project.
fn is_temporary_script(word: &str, project: &Project, host: &Host) -> bool {
    let path = tidy(&host.expand_user(word));
    let Some(Component::Normal(name)) = path.components().next_back() else {
        return false;
    };
    let name = name.to_string_lossy();
    if !path.is_absolute() || !OWN_SCRIPTS.iter().any(|start| name.starts_with(start)) {
        return false;
    }
    let path = real(&path);
    path.starts_with(real(&scratch_folder(host))) && !path.starts_with(&project.root)
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use ferrmes_yaml::Yaml;

    use super::*;
    use crate::host::EnvMap;

    #[test]
    fn scratch_folder_used_when_tmpdir_unset() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let base = root.path().canonicalize()?;
        let hermes_home = base.join("hermes-home");
        let scratch = hermes_home.join("cache/scratch");
        let repo = base.join("repo");
        fs::create_dir_all(&scratch)?;
        fs::create_dir_all(&repo)?;
        fs::write(repo.join("package.json"), "{}")?;

        let host = Host::new(EnvMap::new(), hermes_home, Yaml::Null);
        let project = Project {
            root: repo.clone(),
            checks: Vec::new(),
        };
        let cwd = repo.to_string_lossy().into_owned();

        let in_tmp = Run {
            command: "python3 /tmp/hermes-verify-a.py",
            cwd: &cwd,
            code: 0,
            pipeline: None,
        };
        assert_eq!(classify(&in_tmp, &project, &host), None);

        let scratch_script = scratch.join("hermes-verify-a.py");
        let cmd = format!("python3 {}", scratch_script.display());
        let in_scratch = Run {
            command: &cmd,
            cwd: &cwd,
            code: 0,
            pipeline: None,
        };
        let check = classify(&in_scratch, &project, &host);
        assert_eq!(
            check,
            Some(Check {
                command: "ad-hoc verification script".to_owned(),
                kind: "ad_hoc",
                is_targeted: true,
                has_passed: true,
            })
        );
        Ok(())
    }
}
