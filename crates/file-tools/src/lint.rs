//! The check of a file after a write (`tools/builtin/files/lint.py`).
//!
//! The check by a language server is not here yet, so the programs of Go and Rust run where Hermes runs them without one.

use std::{sync::LazyLock, time::Duration};

use regex::Regex;
use serde_json::{Map, Value};

use crate::{
    commands::Finished,
    posix::{extension, is_absolute, is_inside, join, normal, os, parent, real, text},
    python::{first_chars, lines, shown, strip},
    syntax::{self, Syntax},
    task::Task,
};

const LIMIT: Duration = Duration::from_secs(30);
/// `_MAX_WALK`
const MOST_FOLDERS: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Lint {
    Good(String),
    Bad {
        output: String,
        message: Option<String>,
    },
    Skipped(String),
}

impl Lint {
    /// `LintResult.to_dict`
    pub(crate) fn into_map(self) -> Map<String, Value> {
        let (status, output, message) = match self {
            Self::Good(output) => ("ok", Some(output), None),
            Self::Bad { output, message } => ("error", Some(output), message),
            Self::Skipped(message) => ("skipped", None, Some(message)),
        };
        let mut map = Map::new();
        map.insert("status".to_owned(), status.into());
        if let Some(output) = output {
            map.insert("output".to_owned(), shown(&output).into());
        }
        if let Some(message) = message {
            map.insert("message".to_owned(), shown(&message).into());
        }
        map
    }
}

impl Task<'_> {
    /// `Linter.delta`: for a file that was broken before, only the errors that this edit made.
    pub(crate) fn lint(&self, path: &str, before: Option<&str>, after: &str) -> Lint {
        let extension = extension(path);
        if !syntax::has_check(&extension) {
            return self.run_checker(path, &extension);
        }
        let error = match syntax::check(&extension, after) {
            Syntax::Good => return Lint::Good(String::new()),
            Syntax::Unknown => {
                return Lint::Skipped(format!(
                    "No linter available for {extension} (missing dependency)"
                ));
            }
            Syntax::Bad(error) => error,
        };
        let Some(Syntax::Bad(old_error)) = before.map(|before| syntax::check(&extension, before))
        else {
            return Lint::Bad {
                output: error,
                message: None,
            };
        };
        let old: Vec<&str> = lines(&old_error).map(strip).collect();
        let new: Vec<&str> = lines(&error)
            .filter(|line| !strip(line).is_empty() && !old.contains(&strip(line)))
            .collect();
        // A parser stops at its first error, so nobody knows whether the edit is good.
        if new.is_empty() {
            return Lint::Bad {
                output: error,
                message: Some(
                    "Pre-existing lint errors — this edit didn't introduce new ones but the file is still broken."
                        .to_owned(),
                ),
            };
        }
        let output = format!(
            "New lint errors introduced by this edit (pre-existing errors filtered out):\n{}",
            new.join("\n")
        );
        Lint::Bad {
            output,
            message: None,
        }
    }

    /// The programs for `LINTERS`. They read the file on the disk.
    fn run_checker(&self, path: &str, extension: &str) -> Lint {
        let is_trusted = || self.is_trusted_workspace();
        match extension {
            ".ts" if has_tsconfig(path) => Lint::Skipped(
                "Project tsconfig.json detected — per-file tsc skipped (single-file tsc can't resolve project \
                 aliases/globals; use the LSP tier or `tsc -p tsconfig.json` for real diagnostics)."
                    .to_owned(),
            ),
            ".ts" | ".rs" if !is_trusted() => Lint::Skipped(format!(
                "{} skipped: untrusted workspace (add it to lsp.trusted_workspaces to lint {extension} here)",
                if extension == ".ts" { "npx" } else { "rustfmt" }
            )),
            // Hermes runs only the Node that its package manager installed, never the one of the person.
            ".js" | ".ts" => Lint::Skipped(format!(
                "{} not available (ferrmes-managed Node not installed)",
                if extension == ".ts" { "npx" } else { "node" }
            )),
            ".go" => self.run_program("go", &["vet", path]),
            ".rs" => self.run_program("rustfmt", &["--check", path]),
            _ => Lint::Skipped(format!("No linter for {extension} files")),
        }
    }

    fn run_program(&self, name: &str, arguments: &[&str]) -> Lint {
        let program = Some(name).filter(|name| self.has_command(name));
        let finished = program.and_then(|name| {
            if let Some(output) = self.shell_failure() {
                return Some(Finished { output, code: 126 });
            }
            let program = self.find_program(name)?;
            self.run(&program, arguments, self.shell_folder(), None, LIMIT)
                .ok()
        });
        let Some(finished) = finished else {
            return Lint::Skipped(format!("{name} not available"));
        };
        if finished.code == 0 {
            return Lint::Good(strip(&finished.output).to_owned());
        }
        let plain = without_colors(&finished.output);
        if cannot_run(name, &plain) {
            let plain = strip(&plain);
            let line = lines(plain)
                .map(strip)
                .find(|line| !line.is_empty())
                .unwrap_or_else(|| first_chars(plain, 120));
            return Lint::Skipped(format!("{name} not usable: {}", first_chars(line, 200)));
        }
        Lint::Bad {
            output: strip(&finished.output).to_owned(),
            message: None,
        }
    }

    /// `_local_workspace_untrusted`: `rustup` and `npx` run programs of the checkout, so the person must have opened it.
    fn is_trusted_workspace(&self) -> bool {
        let folder = normal(self.shell_folder());
        let is_listed = self
            .settings
            .trusted_workspaces
            .iter()
            .map(|listed| normal(&self.places.expand_user(listed)))
            .any(|listed| is_absolute(&listed) && is_inside(&folder, &listed));
        if is_listed {
            return true;
        }
        if (self.variable)("HERMES_KANBAN_TASK").is_some_and(|task| !task.is_empty()) {
            return false;
        }
        let Some(root) = self.git_folder(&folder) else {
            return false;
        };
        let home = normal(&self.places.expand_user("~"));
        self.settings
            .opened_folders
            .iter()
            .filter_map(|opened| self.git_folder(&normal(&text(opened))))
            .any(|opened| opened == root && !is_inside(&home, &opened))
    }

    /// `find_git_worktree`. A folder that all chats share is no project.
    fn git_folder(&self, start: &str) -> Option<String> {
        let mut folder = start;
        for _ in 0..MOST_FOLDERS {
            if os(&join(folder, ".git")).exists() {
                let is_shared = is_inside(&real(&self.places.expand_user("~")), &real(folder))
                    || self.places.hermes_homes.iter().any(|home| {
                        ["", "cache", "cache/scratch"].iter().any(|name| {
                            real(&join(home, name)).trim_end_matches('/') == real(folder)
                        })
                    });
                return (!is_shared).then(|| folder.to_owned());
            }
            if folder == "/" {
                break;
            }
            folder = parent(folder);
        }
        None
    }
}

