//! Which command lines are a gateway, and which profile they belong to.
//!
//! It is a part of `gateway/status.py` of Hermes, and `gateway/status_inline_source.py`. A gateway finds others by
//! their command line, for example to replace one, so a wrong answer can end a foreign program.

use std::{path::Path, sync::LazyLock};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Map, Value, json};

use crate::{
    commands::step::{is_a, new},
    files::resolve,
    pattern::Pattern,
    python::{is_space, str_of, strip, words},
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Set, Tuple},
    },
};

/// The file names that start the `hermes` command of this installation.
pub(super) const LAUNCHERS: &str = "gateway.status:cli_launcher_names()";

const OLDER: &str =
    "gateway.status_launcher:resolve_cli_launcher_names.<locals>._legacy_cli_launcher_names";

pub(super) const RULES: &[Rule] = &[
    // An older program that still runs can have an older module here.
    flow!(
        "gateway.status_launcher:resolve_cli_launcher_names",
        |call| async {
            let load = Live::name(call, "gateway.status_launcher:importlib.import_module");
            let module = load.part_of("", ["pm.environments"]).await?;
            if let Some(names) = module.child("cli_launcher_names").await? {
                return Ok(Some(names));
            }
            let names = module
                .callback(OLDER, json!({"module": module}), &[])
                .await?;
            module.made_by("functools:cache", [names]).await
        }
    ),
    inner!(OLDER, |call| async {
        let module = Live::argument(call, "module");
        let root = module.other("hermes_cli._startup_fast:project_root_str");
        let own = async {
            let root: String = root.call("", ()).await?;
            let path = HermesPath { path: root.into() };
            module.call::<String>("cli_command_name", [path]).await
        };
        let mut names = vec!["hermes".to_owned(), "hermes.exe".to_owned()];
        let classes = [
            "builtins:AttributeError",
            "builtins:RuntimeError",
            "builtins:ValueError",
            "builtins:OSError",
        ];
        match own.await {
            Ok(name) => {
                let name = name.to_lowercase();
                names.extend([format!("{name}.exe"), name]);
            }
            Err(error) if is_a(&module, &error, &classes).await? => (),
            Err(error) => return Err(error),
        }
        Ok(new("builtins:frozenset", [names], json!({})))
    }),
    Rule::plain(
        "gateway.status_inline_source:inline_source_flag_index",
        &[],
        |call| Some(Answer::from(source_flag(&tokens(call)?))),
    ),
    Rule::plain(
        "gateway.status_inline_source:command_line_runs_inline_source",
        &[],
        |call| Some(source_flag(&tokens(call)?).is_some().into()),
    )
    .alone(),
    Rule::plain(
        "gateway.status_inline_source:_bootstrap_entry",
        &[],
        |call| {
            let source: String = call.get("source")?;
            Some(Answer::from(entry_of(
                &source,
                &call.get::<Vec<_>>("argv")?,
            )))
        },
    ),
    Rule::plain(
        "gateway.status_inline_source:inline_bootstrap_argv",
        &[],
        |call| Some(Answer::from(real_line(&tokens(call)?))),
    )
    .alone(),
    Rule::plain(
        "gateway.status_inline_source:_inline_bootstrap_argv_cached",
        &[],
        |call| {
            let line = real_line(&tokens(call)?);
            Answer::of(&line.map(|items| Tuple { items }))
        },
    )
    .alone(),
    Rule::plain(
        "gateway.status:_gateway_command_subcommand",
        &[LAUNCHERS],
        |call| Some(Answer::from(Launchers::of(call)?.verb(&command(call)?))),
    )
    .alone(),
    Rule::plain(
        "gateway.status:gateway_spawn_intent_subcommand",
        &[LAUNCHERS],
        |call| {
            Some(Answer::from(
                Launchers::of(call)?.later_verb(&command(call)?),
            ))
        },
    )
    .alone(),
    Rule::plain(
        "gateway.status:looks_like_gateway_command_line",
        &[LAUNCHERS],
        |call| Some(Launchers::of(call)?.is_gateway(&command(call)?).into()),
    )
    .alone(),
    Rule::plain(
        "gateway.status:looks_like_gateway_runtime_command_line",
        &[LAUNCHERS],
        |call| {
            Some(
                Launchers::of(call)?
                    .can_be_a_gateway(&command(call)?)
                    .into(),
            )
        },
    )
    .alone(),
    Rule::plain(
        "gateway.status:_record_looks_like_gateway",
        &[LAUNCHERS],
        |call| {
            let record: Map<String, Value> = call.get("record")?;
            Some(Launchers::of(call)?.is_record_of_a_gateway(&record).into())
        },
    )
    .alone(),
    Rule::plain("gateway.status:profile_flag_value", &[], |call| {
        Some(Answer::from(profile_in(&command(call)?)))
    })
    .alone(),
    Rule::plain("gateway.status:hermes_home_assignments", &[], |call| {
        Some(Answer::from(homes_in(&command(call)?)))
    }),
    Rule::plain(
        "gateway.status:command_line_names_hermes_home",
        &[],
        |call| {
            let (line, home): (String, String) = (call.get("command_lc")?, call.get("home_lc")?);
            Some(names_home(&line, &home).into())
        },
    )
    .alone(),
    Rule::plain(
        "gateway.status:_command_line_belongs_to_profile",
        &[],
        |call| {
            let HermesPath { path: home } = call.get("profile_home")?;
            Some(is_of_profile(&command(call)?, &home).into())
        },
    )
    .alone(),
    Rule::plain("gateway.status:_profile_name_for_home", &[], |call| {
        let HermesPath { path: home } = call.get("profile_home")?;
        Some(Answer::from(profile_of(&home)))
    })
    .alone(),
];

