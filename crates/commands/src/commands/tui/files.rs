//! What a terminal offers for a path, and after `@`: files, folders, profiles and the sources of plugins.

use std::{collections::HashSet, fs, io, path::Path};

use serde_json::{Value, json};

use super::{
    super::{
        loose::to_text,
        step::{Step, each, except, is_a, new, read, read_each},
    },
    paths::{join, normal, relative, split},
};
use crate::{
    python::strip,
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_complete:_path_completion_items",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let word: String = call.get("word")?;
            let root: String = call.get("root")?;
            let is_local: bool = call.get("local")?;
            let chat: Option<String> = call.get("session_key")?;
            is_ours(is_local, &root).then_some(())?;
            let folder = Folder {
                any,
                root,
                chat,
                is_local,
            };
            folder.offers(&word).await
        }
    ),
    function!(
        "tui_gateway.methods_complete:_plugin_reference_items",
        |call| {
            let any = Live::name(
                &call,
                "agent.context_references:get_context_reference_providers",
            );
            let (kind, word): (String, String) = (call.get("pfx")?, call.get("qval")?);
            let found = except(of_plugin(&any, &kind, &word).await);
            found.map(Result::unwrap_or_default)
        }
    ),
    function!("tui_gateway.methods_complete:_dir_listing_items", |call| {
        let any = Live::name(&call, "tui_gateway.server:__dict__");
        let word: String = call.get("word")?;
        let path: String = call.get("path_part")?;
        let root: String = call.get("root")?;
        let kind: String = call.get("prefix_tag")?;
        let is_context: bool = call.get("is_context")?;
        let is_local: bool = call.get::<Option<bool>>("local")??;
        let chat: Option<String> = call.get("session_key")?;
        is_ours(is_local, &root).then_some(())?;
        let folder = Folder {
            any,
            root,
            chat,
            is_local,
        };
        folder.listed(&word, &path, &kind, is_context).await
    }),
    function!(
        "tui_gateway.methods_complete:_fuzzy_basename_items",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let root: String = call.get("root")?;
            let name: String = call.get("path_part")?;
            let kind: String = call.get("prefix_tag")?;
            is_ours(true, &root).then_some(())?;
            let folder = Folder {
                any,
                root,
                chat: None,
                is_local: true,
            };
            folder.found(&name, &kind).await
        }
    ),
    function!(
        "tui_gateway.methods_complete:_profile_mention_items",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let start: String = call.get("prefix")?;
            profiles(&any, &start).await
        }
    ),
    function!("tui_gateway.methods_complete:_at_root_items", |call| {
        let any = Live::name(&call, "tui_gateway.server:__dict__");
        after_at(&any).await
    }),
    function!(
        "tui_gateway.methods_complete_helpers:_list_repo_files",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let root: String = call.get("root")?;
            is_ours(true, &root).then_some(())?;
            files_of(&any, &root).await
        }
    ),
    function!(
        "tui_gateway.methods_complete_helpers:_git_repo_files",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let root: String = call.get("root")?;
            is_ours(true, &root).then_some(())?;
            async { call.give_all(of_git(&any, &root).await?).await }.await
        }
    ),
    function!(
        "tui_gateway.methods_complete_helpers:_walk_repo_files",
        |call| {
            let root: String = call.get("root")?;
            is_ours(true, &root).then_some(())?;
            call.give_all(walked(&root, usize::MAX)).await
        }
    ),
    function!(
        "tui_gateway.methods_complete_helpers:_fuzzy_basename_rank",
        |call| {
            let name: String = call.get("name")?;
            let query: String = call.get("query")?;
            Step::Ok(rank(&name, &query).map(|rank| json!(Tuple { items: rank })))
        }
    ),
    function!(
        "tui_gateway.methods_complete_helpers:_abs_completion_prefix_exists",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let path: String = call.get("path_part")?;
            is_ours(true, &path).then_some(())?;
            async { Step::Ok(starts_a_name(&expanded(&any, &path).await?)) }.await
        }
    ),
    function!(
        "tui_gateway.session_workdir:_normalize_completion_path",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:__dict__");
            let path: String = call.get("path_part")?;
            cfg!(unix).then_some(())?;
            expanded(&any, &path).await
        }
    ),
];

/// The most lines of an offer.
const MOST: usize = 30;