fn has_tsconfig(path: &str) -> bool {
    let mut folder = parent(path);
    loop {
        if os(&join(folder, "tsconfig.json")).is_file() {
            return true;
        }
        let above = parent(folder);
        if above == folder {
            return false;
        }
        folder = above;
    }
}

/// `_looks_like_linter_unusable`: the program is there, but it cannot check this file.
fn cannot_run(program: &str, output: &str) -> bool {
    let signs: &[&str] = match program {
        "rustfmt" => &["no input filename given", "error: not a workspace"],
        "go" => &["cannot find package", "go: cannot find main module"],
        _ => &[],
    };
    let output = output.to_lowercase();
    signs.iter().any(|sign| output.contains(sign))
}

/// `_ANSI_ESCAPE_RE`: the codes for a terminal, such as colors and titles.
const ANSI: &str = concat!(
    r"\x1b(?:\[[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
    r"|\][\s\S]*?(?:\x07|\x1b\\)",
    r"|[PX^_][\s\S]*?(?:\x1b\\)",
    r"|[\x20-\x2f]+[\x30-\x7e]",
    r"|[\x30-\x7e])",
    r"|\x{9b}[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
    r"|\x{9d}[\s\S]*?(?:\x07|\x{9c})",
    r"|[\x{80}-\x{9f}]",
);

/// `strip_ansi`
fn without_colors(text: &str) -> String {
    static CODES: LazyLock<Regex> = LazyLock::new(|| {
        #[expect(
            clippy::expect_used,
            reason = "the pattern is a constant, and a test uses it"
        )]
        Regex::new(ANSI).expect("a valid pattern")
    });
    CODES.replace_all(text, "").into_owned()
}