fn tokens(call: &Call) -> Option<Vec<String>> {
    let tokens: Option<Tuple<_>> = call.get("tokens");
    tokens.map_or_else(|| call.get("tokens"), |tokens| Some(tokens.items))
}

/// `None` in Python is a line that nobody could read.
fn command(call: &Call) -> Option<String> {
    call.get::<Option<_>>("command")
        .map(Option::unwrap_or_default)
}

/// The place of `-c` in the command line of a Python that runs a text as its program.
///
/// All words after that text are for the program. For example, the program that waits to start a gateway again has the
/// command line of that gateway there, but it is no gateway.
fn source_flag(tokens: &[String]) -> Option<usize> {
    let mut index = 1;
    while let Some(token) = tokens.get(index) {
        if token == "--check-hash-based-pycs" || token == "--jit" {
            index += 2; // the next word is the value of the option
            continue;
        }
        if token == "--" {
            return None;
        }
        if token.starts_with("--") {
            index += 1;
            continue;
        }
        let letters = token
            .strip_prefix('-')
            .filter(|letters| !letters.is_empty())?;
        let last = letters.find(['c', 'Q', 'W', 'X']);
        index += match last.map(|place| letters.split_at(place)) {
            Some((_, rest)) if rest.starts_with('c') => return Some(index),
            // The value of the option is the rest of the word, or the next word.
            Some((_, rest)) if rest.len() == 1 => 2,
            _ => 1,
        };
    }
    None
}

/// How a program in the command line of Python starts a module of Hermes in the same process.
#[derive(Clone, Copy)]
enum Kind {
    Module,
    Path,
    Exec,
    Entry,
    Base64,
}

const RUN_MODULE: &str = r#"runpy\.run_module\(\s*['"]?(?P<target>[\w.]+)['"]?\s*,\s*run_name\s*=\s*['"]?__main__['"]?\s*,\s*alter_sys\s*=\s*True\s*\)"#;