/// Folders that nobody searches: the data of tools, and the results of a build.
const SKIPPED: [&str; 15] = [
    ".git",
    ".hg",
    ".svn",
    ".next",
    ".cache",
    ".venv",
    "venv",
    "node_modules",
    "__pycache__",
    "dist",
    "build",
    "target",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
];

/// Whether Rust can read the folder. The rules for paths of Windows, and a path that depends on the folder of the
/// Python process, stay in Python.
fn is_ours(is_local: bool, root: &str) -> bool {
    cfg!(unix) && (!is_local || root.starts_with('/'))
}

/// It is `tui_gateway.methods_complete:_item` of Hermes.
fn item(text: &str, note: &str, display: &str) -> Value {
    json!({"text": text, "display": display, "meta": note})
}

/// A folder of a chat, on this computer or behind the terminal of another one.
/// What a plugin offers after its own word, such as `@issue:`. It is `None` if no plugin has this word.
async fn of_plugin(any: &Live<'_>, kind: &str, word: &str) -> Step<Option<Vec<Value>>> {
    let all = any.part_of("", ()).await?;
    let Some(source) = all.make("get", [kind]).await? else {
        return Ok(None);
    };
    let search = source.later_named("autocomplete", [word], json!({"limit": 20}));
    let search = search.await?;
    let run = any.other("asyncio:run");
    let running: Value = any.function("asyncio:_get_running_loop", ()).await?;
    let found = if running.is_null() {
        run.part_of("", [search]).await?
    } else {
        // A loop runs in this thread, and a second one needs its own thread.
        let threads = any.other("concurrent.futures:ThreadPoolExecutor");
        let threads = threads
            .part_of_named("", (), json!({"max_workers": 1}))
            .await?;
        let context = any
            .other("contextvars:copy_context")
            .part_of("", ())
            .await?;
        let args = (context.part("run").await?, run, search);
        let done = match threads.later("submit", args).await? {
            Some(task) => task.part_of("result", ()).await,
            None => Err(HermesError::new("builtins:RuntimeError", "no thread")),
        };
        threads.call::<Value>("shutdown", ()).await?;
        done?
    };
    let fields = any.other("operator:attrgetter");
    let fields = fields.part_of("", ["text", "display", "meta"]).await?;
    let found: Vec<Tuple<(Value, Value, Value)>> = each(&fields, found).await?.field("").await?;
    let rows = found.into_iter().map(|Tuple { items }| {
        let (text, display, meta) = items;
        let text = format!("@{kind}:{}", to_text(&text));
        json!({"text": text, "display": display, "meta": meta})
    });
    Ok(Some(rows.collect()))
}

struct Folder<'a> {
    any: Live<'a>,
    root: String,
    chat: Option<String>,
    is_local: bool,
}

