//! The searches with ripgrep, or with `grep` and `find` where ripgrep is missing (`Searcher` in
//! `tools/builtin/files/search.py`).

use std::{collections::HashMap, fs, os::unix::fs::MetadataExt, sync::LazyLock, time::Duration};

use regex::Regex;

use crate::{
    commands::{Finished, Rows},
    operations::list_names,
    posix::{is_absolute, is_inside, join, name, normal, os, parent, real},
    python::{escaped, first_chars, is_space, length, lines, repr, strip},
    regex,
    search_output::{
        FILE_MARK, Order, PREVIEW_CHARS, Page, Results, Show, Skipped, after_time, content_results,
        find_results, listed_files, merged_warnings, without_timeout,
    },
    task::Task,
};

/// `_RG_VERSION_RE`
static RIPGREP_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?m)^ripgrep\s+((?:0|[1-9]\d*))\.",
        r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)",
        r"(?:-(?:(?:0|[1-9]\d*)|(?:[0-9A-Za-z-]*[A-Za-z-]",
        r"[0-9A-Za-z-]*))(?:\.(?:(?:0|[1-9]\d*)|",
        r"(?:[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*)))*)?",
        r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?",
        r"(?:\s+\(rev [^)]+\))?\s*$",
    ))
});

/// `SEARCH_PRUNE_DIR_NAMES` (`agent/search_policy.py`), in the order of the call: the folders with nothing that a person
/// wrote. A look at the hidden files leaves them out.
const HEAVY_FOLDERS: &[&str] = &[
    ".Trash",
    ".archive",
    ".backups",
    ".cache",
    ".git",
    ".gradle",
    ".hg",
    ".m2",
    ".mypy_cache",
    ".next",
    ".nox",
    ".npm",
    ".nuget",
    ".nuxt",
    ".parcel-cache",
    ".pnpm-store",
    ".pytest_cache",
    ".ruff_cache",
    ".svelte-kit",
    ".svn",
    ".tox",
    ".turbo",
    ".venv",
    ".yarn",
    "__pycache__",
    "backup",
    "backups",
    "build",
    "coverage",
    "dist",
    "dist-packages",
    "node_modules",
    "out",
    "site-packages",
    "target",
    "third_party",
    "vendor",
    "venv",
];
/// So many long lines of an answer show the text around their match, and not their start.
const WINDOWS: usize = 20;
/// The characters on each side of a match.
const HALF: usize = (PREVIEW_CHARS - 6) / 2;
/// The bytes that hold them, if each one has four.
const SPAN: usize = 4 * HALF;
const MINUTE: Duration = Duration::from_secs(60);
const PROBE_LIMIT: Duration = Duration::from_secs(30);
const MULTILINE: &str = "Pattern contains \\n — multiline mode (-U) was enabled automatically so the regex can match across \
    line boundaries.";
const INTERRUPTED: &str = "File search was interrupted while waiting for another filename search on the same root. Retry \
    when ready.";

/// A search as the model wants it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Search<'a> {
    pub(crate) pattern: &'a str,
    pub(crate) for_names: bool,
    /// Only the files with such a name.
    pub(crate) file_glob: Option<&'a str>,
    pub(crate) page: Page,
    pub(crate) show: Show,
    /// The count of lines before and after each match, for the search program.
    pub(crate) context: Option<&'a str>,
    /// As Python shows it, because it can be no text.
    pub(crate) order: &'a str,
}

/// `shlex.quote` of Hermes for its own commands.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r#"'"'"'"#))
}

/// `_pattern_has_regex_newline`: a line feed, or `\n` that is no backslash with an `n`.
fn spans_lines(pattern: &str) -> bool {
    pattern.contains('\n')
        || pattern.match_indices("\\n").any(|(at, _)| {
            let before = pattern[..at]
                .bytes()
                .rev()
                .take_while(|byte| *byte == b'\\')
                .count();
            before % 2 == 0
        })
}

fn missing_folder(folder: &str, path: &str) -> String {
    format!(
        "working directory {} does not exist or is not accessible on the active terminal backend (check terminal.cwd or the \
         session cwd); {} is resolved against it and was not searched. Pass an absolute path, or cd to an existing \
         directory first.",
        repr(folder),
        repr(path)
    )
}

