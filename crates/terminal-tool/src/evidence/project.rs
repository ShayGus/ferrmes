//! The project around a folder, and the commands that check it.

use std::fs;
use std::path::{Path, PathBuf};

use ferrmes_types::{Json, JsonError};

use crate::home::{temporary_folder, user_folder};
use crate::host::Host;
use crate::paths::real;
use crate::text::is_python_space;

/// A folder with one of these files is a project, also without git.
const SIGNS: [&str; 22] = [
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "requirements.txt",
    "package.json",
    "tsconfig.json",
    "deno.json",
    "Cargo.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    "mix.exs",
    "pubspec.yaml",
    "CMakeLists.txt",
    "Makefile",
    "Dockerfile",
    "AGENTS.md",
    "CLAUDE.md",
    ".cursorrules",
];
/// The first file that exists names the program that runs the scripts of `package.json`.
const LOCK_FILES: [(&str, &str); 5] = [
    ("pnpm-lock.yaml", "pnpm"),
    ("bun.lockb", "bun"),
    ("bun.lock", "bun"),
    ("yarn.lock", "yarn"),
    ("package-lock.json", "npm"),
];
const CHECKS: [&str; 8] = [
    "test",
    "tests",
    "lint",
    "typecheck",
    "check",
    "build",
    "fmt",
    "format",
];
const MOST_CHECKS: usize = 8;
const LARGEST_FILE: u64 = 256 * 1024;
/// The folder itself and six parents.
const SEARCHED_FOLDERS: usize = 7;

#[derive(Debug)]
pub(crate) struct Project {
    pub(crate) root: PathBuf,
    /// The commands that check it, in the order in which Hermes finds them.
    pub(crate) checks: Vec<String>,
}

impl Project {
    /// The project that the folder belongs to. Nothing outside of one, and when Python would stop with an error.
    pub(crate) fn around(folder: &str, host: &Host) -> Option<Self> {
        let folder = host.expand_user(folder);
        if folder.as_os_str().as_encoded_bytes().starts_with(b"~") {
            return None;
        }
        let folder = real(&folder);
        let with_git = folder
            .ancestors()
            .find(|parent| parent.join(".git").exists());
        let root = with_git.or_else(|| with_sign(&folder, host))?.to_owned();
        let checks = checks_of(&root)?;
        Some(Self { root, checks })
    }
}

/// The nearest folder with one of the [`SIGNS`]. A file in the home or in the temporary folder says nothing about the
/// folders below it.
fn with_sign<'a>(folder: &'a Path, host: &Host) -> Option<&'a Path> {
    let home = user_folder(host).ok().map(|home| real(&home));
    let temporary = real(&temporary_folder(&host.env));
    folder
        .ancestors()
        .take(SEARCHED_FOLDERS)
        .filter(|parent| home.as_deref() != Some(*parent) && temporary != *parent)
        .find(|parent| SIGNS.iter().any(|name| parent.join(name).exists()))
}

/// The text of a small file, or nothing. The ends of its lines are `\n`, as Python reads them.
fn read_small(path: &Path) -> String {
    let is_small =
        fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() <= LARGEST_FILE);
    let bytes = is_small.then(|| fs::read(path).ok()).flatten();
    let bytes = bytes.unwrap_or_default();
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// The names of the [`CHECKS`] in the scripts of `package.json`. Python would stop at a value in which nothing can be
/// found, and then there is no project at all.
fn scripts_in(package: &str) -> Option<Vec<&'static str>> {
    let scripts = match Json::parse(package) {
        Ok(package) => package.get("scripts"),
        Err(JsonError::Syntax { .. }) => None,
        Err(_) => return None,
    };
    let is_filled = |value: &Json| {
        !matches!(value.as_str(), "null" | "false")
            && value.to_i64() != Some(0)
            && value.to_f64() != Some(0.0)
    };
    let Some(scripts) = scripts.filter(is_filled) else {
        return Some(Vec::new());
    };
    let has: Box<dyn Fn(&str) -> bool> = if let Some(scripts) = scripts.to_object() {
        Box::new(move |name| scripts.get(name).is_some())
    } else if let Some(names) = scripts.to_items() {
        let names: Vec<_> = names.iter().filter_map(Json::to_text).collect();
        Box::new(move |name| names.iter().any(|given| **given == *name))
    } else {
        let text = scripts.to_text()?.to_string_lossy().into_owned();
        Box::new(move |name| text.contains(name))
    };
    Some(CHECKS.into_iter().filter(|name| has(name)).collect())
}

/// Whether the text of a `Makefile` has a line that starts with `name:`.
fn has_target(makefile: &str, name: &str) -> bool {
    let starts = makefile.match_indices('\n').map(|(at, _)| at + 1);
    [0].into_iter().chain(starts).any(|start| {
        let rest = makefile[start..].strip_prefix(name);
        rest.is_some_and(|rest| rest.trim_start_matches(is_python_space).starts_with(':'))
    })
}

fn checks_of(root: &Path) -> Option<Vec<String>> {
    let has = |name: &str| root.join(name).is_file();
    let mut found = Vec::new();
    if has("scripts/run_tests.sh") {
        found.push("scripts/run_tests.sh".to_owned());
    }
    if has("package.json") {
        let program = LOCK_FILES.into_iter().find(|(file, _)| has(file));
        let program = program.map_or("npm", |(_, program)| program);
        let scripts = scripts_in(&read_small(&root.join("package.json")))?;
        found.extend(scripts.iter().map(|name| format!("{program} run {name}")));
    }
    if has("pytest.ini") || read_small(&root.join("pyproject.toml")).contains("[tool.pytest") {
        found.push("pytest".to_owned());
    }
    let makefile = read_small(&root.join("Makefile"));
    let targets = CHECKS
        .into_iter()
        .filter(|name| has_target(&makefile, name));
    found.extend(targets.map(|name| format!("make {name}")));
    found.truncate(MOST_CHECKS);
    Some(found)
}