impl Folder<'_> {
    async fn offers(&self, word: &str) -> Step<Vec<Value>> {
        let after_the_at = word.strip_prefix('@');
        let query = after_the_at.unwrap_or(word);
        let is_context = after_the_at.is_some();
        if is_context && query.is_empty() {
            return after_at(&self.any).await;
        }
        let two_parts = query.split_once(':').filter(|_| is_context);
        let own_kinds = ["file", "folder", "url", "git", "diff", "staged"];
        if let Some((kind, rest)) = two_parts
            && !own_kinds.contains(&kind)
        {
            let of_plugin = self
                .any
                .function("tui_gateway.server:_plugin_reference_items", (kind, rest));
            let of_plugin: Option<Vec<Value>> = of_plugin.await?;
            if let Some(of_plugin) = of_plugin {
                return Ok(of_plugin);
            }
        }
        let is_files = |kind: &str| kind == "file" || kind == "folder";
        let (kind, mut path) = match two_parts {
            Some((kind, path)) if is_files(kind) => (kind, path),
            None if is_context && is_files(query) => (query, ""),
            _ => ("", query),
        };
        // `@/name` can mean a name in this folder.
        if is_context
            && self.is_local
            && path.starts_with('/')
            && !path.starts_with("//")
            && !starts_a_name(&expanded(&self.any, path).await?)
        {
            path = path.trim_start_matches('/');
        }
        let is_name = is_context && !path.is_empty() && !path.contains('/');
        let is_search =
            self.is_local && is_name && strip(path).chars().count() >= 2 && kind != "folder";
        let mut items = if is_search {
            self.found(path, kind).await?
        } else {
            self.listed(word, path, kind, is_context).await?
        };
        if is_name && kind.is_empty() {
            let of_profiles = profiles(&self.any, path).await?;
            items.splice(..0, of_profiles);
        }
        Ok(items)
    }

    /// The names in the folder of the path that start as the typed one.
    async fn listed(
        &self,
        word: &str,
        path: &str,
        kind: &str,
        is_context: bool,
    ) -> Step<Vec<Value>> {
        let path = if self.is_local {
            expanded(&self.any, path).await?
        } else {
            path.to_owned()
        };
        let (folder, typed) = match path.as_str() {
            "" | "." => (".", ""),
            path if path.ends_with('/') => (path, ""),
            path => split(path),
        };
        let folder = if folder.is_empty() { "." } else { folder };
        let folder = if folder.starts_with(['/', '~']) {
            normal(folder)
        } else {
            normal(&join(&self.root, folder))
        };
        let home = if !is_context && word.starts_with('~') {
            Some(if self.is_local {
                self.any.function("os.path:expanduser", ["~"]).await?
            } else {
                "~".to_owned()
            })
        } else {
            None
        };
        let typed = typed.to_lowercase();
        let mut items = Vec::new();
        for (name, is_folder) in self.names(&folder).await? {
            if !name.to_lowercase().starts_with(&typed)
                || is_context
                    && (SKIPPED.contains(&name.as_str())
                        || kind.is_empty() && name.starts_with('.'))
            {
                continue;
            }
            let full = join(&folder, &name);
            let is_folder = is_folder.unwrap_or_else(|| Path::new(&full).is_dir());
            if !kind.is_empty() && (kind == "folder") != is_folder {
                continue;
            }
            let end = if is_folder { "/" } else { "" };
            let text = if is_context {
                let kind = match kind {
                    "" if is_folder => "folder",
                    "" => "file",
                    kind => kind,
                };
                let way = self.way(&full, &self.root).await?;
                format!("@{kind}:{way}{end}")
            } else if let Some(home) = &home {
                format!("~/{}{end}", self.way(&full, home).await?)
            } else {
                let start = if word.starts_with("./") { "./" } else { "" };
                format!("{start}{}{end}", self.way(&full, &self.root).await?)
            };
            let note = if is_folder { "dir" } else { "" };
            items.push(item(&text, note, &format!("{name}{end}")));
            if items.len() >= MOST {
                break;
            }
        }
        Ok(items)
    }

    /// The sorted names in a folder, and for another computer whether each is a folder.
    async fn names(&self, folder: &str) -> Step<Vec<(String, Option<bool>)>> {
        if !self.is_local {
            let names = "tui_gateway.server:_backend_dir_entries";
            let names: Vec<Tuple<(String, bool)>> =
                self.any.function(names, (folder, &self.chat)).await?;
            let names = names.into_iter().map(|name| name.items);
            return Ok(names
                .map(|(name, is_folder)| (name, Some(is_folder)))
                .collect());
        }
        if !folder.starts_with('/') || !Path::new(folder).is_dir() {
            return Ok(Vec::new());
        }
        let mut names = names_in(folder).map_err(|error| HermesError::os(&error))?;
        names.sort_unstable();
        Ok(names.into_iter().map(|name| (name, None)).collect())
    }

    async fn way(&self, path: &str, start: &str) -> Step<String> {
        match relative(path, start) {
            Some(way) => Ok(way),
            // It depends on the folder of the Python process.
            None => self.any.function("posixpath:relpath", (path, start)).await,
        }
    }

    /// The files and folders of the whole repository whose name fits to the typed one, the best first.
    async fn found(&self, name: &str, kind: &str) -> Step<Vec<Value>> {
        let mut found = Found {
            name: name.to_owned(),
            seen: HashSet::new(),
            hits: Vec::new(),
        };
        // The list of all files has a limit, so the names of this folder come first.
        for name in names_in(&self.root).unwrap_or_default() {
            if !SKIPPED.contains(&name.as_str()) {
                let is_folder = Path::new(&self.root).join(&name).is_dir();
                found.consider(&name, is_folder);
            }
        }
        let list = "tui_gateway.server:_list_repo_files";
        let files: Vec<String> = self.any.function(list, [&self.root]).await?;
        let mut folders = HashSet::new();
        for file in &files {
            found.consider(file, false);
            let mut folder = split(file).0;
            while !folder.is_empty() && folders.insert(folder) {
                found.consider(folder, true);
                folder = split(folder).0;
            }
        }
        Ok(found.best(if kind.is_empty() { "file" } else { kind }))
    }
}