/// The programs that Hermes itself writes. Each pattern must fit the whole text, because another program can have one
/// of them in its arguments.
static STARTS: LazyLock<[(Kind, Pattern); 7]> = LazyLock::new(|| {
    let module = |before: &str| Pattern::built(format!(r"{before}.*\b{RUN_MODULE}"), "s");
    [
        (Kind::Module, module("import os, sys, runpy;")),
        (
            Kind::Module,
            module(r"import sys, runpy; sys\.path\.insert\("),
        ),
        (
            Kind::Path,
            Pattern::new(
                r#"import sys, runpy; sys\.path\.insert\(.*\brunpy\.run_path\(\s*['"]?(?P<target>[^'"]+?)['"]?\s*,\s*run_name\s*=\s*['"]?__main__['"]?\s*\)"#,
                "s",
            ),
        ),
        (
            Kind::Exec,
            Pattern::new(
                r"import sys, runpy; sys\.path\.insert\(.*?;\s*exec\((?P<target>.+)\)",
                "s",
            ),
        ),
        (
            Kind::Entry,
            Pattern::new(
                r"import os, re, sys\s.*\bfrom\s+(?P<target>[\w.]+)\s+import\s+(?P<func>\w+)\b.*\bsys\.exit\(\s*(?P=func)\(\)\s*\)",
                "s",
            ),
        ),
        (
            Kind::Module,
            Pattern::new(
                r#"import os, site, sys;\s*sys\.argv\[0\]\s*=\s*['"]?[\w.-]+['"]?;\s*site\.addsitedir\(os\.environ\[['"]?HERMES_SITE['"]?\]\);\s*from\s+(?P<target>hermes_cli\.main)\s+import\s+main\s*;\s*sys\.exit\(\s*main\(\)\s*\)"#,
                "",
            ),
        ),
        (
            Kind::Base64,
            Pattern::new(
                r#"import base64; exec\(base64\.b64decode\(['"]?(?P<target>[A-Za-z0-9+/=]+)['"]?\)\)"#,
                "",
            ),
        ),
    ]
});
static ARGUMENTS: Pattern = Pattern::new(r"\bsys\.argv\s*=\s*\[(.*?)\]\s*;", "");
/// The same as [`Kind::Entry`] in a text of Python. A line break there can look like `/n`.
static ENTRY_IN_TEXT: Pattern = Pattern::new(
    r"import os, re, sys\W.*?from\s+(?P<target>[\w.]+)\s+import\s+(?P<func>\w+)\b.*sys\.exit\(\s*(?P=func)\(\)\s*\)",
    "s",
);
static BASE64_IN_TEXT: Pattern = Pattern::new(
    r"import base64; exec\(base64\.b64decode\(\W*(?P<b64>[A-Za-z0-9+/=]+)",
    "",
);

/// The words after `python` that do the same as this program with these arguments: `-m`, the module, and its arguments.
/// `None` is a program that does not come from Hermes.
fn entry_of(source: &str, arguments: &[String]) -> Option<Vec<String>> {
    let source = strip(source);
    let (kind, found) = STARTS
        .iter()
        .find_map(|(kind, pattern)| Some((*kind, pattern.fits(source)?)))?;
    let target = found.name("target")?.as_str();
    let assigned = ARGUMENTS.all(source).next().and_then(|found| {
        let quotes = ['\'', '"'];
        let word = |word: &str| strip(word).trim_matches(quotes).to_owned();
        Some(
            found
                .get(1)?
                .as_str()
                .split(',')
                .skip(1)
                .map(word)
                .collect(),
        )
    });
    let decoded = |text: &str| String::from_utf8(BASE64_STANDARD.decode(text).ok()?).ok();
    let module = |module: &str, rest: &[String]| {
        let mut words = vec!["-m".to_owned(), module.to_owned()];
        words.extend_from_slice(rest);
        words
    };
    let entry = |target: &str, arguments: &[String]| match arguments {
        [flag, name, rest @ ..] if flag == "--run-module" => module(name, rest),
        arguments => module(target, arguments),
    };
    let given = arguments;
    let arguments = assigned.unwrap_or_else(|| given.to_vec());
    match kind {
        Kind::Base64 => entry_of(&decoded(target)?, given),
        Kind::Entry => Some(entry(target, given)),
        Kind::Module => Some(module(target, &arguments)),
        Kind::Path => Some([vec![target.to_owned()], arguments].concat()),
        Kind::Exec => {
            if let Some(found) = BASE64_IN_TEXT.all(target).next() {
                return entry_of(&decoded(found.name("b64")?.as_str())?, &arguments);
            }
            let found = ENTRY_IN_TEXT.all(target).next()?;
            Some(entry(found.name("target")?.as_str(), &arguments))
        }
    }
}