/// `_hidden_prune_expr`: leaves out the hidden folders, but not one that the call names.
fn without_hidden(roots: &[String]) -> String {
    let but: String = roots.iter().flat_map(|root| [" ! -path ", root]).collect();
    format!("\\( -type d -name '.*'{but} \\) -prune")
}

/// The paths of a text that has more than one.
fn parts(path: &str) -> Vec<&str> {
    let parts: Vec<&str> = if path.contains(',') {
        path.split(',').map(strip).collect()
    } else {
        path.split(is_space).collect()
    };
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

/// The places of one search for names.
#[derive(Clone, Copy)]
enum Roots<'a> {
    /// The path of the call.
    One(&'a String),
    /// The parts of the path that exist. Also a single one makes an answer without folders.
    Many(&'a [String]),
}

impl<'a> Roots<'a> {
    fn all(self) -> &'a [String] {
        match self {
            Self::One(root) => std::slice::from_ref(root),
            Self::Many(roots) => roots,
        }
    }
}

/// The glob for a search for names. Without the star, ripgrep looks for a name only in the first folder.
pub(crate) fn glob_of_name(pattern: &str) -> String {
    if pattern.starts_with('*') {
        pattern.to_owned()
    } else {
        format!("*{pattern}")
    }
}

impl Task<'_> {
    fn exists(&self, path: &str) -> Result<bool, String> {
        if !is_absolute(path) && !self.is_folder_usable() {
            return Err(missing_folder(self.shell_folder(), path));
        }
        Ok(os(&join(self.shell_folder(), path)).exists())
    }

    /// `Searcher.search`
    pub(crate) fn search(&self, search: Search<'_>, path: &str) -> Results {
        let order = match search.order {
            "'discovery'" => Order::Discovery,
            "'modified'" => Order::Modified,
            other if search.for_names => {
                return Results::failed(format!(
                    "Invalid file search order {other}; expected 'discovery' or 'modified'."
                ));
            }
            _ => Order::Discovery,
        };
        let path = self.places.expand(path);
        match self.exists(&path) {
            Err(error) => Results::failed(error),
            Ok(true) if search.for_names => self.search_names(search, Roots::One(&path), order),
            Ok(true) => self.search_content(search, &path),
            Ok(false) => self
                .search_many(search, &path, order)
                .unwrap_or_else(|| self.path_not_found(&path)),
        }
    }

    /// If a search of this path has something to search.
    pub(crate) fn has_a_root(&self, path: &str) -> bool {
        let path = self.places.expand(path);
        let is_there = |path: &str| self.exists(path) == Ok(true);
        is_there(&path)
            || parts(&path)
                .iter()
                .any(|part| is_there(&self.places.expand(part)))
    }

    /// `_path_not_found_result`
    fn path_not_found(&self, path: &str) -> Results {
        let folder = match parent(path) {
            "" => ".",
            folder => folder,
        };
        let wanted = name(path).to_lowercase();
        let mut similar: Vec<String> = Vec::new();
        if !wanted.is_empty() && os(&join(self.lookup_folder(), folder)).is_dir() {
            similar = list_names(self, folder)
                .into_iter()
                .take(20)
                .filter(|name| {
                    let name = name.to_lowercase();
                    name.contains(&wanted)
                        || wanted.contains(&name)
                        || name.starts_with(first_chars(&wanted, 3))
                })
                .take(5)
                .map(|name| join(folder, &name))
                .collect();
        }
        let mut error = format!("Path not found: {path}");
        if !similar.is_empty() {
            error.extend([". Similar paths: ", &similar.join(", ")]);
        }
        Results::failed(error)
    }

    /// `_try_multi_path_search`: models often give many paths in one text. Nothing if this is no such text.
    fn search_many(&self, search: Search<'_>, path: &str, order: Order) -> Option<Results> {
        let parts = parts(path);
        if parts.len() < 2 {
            return None;
        }
        let (mut existing, mut missing, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
        for part in &parts {
            let part = self.places.expand(part);
            match self.exists(&part) {
                Ok(true) => existing.push(part),
                Ok(false) => missing.push(part),
                Err(_) => unknown.push(part),
            }
        }
        if existing.is_empty() {
            return None;
        }

        let mut merged = Results::default();
        let mut children = Vec::new();
        if search.for_names {
            merged = self.search_names(search, Roots::Many(&existing), order);
        } else {
            for root in &existing {
                let mut found = self.search_content(search, root);
                if found.error.is_some() {
                    return Some(found);
                }
                merged.matches.append(&mut found.matches);
                merged.files.append(&mut found.files);
                merged.counts.append(&mut found.counts);
                merged.total += found.total;
                merged.truncated |= found.truncated;
                children.push(found);
            }
            merged.matches.truncate(search.page.limit);
            merged.files.truncate(search.page.limit);
        }
        let children: Vec<&Results> = if search.for_names {
            vec![&merged]
        } else {
            children.iter().collect()
        };
        let warnings = merged_warnings(&children, merged.total > 0 || !merged.is_empty());

        let some = |paths: &[String]| paths[..paths.len().min(3)].join(", ");
        let mut note = format!(
            "path contained {} entries; searched {} that exist",
            parts.len(),
            existing.len()
        );
        if !missing.is_empty() {
            note.extend(["; skipped missing: ", &some(&missing)]);
            if missing.len() > 3 {
                note.extend([" (+", &(missing.len() - 3).to_string(), " more)"]);
            }
        }
        if !unknown.is_empty() {
            note.push_str("; not looked up, the session's working directory no longer exists: ");
            note.push_str(&some(&unknown));
        }
        merged.warning = Some([warnings, vec![note]].concat().join(" "));
        Some(merged)
    }

    // --- Ripgrep ---------------------------------------------------------------------------------------------------------

    /// `_run_rg_native`. `roots` are the paths of the call. Without the folder of the chat, only absolute ones work.
    fn ripgrep(&self, program: &str, options: &[&str], roots: &[&str], rows: Rows) -> Finished {
        let is_usable = self.is_folder_usable();
        if let Some(root) = roots.iter().find(|root| !is_usable && !is_absolute(root)) {
            return Finished {
                output: format!("rg: {}", missing_folder(self.shell_folder(), root)),
                code: 2,
            };
        }
        let arguments = [options, &["--"], roots].concat();
        self.run_ripgrep(program, &arguments, self.lookup_folder(), rows)
    }

    pub(crate) fn find_ripgrep(&self) -> Option<String> {
        self.ripgrep.clone().or_else(|| self.find_program("rg"))
    }

    /// A pipeline of Hermes, in its shell. One sentence of the shell is shorter than its parts in Rust, and has the same
    /// exit codes.
    fn shell(&self, command: &str, folder: &str, limit: Duration) -> Finished {
        if folder == self.shell_folder()
            && let Some(output) = self.shell_failure()
        {
            return Finished { output, code: 126 };
        }
        self.find_program("bash")
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
            .and_then(|bash| self.run(&bash, &["-c", command], folder, None, limit))
            .unwrap_or_else(|error| Finished {
                output: error.to_string(),
                code: 127,
            })
    }

    // --- Names -----------------------------------------------------------------------------------------------------------

    /// `_search_files`
    fn search_names(&self, search: Search<'_>, call: Roots<'_>, order: Order) -> Results {
        let roots = call.all();
        let pattern = search.pattern.rsplit('/').next().unwrap_or_default();
        let folders: Vec<String> = roots
            .iter()
            .map(|root| normal(&join(self.shell_folder(), root)))
            .collect();
        let interrupted = || Results::failed(INTERRUPTED);
        if let Some(program) = self.find_ripgrep() {
            if order == Order::Modified
                && let Some(error) = self.cannot_order(&program)
            {
                return Results::failed(error);
            }
            let Some(_lock) = self.state.lock_walk(&folders, &self.ctx.interrupt) else {
                return interrupted();
            };
            return self.names_with_ripgrep(&program, pattern, call, search.page, order);
        }
        if roots.iter().any(|root| self.is_broad(root)) {
            return Results::failed(
                "Broad local file search without ripgrep is disabled because find cannot keep this traversal safely bounded. \
                 Install ripgrep or search a narrower directory.",
            );
        }
        if !self.has_command("find") {
            return Results::failed(
                "File search requires 'rg' (ripgrep) or 'find'. Install ripgrep for best results: \
                 https://github.com/BurntSushi/ripgrep#installation",
            );
        }

        // A name that starts with a dash is no option.
        let roots: Vec<String> = roots
            .iter()
            .map(|root| {
                if root.starts_with('-') {
                    format!("./{root}")
                } else {
                    root.clone()
                }
            })
            .collect();
        let quoted: Vec<String> = roots.iter().map(|root| quote(root)).collect();
        let but_roots: String = roots
            .iter()
            // `find` takes the path for a pattern.
            .map(|root| {
                root.replace('*', "\\*")
                    .replace('?', "\\?")
                    .replace('[', "\\[")
                    .replace(']', "\\]")
            })
            .flat_map(|root| [" ! -path ".to_owned(), quote(&root)])
            .collect();
        // `-H` follows a link that the call names.
        let find = format!(
            "set -o pipefail; find -H {} {} -o \\( -type f -o \\( -type d{but_roots} \\) \\) ! -name '.*' -name {}",
            quoted.join(" "),
            without_hidden(&quoted),
            quote(pattern)
        );
        let most = search.page.fetched();
        let command = match order {
            Order::Modified => format!("{find} -printf '%T@ %p\\n' | sort -rn | head -n {most}"),
            Order::Discovery => format!("{find} -print | head -n {most}"),
        };
        let Some(_lock) = self.state.lock_walk(&folders, &self.ctx.interrupt) else {
            return interrupted();
        };
        find_results(
            &self.shell(&command, self.shell_folder(), MINUTE),
            search.page,
            order,
        )
    }

    /// `_modified_rg_capability_error`: an older ripgrep has no exact order.
    fn cannot_order(&self, program: &str) -> Option<&'static str> {
        let version = || {
            let limit = Duration::from_secs(10);
            let finished = self
                .run(program, &["--version"], self.lookup_folder(), None, limit)
                .ok()
                .filter(|finished| finished.code == 0)?;
            let number = &RIPGREP_VERSION.captures(&finished.output)?[1];
            Some(number.parse::<u64>().unwrap_or(u64::MAX))
        };
        let question = format!("{program} --version");
        let is_new = self
            .state
            .ask_once(&self.id, &question, || Some(version() >= Some(14)));
        (!is_new).then_some(
            "Exact modification-time order requires ripgrep 14 or newer; upgrade ripgrep or use order='discovery'.",
        )
    }

    /// `_search_files_rg`
    fn names_with_ripgrep(
        &self,
        program: &str,
        pattern: &str,
        roots: Roots<'_>,
        page: Page,
        order: Order,
    ) -> Results {
        let glob = glob_of_name(pattern);
        let mut options = vec!["--files"];
        if order == Order::Modified {
            options.push("--sortr=modified");
        }
        options.extend(["-g", &glob]);
        let paths: Vec<&str> = roots.all().iter().map(String::as_str).collect();
        let rows = Rows {
            most: page.fetched(),
            limit: MINUTE,
            with_messages: true,
            mark: "",
        };
        let finished = self.ripgrep(program, &options, &paths, rows);
        let mut listed = match listed_files(&finished, order) {
            Ok(listed) => listed,
            Err(error) => return Results::failed(error),
        };
        // Ripgrep lists no folders. A list that is not complete gets none, and one of many folders neither.
        if let (Roots::One(root), None) = (roots, listed.limit_reason) {
            let (folders, reason) = self.folders_with_name(&glob, root, page.fetched());
            if !folders.is_empty() {
                let new: Vec<String> = folders
                    .into_iter()
                    .filter(|folder| !listed.files.contains(folder))
                    .collect();
                listed.files.extend(new);
                listed.files = self.newest_first(listed.files);
                listed.limit_reason = reason;
            }
        }
        let mut results = Results {
            warning: listed.warning,
            skipped: listed.skipped,
            ..Results::default()
        };
        if listed.is_only_permissions && listed.files.is_empty() {
            results.warn(crate::search_output::NOTHING_READABLE);
            return results;
        }
        results.total = listed.files.len() as u64;
        results.truncated = listed.files.len() > page.end() || listed.limit_reason.is_some();
        results.files = page.of(listed.files);
        results.limit_reason = listed.limit_reason;
        results
    }

    /// `_search_directories_with_find`
    fn folders_with_name(
        &self,
        glob: &str,
        root: &str,
        most: usize,
    ) -> (Vec<String>, Option<&'static str>) {
        if !is_absolute(root) && !self.is_folder_usable() || self.find_program("find").is_none() {
            return (Vec::new(), None);
        }
        let quoted = quote(root);
        let find = format!(
            "find -H {quoted} -mindepth 1 {} -o -type d ! -name '.*' -name {}",
            without_hidden(std::slice::from_ref(&quoted)),
            quote(glob)
        );
        let run =
            |end: &str| self.shell(&format!("{find} {end}"), self.lookup_folder(), PROBE_LIMIT);
        let mut finished = run("-printf '%T@ %p\\n' 2>/dev/null | sort -rn");
        if finished.code != 124 && strip(&finished.output).is_empty() {
            // The `find` of macOS has no `-printf`.
            finished = run("-print 2>/dev/null");
        }
        let (output, limit_reason) = without_timeout(&finished);
        let mut folders: Vec<String> = strip(output)
            .split('\n')
            .filter(|line| !line.is_empty())
            .map(|line| after_time(line).unwrap_or(line).to_owned())
            .collect();
        if !folders.is_empty() {
            if self.is_below_hidden(root) {
                folders = self.without_hidden_ones(folders, root);
            }
            folders = self.without_ignored(folders, root);
        }
        let mut folders = self.newest_first(folders);
        folders.truncate(most);
        (folders, limit_reason)
    }

    /// `_root_under_hidden_dir`
    fn is_below_hidden(&self, root: &str) -> bool {
        normal(&join(self.shell_folder(), root))
            .split('/')
            .any(|part| part.starts_with('.'))
    }

    /// `_filter_hidden_descendants`
    fn without_hidden_ones(&self, paths: Vec<String>, root: &str) -> Vec<String> {
        let root = real(&join(self.shell_folder(), root));
        paths
            .into_iter()
            .filter(|path| {
                let whole = real(&join(self.shell_folder(), &escaped(path)));
                let below = if is_inside(&whole, &root) {
                    &whole[root.len()..]
                } else {
                    path.as_str()
                };
                !below
                    .split('/')
                    .any(|part| part.starts_with('.') && part != "." && part != "..")
            })
            .collect()
    }

    /// `_filter_gitignored_paths`. The configuration of a repository can name a program for `core.fsmonitor`, and `git` would
    /// run it.
    fn without_ignored(&self, paths: Vec<String>, root: &str) -> Vec<String> {
        let Some(git) = self.find_program("git") else {
            return paths;
        };
        let run = |arguments: &[&str], input| {
            let arguments = [&["-c", "core.fsmonitor=false", "-C", root], arguments].concat();
            self.run(
                &git,
                &arguments,
                self.lookup_folder(),
                input,
                Duration::from_secs(10),
            )
            .ok()
        };
        if run(&["rev-parse", "--is-inside-work-tree"], None)
            .is_none_or(|finished| finished.code != 0)
        {
            return paths;
        }
        let Some(ignored) = run(&["check-ignore", "--stdin"], Some(&paths.join("\n"))) else {
            return paths;
        };
        let ignored: Vec<&str> = lines(&ignored.output).collect();
        paths
            .into_iter()
            .filter(|path| !ignored.contains(&path.as_str()))
            .collect()
    }

    /// `_sort_paths_by_mtime`: in seconds, and an equal time changes no order.
    fn newest_first(&self, mut paths: Vec<String>) -> Vec<String> {
        paths.sort_by_cached_key(|path| {
            let time = fs::symlink_metadata(os(&join(self.shell_folder(), &escaped(path))))
                .map_or(0, |found| found.mtime());
            std::cmp::Reverse(time)
        });
        paths
    }

    /// `_is_broad_local_search_root`: the home, or a folder above it.
    fn is_broad(&self, root: &str) -> bool {
        let root = real(&join(self.shell_folder(), root));
        is_inside(&real(&self.places.expand_user("~")), &root)
    }

    // --- Content ---------------------------------------------------------------------------------------------------------

    /// `_search_content`
    fn search_content(&self, search: Search<'_>, root: &str) -> Results {
        let program = self.find_ripgrep();
        let mut results = if let Some(program) = &program {
            self.content_with_ripgrep(program, search, root)
        } else if self.has_command("grep") {
            self.content_with_grep(search, root)
        } else {
            return Results::failed(
                "Content search requires ripgrep (rg) or grep. Install ripgrep: \
                 https://github.com/BurntSushi/ripgrep#installation",
            );
        };
        let Some(program) = program else {
            if results.total == 0 && spans_lines(search.pattern) && results.error.is_none() {
                results.skipped = Skipped::default();
                results.warning = Some(
                    "0 results found. Note: search_files content search is line-oriented and does not run ripgrep with \
                     -U/--multiline, so `\\n` in the regex does not match line breaks. Use context=N to inspect \
                     neighboring lines, or escape as `\\\\n` when searching for a literal backslash+n."
                        .to_owned(),
                );
            }
            return results;
        };
        if results.error.is_none()
            && results.total == 0
            && results.is_empty()
            && let Some(hint) = self.hint_for_nothing(&program, search, root)
        {
            results.warn(&hint);
        }
        results
    }

    /// `_search_with_rg`
    fn content_with_ripgrep(&self, program: &str, search: Search<'_>, root: &str) -> Results {
        let Search {
            pattern,
            page,
            show,
            context,
            ..
        } = search;
        let mut options = vec!["--line-number", "--no-heading", "--with-filename"];
        if show == Show::Lines {
            // One line can have many megabytes.
            options.extend(["--max-columns", "2000", "--max-columns-preview"]);
        }
        let is_multiline = spans_lines(pattern);
        if is_multiline {
            options.push("--multiline");
        }
        if let Some(lines) = context {
            options.extend(["-C", lines]);
        }
        if let Some(glob) = search.file_glob {
            options.extend(["--glob", glob]);
        }
        options.extend(show.option());
        options.extend(["-e", pattern]);
        let rows = Rows {
            most: fetched(page, context.is_some()),
            limit: MINUTE,
            with_messages: true,
            mark: if show == Show::Files { FILE_MARK } else { "" },
        };
        let finished = self.ripgrep(program, &options, &[root], rows);
        let mut results = content_results(
            &finished,
            show,
            page,
            context.is_some(),
            is_multiline.then_some(MULTILINE),
        );
        if !is_multiline && context.is_none() {
            self.show_matches(&mut results, pattern, program);
        }
        results
    }

    /// `_window_long_matches`: the first 500 characters of a long line rarely have the match. Ripgrep says where it is in the
    /// file, and the answer shows the text around it.
    fn show_matches(&self, results: &mut Results, pattern: &str, program: &str) {
        let long = results
            .matches
            .iter_mut()
            .filter(|found| length(&found.content) >= PREVIEW_CHARS);
        for found in long.take(WINDOWS) {
            let path = escaped(&found.path);
            let options = [
                "-n",
                "-o",
                "-b",
                "-E",
                "none",
                "--max-columns",
                "64",
                "-e",
                pattern,
            ];
            let places = self.ripgrep(
                program,
                &options,
                &[&path],
                Rows::without_messages(usize::MAX),
            );
            let start = format!("{}:", found.line);
            let place = places
                .output
                .split('\n')
                .find_map(|line| line.strip_prefix(&start))
                .and_then(|line| line.split(':').next()?.parse::<u64>().ok());
            let window = place.and_then(|place| {
                let from = place.saturating_sub(SPAN as u64);
                let bytes = read_part(&join(self.shell_folder(), &path), from, 2 * SPAN)?;
                window(&bytes, usize::try_from(place - from).ok()?)
            });
            if let Some(window) = window {
                found.content = window;
            }
        }
    }

    /// `_zero_match_probe`: what is near to the search, for a search without a result.
    fn hint_for_nothing(&self, program: &str, search: Search<'_>, root: &str) -> Option<String> {
        let pruned = pruned();
        let glob = search
            .file_glob
            .map_or_else(Vec::new, |glob| vec!["--glob", glob]);
        // The last pattern that fits a file counts, so the ones that leave out a folder come after the one of the model.
        let count = |options: &[&str], pruned: &[&str]| {
            let options = [
                options,
                &["--count-matches"],
                &glob,
                pruned,
                &["-e", search.pattern],
            ]
            .concat();
            let finished = self.ripgrep(program, &options, &[root], Rows::without_messages(50));
            let files: Vec<(String, u64)> = lines(strip(&finished.output))
                .filter_map(count_of)
                .collect();
            let total: u64 = files.iter().map(|(_, count)| count).sum();
            (total > 0).then(|| {
                let more = files.len().saturating_sub(5);
                let more = if more > 0 {
                    format!(" (+{more} more)")
                } else {
                    String::new()
                };
                let paths: Vec<&str> = files
                    .iter()
                    .take(5)
                    .map(|(path, _)| path.as_str())
                    .collect();
                (total, files.len(), paths.join(", ") + &more)
            })
        };
        if let Some((total, files, paths)) = count(&["-i"], &[]) {
            return Some(format!(
                "0 exact matches, but {total} case-insensitive match(es) in {files} file(s): {paths} — the pattern's casing \
                 may be wrong."
            ));
        }
        let pruned: Vec<&str> = pruned.iter().map(String::as_str).collect();
        if let Some((total, files, paths)) = count(&["--hidden", "--no-ignore"], &pruned) {
            return Some(format!(
                "0 matches in visible files, but {total} match(es) in {files} hidden or gitignored file(s): {paths} — these \
                 are excluded by default."
            ));
        }
        if !search.pattern.contains(|ch| r".[](){}?*+^$\|".contains(ch)) {
            return None;
        }
        let (total, files, paths) = count(&["-F"], &[])?;
        Some(format!(
            "0 regex matches, but {total} literal match(es) in {files} file(s): {paths} — the pattern contains regex \
             metacharacters that likely need escaping (or pass a simpler substring)."
        ))
    }

    /// `hidden_match_counts`: the count of lines in each file, also in the hidden ones and the ones that git ignores. Nothing
    /// if there are too many.
    pub(crate) fn count_everywhere(
        &self,
        pattern: &str,
        path: &str,
        file_glob: Option<&str>,
    ) -> Option<HashMap<String, u64>> {
        const MOST: usize = 1000;
        let program = self.find_ripgrep()?;
        let pruned = pruned();
        let mut options = vec!["--hidden", "--no-ignore", "--count", "--with-filename"];
        if let Some(glob) = file_glob {
            options.extend(["--glob", glob]);
        }
        options.extend(pruned.iter().map(String::as_str));
        options.extend(["-e", pattern]);
        let root = self.places.expand(path);
        let finished = self.ripgrep(&program, &options, &[&root], Rows::without_messages(MOST));
        if !matches!(finished.code, 0 | 1) || lines(&finished.output).count() >= MOST {
            return None;
        }
        Some(lines(&finished.output).filter_map(count_of).collect())
    }

    /// `_search_with_grep` and `_search_with_grep_pruned`
    fn content_with_grep(&self, search: Search<'_>, root: &str) -> Results {
        let Search {
            page,
            show,
            context,
            ..
        } = search;
        // `grep` has no `(?i)` inside of a pattern.
        let (pattern, case) = match search.pattern.strip_prefix("(?i)") {
            Some(pattern) => (pattern, " -i"),
            None => (search.pattern, ""),
        };
        let mut options = case.to_owned();
        if let Some(lines) = context {
            options.extend([" -C ", lines]);
        }
        // `--exclude-dir` counts for each part of the root too, so `grep` finds nothing below a hidden folder. `find` leaves
        // out only what is below the root.
        let is_hidden = self.is_below_hidden(root);
        if let Some(glob) = search.file_glob.filter(|_| !is_hidden) {
            options.extend([" --include ", &quote(glob)]);
        }
        if let Some(option) = show.option() {
            options.extend([" ", option]);
        }
        let pattern = quote(pattern);
        let command = if is_hidden {
            let quoted = quote(root);
            let glob = search
                .file_glob
                .map_or_else(String::new, |glob| format!(" -name {}", quote(glob)));
            format!(
                "find -H {quoted} {} -o -type f{glob} -exec grep -nHE{options} -e {pattern} -- {{}} +",
                without_hidden(std::slice::from_ref(&quoted))
            )
        } else {
            let whole = if is_absolute(root) {
                quote(root)
            } else {
                // The folder `.` starts with a dot too.
                match root.strip_prefix("./").unwrap_or(root) {
                    "" | "." => "\"$PWD\"".to_owned(),
                    root => format!("\"$PWD\"/{}", quote(root)),
                }
            };
            format!("grep -rnHE --exclude-dir='.*'{options} -e {pattern} -- {whole}")
        };
        let cut = if show == Show::Lines {
            " | cut -c1-2000"
        } else {
            ""
        };
        let mark = if show == Show::Files {
            format!(
                " | while IFS= read -r row || [ -n \"$row\" ]; do printf '%s%s\\n' '{FILE_MARK}' \"$row\"; done"
            )
        } else {
            String::new()
        };
        let command = format!(
            "set -o pipefail; {command} | head -n {}{cut}{mark}",
            fetched(page, context.is_some())
        );
        content_results(
            &self.shell(&command, self.shell_folder(), MINUTE),
            show,
            page,
            context.is_some(),
            None,
        )
    }
}