/// The files and the folders whose name fits.
struct Found {
    name: String,
    seen: HashSet<String>,
    hits: Vec<Hit>,
}

struct Hit {
    rank: (u8, usize),
    path: String,
    is_folder: bool,
}

impl Found {
    fn consider(&mut self, path: &str, is_folder: bool) {
        let name = split(path).1;
        let is_hidden = name.starts_with('.') && !self.name.starts_with('.');
        if is_hidden || self.seen.contains(path) {
            return;
        }
        if let Some(rank) = rank(name, &self.name) {
            self.seen.insert(path.to_owned());
            self.hits.push(Hit {
                rank,
                path: path.to_owned(),
                is_folder,
            });
        }
    }

    fn best(mut self, kind: &str) -> Vec<Value> {
        self.hits.sort_by_cached_key(|hit| {
            let length = hit.path.chars().count();
            (hit.rank, !hit.is_folder, length, hit.path.clone())
        });
        let best = self.hits.iter().take(MOST).map(|hit| {
            let (folder, name) = split(&hit.path);
            if hit.is_folder {
                item(
                    &format!("@folder:{}/", hit.path),
                    "dir",
                    &format!("{name}/"),
                )
            } else {
                item(&format!("@{kind}:{}", hit.path), folder, name)
            }
        });
        best.collect()
    }
}

/// How well a name fits, the smallest first: the same name, its start, the start of a word in it, a part of it, or the
/// typed letters in their order.
fn rank(name: &str, typed: &str) -> Option<(u8, usize)> {
    let length = name.chars().count();
    if typed.is_empty() {
        return Some((3, length));
    }
    let (small, typed) = (name.to_lowercase(), typed.to_lowercase());
    let rank = if small == typed {
        0
    } else if small.starts_with(&typed) {
        1
    } else if words_of(name).any(|word| word.to_lowercase().starts_with(&typed)) {
        2
    } else if small.contains(&typed) {
        3
    } else {
        let mut letters = small.chars();
        let is_there = typed
            .chars()
            .all(|typed| letters.any(|letter| letter == typed));
        is_there.then_some(4)?
    };
    Some((rank, length))
}

/// The words of a name such as `appChrome.tsx`. A word starts after `-`, `_` and `.`, and at a capital letter after a
/// small one.
fn words_of(name: &str) -> impl Iterator<Item = &str> {
    name.split(['-', '_', '.']).flat_map(|part| {
        let mut before = None;
        let mut starts: Vec<usize> = vec![0];
        for (at, letter) in part.char_indices() {
            if letter.is_uppercase() && before.is_some_and(|before: char| !before.is_uppercase()) {
                starts.push(at);
            }
            before = Some(letter);
        }
        starts.push(part.len());
        let words = starts.windows(2).map(|ends| &part[ends[0]..ends[1]]);
        words.collect::<Vec<_>>()
    })
}

/// A path as this computer knows it: with the folder of the person, and with a drive of Windows under `/mnt`.
async fn expanded(any: &Live<'_>, path: &str) -> Step<String> {
    let path: String = if path.starts_with('~') {
        any.function("os.path:expanduser", [path]).await?
    } else {
        path.to_owned()
    };
    let with_slashes = path.replace('\\', "/");
    let mut letters = with_slashes.chars();
    if let (Some(drive), Some(':'), Some('/')) = (letters.next(), letters.next(), letters.next())
        && drive.is_alphabetic()
    {
        return Ok(format!(
            "/mnt/{}/{}",
            drive.to_lowercase(),
            letters.as_str()
        ));
    }
    Ok(path)
}

/// Whether the path from `/` is there, or a name in its folder starts with its last part.
fn starts_a_name(path: &str) -> bool {
    let (folder, name) = split(path.trim_end_matches('/'));
    let folder = if folder.is_empty() { "/" } else { folder };
    if !Path::new(folder).is_dir() {
        return false;
    }
    if name.is_empty() || path.ends_with('/') {
        return Path::new(path).is_dir();
    }
    let start = name.to_lowercase();
    names_in(folder).is_ok_and(|names| {
        names
            .iter()
            .any(|name| name.to_lowercase().starts_with(&start))
    })
}

/// The names in a folder. A name that is no text is left out, because no answer can hold it.
fn names_in(folder: &str) -> io::Result<Vec<String>> {
    let names = fs::read_dir(folder)?.map(|entry| Ok(entry?.file_name().into_string().ok()));
    names.filter_map(Result::transpose).collect()
}