/// The command line without the program in it, if that program only starts a module of Hermes.
///
/// A command line is often one text, so the program has many words here. The shortest one that Hermes knows counts.
fn real_line(tokens: &[String]) -> Option<Vec<String>> {
    let first = source_flag(tokens)? + 1;
    let words = (first..tokens.len()).filter(|end| tokens[*end].trim_end().ends_with(')'));
    let mut entries =
        words.filter_map(|end| entry_of(&tokens[first..=end].join(" "), &tokens[end + 1..]));
    let entry = entries.next()?;
    Some([vec![tokens[0].clone()], entry].concat())
}

/// `shlex.split(line, posix=False)`, or the words between the spaces if a quote has no end.
fn split(line: &str) -> Vec<String> {
    let spaces = [' ', '\t', '\r', '\n'];
    let mut tokens = Vec::new();
    let mut rest = line.trim_start_matches(spaces);
    while let Some(first) = rest.chars().next() {
        let end = if first == '"' || first == '\'' {
            // A quote at the start of a word ends that word too.
            let Some(end) = rest[1..].find(first) else {
                return words(line).map(str::to_owned).collect();
            };
            end + 2
        } else {
            rest.find(spaces).unwrap_or(rest.len())
        };
        tokens.push(rest[..end].to_owned());
        rest = rest[end..].trim_start_matches(spaces);
    }
    tokens
}

/// The words without quotes, and with `/` in the paths of Windows.
fn plain_words(words: &[String]) -> Vec<String> {
    let plain = |word: &String| word.trim_matches(['"', '\'']).replace('\\', "/");
    words.iter().map(plain).collect()
}

fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The file names that start the `hermes` command of this installation.
pub(super) struct Launchers {
    names: Vec<String>,
}

impl Launchers {
    pub(super) fn of(call: &Call) -> Option<Self> {
        let Set { items: names, .. } = call.need(LAUNCHERS)?;
        Some(Self { names })
    }

    /// What a command line does with the gateway: `run`, `stop`, `status` and so on. `None` is another program.
    fn verb(&self, line: &str) -> Option<String> {
        let words = plain_words(&split(line));
        let words = match source_flag(&words) {
            Some(_) => real_line(&words)?,
            None => words,
        };
        let words: Vec<_> = words.iter().map(|word| word.to_lowercase()).collect();
        // `osascript` has the command line of a gateway in one of its arguments, and the gateway is its child.
        if name_of(words.first()?) == "osascript" {
            return None;
        }
        let is_gateway = |word: &String| {
            let names = ["desktop-gateway.py", "hermes-gateway", "hermes-gateway.exe"];
            word == "gateway/run.py"
                || word.ends_with("/gateway/run.py")
                || names.contains(&name_of(word))
        };
        let is_module = |pair: &[String]| pair[0] == "-m" && pair[1] == "gateway.run";
        if words.iter().any(is_gateway) || words.windows(2).any(is_module) {
            return Some("run".to_owned());
        }
        let joined = words.join(" ");
        let is_launcher = |word: &String| self.names.iter().any(|name| name == name_of(word));
        let is_hermes = joined.contains("hermes_cli.main")
            || joined.contains("hermes_cli/main.py")
            || words.iter().any(is_launcher);
        if !is_hermes {
            return None;
        }
        // The name of a profile can also be `gateway`.
        let is_flag = |word: &str| word == "--profile" || word == "-p";
        let is_profile = |index: usize, word: &str| {
            is_flag(word)
                || word.starts_with("--profile=")
                || word.starts_with("-p=")
                || index > 0 && is_flag(&words[index - 1])
        };
        let mut rest = words
            .iter()
            .enumerate()
            .filter(|(index, word)| !is_profile(*index, word))
            .map(|(_, word)| word.as_str());
        rest.find(|word| *word == "gateway")?;
        let rest: Vec<_> = rest.collect();
        if rest.contains(&"-h") || rest.contains(&"--help") {
            return None;
        }
        let verb = rest.iter().find(|word| !word.starts_with('-'));
        Some((*verb.unwrap_or(&"run")).to_owned())
    }