impl Show {
    fn option(self) -> Option<&'static str> {
        match self {
            Self::Lines => None,
            Self::Files => Some("-l"),
            Self::Counts => Some("-c"),
        }
    }
}

/// The lines around a match have lines with `--` between them.
fn fetched(page: Page, has_context: bool) -> usize {
    page.fetched()
        .saturating_add(if has_context { 200 } else { 0 })
}

/// The globs that leave out the heavy folders. A glob counts from each root, so one of the two forms is for the root.
fn pruned() -> Vec<String> {
    HEAVY_FOLDERS
        .iter()
        .flat_map(|name| [format!("!{name}/**"), format!("!**/{name}/**")])
        .flat_map(|glob| ["--glob".to_owned(), glob])
        .collect()
}

/// `path:count`, or only the count in a search of one file
fn count_of(line: &str) -> Option<(String, u64)> {
    let (path, count) = line.rsplit_once(':').unwrap_or(("", line));
    Some((path.to_owned(), count.parse().ok()?))
}

fn read_part(path: &str, from: u64, most: usize) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(os(path)).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(most as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// `_match_window`: the text around the match at `place`. Nothing if the line is short, or if this is no text.
fn window(bytes: &[u8], place: usize) -> Option<String> {
    let (before, after) = bytes.split_at_checked(place)?;
    let start = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let end = after.iter().position(|byte| *byte == b'\n');
    let before = without_broken(&before[start..]);
    let after = without_broken(&after[..end.unwrap_or(after.len())]);
    let is_whole = (start > 0 || place < SPAN) && (end.is_some() || bytes.len() < 2 * SPAN);
    if before.contains('\0')
        || after.contains('\0')
        || is_whole && length(&before) + length(after.trim_end_matches('\r')) <= PREVIEW_CHARS
    {
        return None;
    }
    let count = length(&before);
    let is_cut = count > HALF || start == 0 && place == SPAN;
    let before: String = before.chars().skip(count.saturating_sub(HALF)).collect();
    let after = first_chars(&after, 2 * HALF - count.min(HALF));
    Some(format!(
        "{}{before}{after}...",
        if is_cut { "..." } else { "" }
    ))
}

/// `bytes.decode("utf-8", "ignore")`: the part starts or ends inside of a character.
fn without_broken(bytes: &[u8]) -> String {
    bytes.utf8_chunks().map(|chunk| chunk.valid()).collect()
}