/// The files of the repository, or of the folder without one. The list holds for some seconds, while a person types.
async fn files_of(any: &Live<'_>, root: &str) -> Step<Vec<String>> {
    let known = any.other("tui_gateway.server:_fuzzy_cache");
    let longest: f64 = any
        .other("tui_gateway.server:_FUZZY_CACHE_TTL_S")
        .field("")
        .await?;
    let now: f64 = any.function("time:monotonic", ()).await?;
    let old: Option<Tuple<(f64, Vec<String>)>> = known.call("get", [root]).await?;
    if let Some(Tuple { items: (at, files) }) = old
        && now - at < longest
    {
        return Ok(files);
    }
    let most: usize = any
        .other("tui_gateway.server:_FUZZY_CACHE_MAX_FILES")
        .field("")
        .await?;
    let mut files = of_git(any, root).await?;
    files.truncate(most);
    if files.is_empty() {
        files = walked(root, most);
    }
    // Another root that nobody asks for again must not stay in the memory.
    let roots: Vec<String> = any.function("builtins:list", [&known]).await?;
    for old in roots {
        let at = match known.make("get", [&old]).await? {
            Some(old) => old.value(0).await?,
            None => now,
        };
        if now - at >= longest {
            let _files: Option<Live<'_>> = known.make("pop", (&old, Value::Null)).await?;
        }
    }
    let entry = Tuple {
        items: (now, &files),
    };
    known.call::<()>("__setitem__", (root, entry)).await?;
    Ok(files)
}

/// The files that Git knows, and the new ones that it does not ignore. Those outside the folder are left out.
async fn of_git(any: &Live<'_>, root: &str) -> Step<Vec<String>> {
    let git = any.other("hermes_platform.resolver.git:resolve_usable_git");
    if git.make("", ()).await?.is_none() {
        return Ok(Vec::new());
    }
    let ways = "hermes_cli._subprocess_compat:";
    let empty = json!({});
    let named = json!({
        "capture_output": true,
        "timeout": 2.0,
        "check": false,
        "stdin": any.other("subprocess:DEVNULL"),
        "creationflags": new(&format!("{ways}windows_hide_flags"), (), &empty),
        "env": new(&format!("{ways}noninteractive_git_env"), (), &empty),
        "encoding": "utf-8",
        "errors": "replace",
    });
    let run = async |folder: &str, words: &[&str]| {
        let line: Vec<&str> = ["git", "-C", folder]
            .into_iter()
            .chain(words.iter().copied())
            .collect();
        let done = any
            .other("subprocess:run")
            .part_of_named("", [line], named.clone())
            .await?;
        let end: Tuple<(i64, String)> = read(&done, &["returncode", "stdout"]).await?;
        let (code, text) = end.items;
        Step::Ok((code == 0).then_some(text))
    };
    let asked = async {
        let Some(top) = run(root, &["rev-parse", "--show-toplevel"]).await? else {
            return Ok(None);
        };
        let top = strip(&top).to_owned();
        let words = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ];
        let files = run(&top, &words).await?;
        Ok(files.map(|files| (top, files)))
    };
    let (top, files) = match except(asked.await)? {
        Ok(Some(found)) => found,
        Ok(None) => return Ok(Vec::new()),
        Err(error) => {
            let known = ["builtins:OSError", "subprocess:TimeoutExpired"];
            return if is_a(any, &error, &known).await? {
                Ok(Vec::new())
            } else {
                Err(error)
            };
        }
    };
    let ways = files.split('\0').filter(|file| !file.is_empty());
    let ways = ways.filter_map(|file| relative(&join(&top, file), root));
    Ok(ways.filter(|way| !way.starts_with("../")).collect())
}

/// The files of a folder and its folders, without those that nobody searches. A link to a folder is not followed.
fn walked(root: &str, most: usize) -> Vec<String> {
    let mut files = Vec::new();
    let mut open = vec![String::new()];
    while let Some(way) = open.pop() {
        // A folder that nobody may read has no files, as in `os.walk`.
        let Ok(entries) = fs::read_dir(Path::new(root).join(&way)) else {
            continue;
        };
        let mut folders = Vec::new();
        for entry in entries.map_while(Result::ok) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = join(&way, &name);
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            if !entry.path().is_dir() {
                files.push(path);
                if files.len() >= most {
                    return files;
                }
            } else if !is_link && !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                folders.push(path);
            }
        }
        open.extend(folders.into_iter().rev());
    }
    files
}