    /// The same, but it also finds a gateway that the program of the line starts later.
    fn later_verb(&self, line: &str) -> Option<String> {
        self.verb(line).or_else(|| {
            let words = split(line);
            let start = source_flag(&plain_words(&words))? + 2;
            let mut parts = (start..words.len()).map(|from| words[from..].join(" "));
            parts.find_map(|line| self.verb(&line))
        })
    }

    pub(super) fn is_gateway(&self, line: &str) -> bool {
        self.verb(line).as_deref() == Some("run")
    }

    /// `restart` can also run a gateway in the same process, when no service does it.
    pub(super) fn can_be_a_gateway(&self, line: &str) -> bool {
        matches!(self.verb(line).as_deref(), Some("run" | "restart"))
    }

    /// Whether a file says that its process is a gateway.
    pub(super) fn is_record_of_a_gateway(&self, record: &Map<String, Value>) -> bool {
        let line = match record.get("argv").and_then(Value::as_array) {
            Some(words) if !words.is_empty() => words.iter().map(str_of).collect::<Vec<_>>(),
            _ => return false,
        };
        let is_ours = record.get("kind").and_then(Value::as_str) == Some("hermes-gateway");
        is_ours && self.can_be_a_gateway(&line.join(" "))
    }
}

/// The profile after `-p` or `--profile` in a command line.
fn profile_in(line: &str) -> Option<String> {
    let words: Vec<_> = words(line).map(str::to_owned).collect();
    let words = real_line(&words).unwrap_or(words);
    let mut words = words.iter().map(|word| word.to_lowercase());
    while let Some(word) = words.next() {
        if let Some(name) = word.strip_prefix("--profile=") {
            return Some(name.to_owned());
        }
        if (word == "-p" || word == "--profile")
            && let Some(name) = words.next()
        {
            return Some(name);
        }
    }
    None
}

static HOME: Pattern = Pattern::new(r#"(?:^|\s)hermes_home=(?:"([^"]*)"|'([^']*)'|(\S+))"#, "");

/// The values of `HERMES_HOME=` in a command line in small letters.
fn homes_in(line: &str) -> Vec<String> {
    let value = |found: &fancy_regex::Captures<'_, str>| {
        let value = (1..=3).find_map(|number| found.get(number));
        let value = value.map_or("", |value| value.as_str());
        value.trim_end_matches('/').to_owned()
    };
    HOME.all(line).map(|found| value(&found)).collect()
}

/// Whether a command line has this home. Both are in small letters and have `/` in their paths.
fn names_home(line: &str, home: &str) -> bool {
    // A home can have a space in it, and then its value ends too early in `homes_in`.
    let is_value = |(at, found): (usize, &str)| {
        let before = line[..at].chars().next_back();
        let rest = &line[at + found.len()..];
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let is_space = |letter: Option<char>| letter.is_none_or(is_space);
        is_space(before) && is_space(rest.chars().next())
    };
    homes_in(line).iter().any(|value| value == home)
        || line
            .match_indices(&format!("hermes_home={home}"))
            .any(is_value)
}

/// The name of the profile with this home. The first one has no name.
pub(super) fn profile_of(home: &Path) -> Option<String> {
    let has_parents = home.components().any(|part| part.as_os_str() == "..");
    let home = if has_parents { &resolve(home) } else { home };
    let is_named = home.parent()?.file_name()? == "profiles";
    is_named.then(|| home.file_name()?.to_str().map(str::to_owned))?
}

/// Whether the gateway with this command line is the one of a home.
pub(super) fn is_of_profile(line: &str, home: &Path) -> bool {
    let small = |text: &str| text.to_lowercase().replace('\\', "/");
    let profile = profile_in(line);
    let name = profile_of(home).filter(|name| name != "default");
    let (line, home) = (small(line), small(&home.to_string_lossy()));
    let home = home.trim_end_matches('/');
    if let Some(name) = name {
        return profile == Some(name.to_lowercase()) || names_home(&line, home);
    }
    // The gateway of the first profile has no name in its command line.
    profile.is_none_or(|profile| profile == "default")
        && (homes_in(&line).is_empty() || names_home(&line, home))
}