/// The profiles whose name starts as the typed one. A chat with more than one agent sends `@profile` to that profile.
/// The first profile has the name `hermes` too, when no other has it.
async fn profiles(any: &Live<'_>, start: &str) -> Step<Vec<Value>> {
    let start = start.to_lowercase();
    let read = async {
        let known = any.other("hermes_cli.profiles:list_profiles");
        // To count the skills of each profile takes too long for one typed letter.
        let known = known
            .part_of_named("", (), json!({"lazy_skill_count": true}))
            .await?;
        let known: Vec<Tuple<(Option<String>, Option<String>)>> =
            read_each(&known, &["name", "description"]).await?;
        let only: Option<String> = any
            .function("hermes_cli.isolated_scope:isolated_launch_profile", ())
            .await?;
        let known = known.into_iter().map(|profile| profile.items);
        let known = known.filter(|(name, _)| only.is_none() || *name == only);
        let mut items = Vec::new();
        let mut has_hermes = only.is_some();
        for (name, about) in known {
            let name = name.unwrap_or_default();
            let name = strip(&name);
            let small = name.to_lowercase();
            has_hermes |= small == "hermes";
            if !name.is_empty() && small.starts_with(&start) {
                let about = about.unwrap_or_default();
                let about = Some(strip(&about)).filter(|about| !about.is_empty());
                let text = format!("@{name}");
                items.push(item(&text, about.unwrap_or("agent profile"), &text));
            }
        }
        if !has_hermes && "hermes".starts_with(&start) {
            items.push(item("@hermes", "agent profile (primary)", "@hermes"));
        }
        Step::Ok(items)
    };
    Ok(except(read.await)?.unwrap_or_default())
}

/// The offer after `@` alone.
async fn after_at(any: &Live<'_>) -> Step<Vec<Value>> {
    let kinds = [
        ("@diff", "git diff"),
        ("@staged", "staged diff"),
        ("@file:", "attach file"),
        ("@folder:", "attach folder"),
        ("@url:", "fetch url"),
        ("@git:", "git log"),
    ];
    let mut items: Vec<Value> = kinds
        .iter()
        .map(|(text, note)| item(text, note, text))
        .collect();
    items.extend(profiles(any, "").await?);
    let of_plugins = async {
        let known = any.other("agent.context_references:get_context_reference_providers");
        let known = known.part_of("", ()).await?;
        let mut names: Vec<String> = any.function("builtins:list", [&known]).await?;
        names.sort_unstable();
        let mut items = Vec::new();
        for name in names {
            let about: Option<String> = known
                .part_of("get", [&name])
                .await?
                .field("description")
                .await?;
            let about = about.filter(|about| !about.is_empty());
            let text = format!("@{name}:");
            items.push(item(
                &text,
                &about.unwrap_or_else(|| format!("plugin: {name}")),
                &text,
            ));
        }
        Step::Ok(items)
    };
    items.extend(except(of_plugins.await)?.unwrap_or_default());
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_fits_as_in_hermes() {
        for (name, typed, expected) in [
            ("readme.md", "README.md", Some(0)),
            ("readme.md", "read", Some(1)),
            ("appChrome.tsx", "chrome", Some(2)),
            ("my-file_name.rs", "name", Some(2)),
            ("appChrome.tsx", "hrom", Some(3)),
            ("appChrome.tsx", "act", Some(4)),
            ("HTTPServer", "server", Some(3)),
            ("appChrome.tsx", "zz", None),
            ("a", "", Some(3)),
        ] {
            assert_eq!(
                rank(name, typed).map(|rank| rank.0),
                expected,
                "{name} {typed}"
            );
        }
    }

    #[test]
    fn a_folder_without_git_is_walked() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        for name in ["src/deep", "node_modules/x", ".hidden"] {
            fs::create_dir_all(folder.path().join(name))?;
        }
        for name in [
            "a.py",
            ".env",
            "src/b.py",
            "src/deep/c.py",
            "node_modules/x/d.js",
            ".hidden/e",
        ] {
            fs::write(folder.path().join(name), "")?;
        }
        let root = folder.path().to_str().unwrap_or_default();
        let mut files = walked(root, usize::MAX);
        files.sort_unstable();
        assert_eq!(files, [".env", "a.py", "src/b.py", "src/deep/c.py"]);
        assert_eq!(walked(root, 1).len(), 1);
        Ok(())
    }
}
