//! User skill locks enforced on the terminal tool.
//!
//! Ported from `tools/skill_lock.py`, `tools/skill_usage.py`, and `agent/skill_utils.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use ferrmes_yaml::Yaml;
use regex::Regex;
use serde_json::Value;

use crate::host::Host;
use crate::paths::{normal, real, tidy};
use crate::text::{Pattern, python_strip, shlex_tokens};

const RECORD_REFUSAL: &str = "skills/.usage.json holds the user's skill locks, so the agent \
    cannot change it while any skill is locked.";
const UNLOCK_REFUSAL: &str = "Only the user can unlock a skill. Ask them to run \
    `hermes curator unlock <skill>` themselves or use the lock switch in Desktop.";

const EXCLUDED_SKILL_DIRS: &[&str] = &[
    ".git",
    ".github",
    ".hub",
    ".archive",
    ".curator_backups",
    ".locks",
    ".hermes-dist",
    ".venv",
    "venv",
    "node_modules",
    "site-packages",
    "__pycache__",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
];
const SKILL_SUPPORT_DIRS: &[&str] = &["references", "templates", "assets", "scripts"];

/// Verbs whose every path operand is written (or removed/renamed).
const WRITES_EVERY_OPERAND: &[&str] = &[
    "rm", "rmdir", "unlink", "truncate", "shred", "touch", "chmod", "chown", "chgrp", "chattr",
    "setfacl", "mkdir", "mv", "patch", "dos2unix", "unix2dos", "xattr", "ed", "ex", "vi", "vim",
    "nvim", "nano", "emacs",
];
/// Verbs that write only to their last operand (the destination).
const WRITES_LAST_OPERAND: &[&str] = &["cp", "install", "ln", "rsync", "scp"];
/// Verbs that reach into a directory operand recursively, so an ancestor of a locked skill counts.
const RECURSIVE: &[&str] = &[
    "rm", "mv", "chmod", "chown", "chgrp", "chattr", "setfacl", "rsync", "find",
];
const INPLACE_EDITORS: &[&str] = &["sed", "perl", "ruby"];
const GIT_MUTATIONS: &[&str] = &[
    "add",
    "am",
    "apply",
    "checkout",
    "clean",
    "commit",
    "merge",
    "mv",
    "pull",
    "rebase",
    "reset",
    "restore",
    "revert",
    "rm",
    "stash",
    "switch",
    "cherry-pick",
];
const WRAPPERS: &[&str] = &[
    "sudo", "env", "command", "builtin", "exec", "nohup", "setsid", "time", "nice", "xargs",
];
const XARGS_OPTIONS_WITH_ARG: &[&str] = &["-n", "-I", "-L", "-P", "-d", "-E", "-s", "-a"];

static INTERPRETERS: Pattern = Pattern::new(
    r"^(?:python[0-9.]*|node|nodejs|deno|bun|ruby|perl|php|bash|sh|zsh|dash|ksh|pwsh|powershell)$",
);
static WRITEISH_CODE: Pattern = Pattern::new(concat!(
    r"(?i)open\s*\([^)]*['\x22][rbt]*[wax+][^'\x22]*['\x22]|\.write(?:_text|_bytes|lines)?\s*\(|",
    r"\b(?:unlink|rmtree|removedirs|remove|rmdir|rename|truncate|chmod|chown|mkdir|makedirs|symlink|",
    r"copyfile|copytree|copy2?|move|touch)\s*\(|\bos\.replace\s*\(|\.replace\s*\(\s*(?:Path|['\x22]/)|",
    r"(?:write|append)File(?:Sync)?|(?:rm|unlink|rename|mkdir|copyFile|cp)Sync|",
    r"(?:^|[\s;|&])>{1,2}|\bsed\s+-i|\b(?:mv|rm|cp|tee|touch)\s",
));
static VAR_RE: Pattern = Pattern::new(r"\$\{(\w+)\}|\$(\w+)");
static ASSIGNMENT_RE: Pattern = Pattern::new(r"(?s)^([A-Za-z_][A-Za-z0-9_]*)=(.*)$");
static RECURSIVE_COPY_FLAGS: Pattern =
    Pattern::new(r"^(?:-[A-Za-z]*[rRa][A-Za-z]*|--recursive|--archive)$");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ancestor {
    None,
    Skills,
    Any,
}

fn skill_refusal(name: &str) -> String {
    format!(
        "Skill '{name}' is locked by the user, so the agent cannot change it: skill_manage, \
         write_file, patch and terminal all refuse. Don't retry or work around it (no copying it \
         under another name); tell the user what you would change. They can unlock it with \
         `hermes curator unlock {name}` or the lock switch in Desktop."
    )
}

fn unreadable_record_refusal(detail: &str) -> String {
    format!(
        "skills/.usage.json holds the user's skill locks but cannot be read right now ({detail}), \
         so the agent cannot tell which skills are locked and refuses to change any of them. \
         Don't retry or work around it (no copying a skill under another name); tell the user \
         their lock record is damaged — repairing or deleting that file restores the guards."
    )
}

fn hermes_home(host: &Host) -> PathBuf {
    host.variable("HERMES_HOME")
        .filter(|value| !python_strip(value).is_empty())
        .map_or_else(
            || host.hermes_home.clone(),
            |value| host.expand_all(python_strip(&value)),
        )
}

fn skills_dir(host: &Host) -> PathBuf {
    tidy(&hermes_home(host)).join("skills")
}

fn usage_file(host: &Host) -> PathBuf {
    skills_dir(host).join(".usage.json")
}

fn all_skills_dirs(host: &Host) -> Vec<PathBuf> {
    let mut dirs = vec![skills_dir(host)];
    let Some(skills_cfg) = host.config.get("skills") else {
        return dirs;
    };
    let anchor = |raw: &str| {
        let expanded = host.expand_all(raw);
        if expanded.is_absolute() {
            expanded
        } else {
            hermes_home(host).join(expanded)
        }
    };
    if let Some(Yaml::Text(create_dir)) = skills_cfg.get("create_dir") {
        let trimmed = python_strip(create_dir);
        if !trimmed.is_empty() {
            dirs.push(anchor(trimmed));
        }
    }
    if let Some(Yaml::List(external)) = skills_cfg.get("external_dirs") {
        for item in external {
            if let Yaml::Text(entry) = item {
                let trimmed = python_strip(entry);
                if !trimmed.is_empty() {
                    dirs.push(anchor(trimmed));
                }
            }
        }
    }
    dirs
}

fn is_excluded_skill_path(path: &Path) -> bool {
    let components: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if components
        .iter()
        .any(|part| EXCLUDED_SKILL_DIRS.contains(&part.as_str()))
    {
        return true;
    }
    let mut prefix = PathBuf::new();
    let mut parts_iter = path.components().peekable();
    while let Some(comp) = parts_iter.next() {
        let is_last = parts_iter.peek().is_none();
        if !is_last
            && let Component::Normal(name) = comp
            && SKILL_SUPPORT_DIRS.contains(&name.to_string_lossy().as_ref())
            && prefix.join("SKILL.md").exists()
        {
            return true;
        }
        prefix.push(comp.as_os_str());
    }
    false
}

fn collect_skill_mds(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && EXCLUDED_SKILL_DIRS.contains(&name)
            {
                continue;
            }
            collect_skill_mds(&path, out);
        } else if file_type.is_file() && path.file_name().is_some_and(|n| n == "SKILL.md") {
            out.push(path);
        }
    }
}

fn skill_dirs(host: &Host, names: Option<&BTreeSet<String>>) -> Vec<(String, PathBuf)> {
    if names.is_some_and(BTreeSet::is_empty) {
        return Vec::new();
    }
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for base in all_skills_dirs(host) {
        if !base.is_dir() {
            continue;
        }
        let mut skill_mds = Vec::new();
        collect_skill_mds(&base, &mut skill_mds);
        for skill_md in skill_mds {
            let Some(parent) = skill_md.parent() else {
                continue;
            };
            let Some(name) = parent.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if let Some(filter) = names
                && !filter.contains(&name)
            {
                continue;
            }
            if found.contains_key(&name) || is_excluded_skill_path(&skill_md) {
                continue;
            }
            found.insert(name, real(parent));
        }
    }
    found.into_iter().collect()
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn json_is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

fn load_locked_names_strict(host: &Host) -> Result<BTreeSet<String>, String> {
    let path = usage_file(host);
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(err) => return Err(err.to_string()),
        Ok(_) => {}
    }
    let raw = fs::read_to_string(&path).map_err(|err| err.to_string())?;
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let parsed: Value = serde_json::from_str(trimmed).map_err(|err| err.to_string())?;
    let Value::Object(map) = parsed else {
        return Err(format!(
            "{} holds a JSON {}, not an object",
            path.display(),
            json_type_name(&parsed)
        ));
    };
    let mut locked = BTreeSet::new();
    for (name, rec) in map {
        if let Value::Object(fields) = rec
            && fields.get("locked").is_some_and(json_is_truthy)
        {
            locked.insert(name);
        }
    }
    Ok(locked)
}

fn inside(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}

struct GuardContext<'a> {
    host: &'a Host,
    locked: &'a [(String, PathBuf)],
    record: &'a Path,
    skills_roots: &'a [PathBuf],
    skills_root: &'a Path,
}

impl GuardContext<'_> {
    fn hit(&self, path: &Path, ancestor: Ancestor) -> Option<String> {
        let resolved = real(path);
        let is_fs_root = resolved == Path::new("/");
        if resolved == self.record
            || (ancestor == Ancestor::Any && !is_fs_root && inside(self.record, &resolved))
        {
            return Some(RECORD_REFUSAL.to_owned());
        }
        for (name, root) in self.locked {
            if inside(&resolved, root) {
                return Some(skill_refusal(name));
            }
            if ancestor != Ancestor::None
                && !is_fs_root
                && inside(root, &resolved)
                && (ancestor == Ancestor::Any
                    || self.skills_roots.iter().any(|r| inside(&resolved, r)))
            {
                return Some(skill_refusal(name));
            }
        }
        None
    }
}

fn shell_env(host: &Host) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for (k, v) in &host.env {
        env.insert(
            k.to_string_lossy().into_owned(),
            v.to_string_lossy().into_owned(),
        );
    }
    if let Some(home) = host.user_home() {
        env.insert("HOME".to_owned(), home.to_string_lossy().into_owned());
    }
    env.insert(
        "HERMES_HOME".to_owned(),
        hermes_home(host).to_string_lossy().into_owned(),
    );
    env
}

fn substitute_vars(text: &str, env: &BTreeMap<String, String>) -> String {
    let Some(re) = VAR_RE.get() else {
        return text.to_owned();
    };
    re.replace_all(text, |caps: &regex::Captures<'_>| {
        let key = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map_or("", |m| m.as_str());
        env.get(key).cloned().unwrap_or_else(|| {
            caps.get(0)
                .map_or_else(String::new, |m| m.as_str().to_owned())
        })
    })
    .into_owned()
}

fn glob_match_component(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    glob_match_slice(&p, &t)
}

fn glob_match_slice(p: &[char], t: &[char]) -> bool {
    let (mut pi, mut ti) = (0, 0);
    let mut star_pattern: Option<usize> = None;
    let mut star_text = 0;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '?' {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pattern = Some(pi);
            star_text = ti;
            pi += 1;
        } else if pi < p.len()
            && p[pi] == '['
            && let Some((matched, next_pi)) = match_char_class(&p[pi..], t[ti])
        {
            if matched {
                pi += next_pi;
                ti += 1;
            } else if let Some(sp) = star_pattern {
                pi = sp + 1;
                star_text += 1;
                ti = star_text;
            } else {
                return false;
            }
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = star_pattern {
            pi = sp + 1;
            star_text += 1;
            ti = star_text;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn match_char_class(p: &[char], ch: char) -> Option<(bool, usize)> {
    let mut i = 1;
    if i >= p.len() {
        return None;
    }
    let negate = matches!(p[i], '!' | '^');
    if negate {
        i += 1;
    }
    let mut matched = false;
    let start = i;
    while i < p.len() {
        if p[i] == ']' && i > start {
            return Some((if negate { !matched } else { matched }, i + 1));
        }
        if i + 2 < p.len() && p[i + 1] == '-' && p[i + 2] != ']' {
            if ch >= p[i] && ch <= p[i + 2] {
                matched = true;
            }
            i += 3;
        } else {
            if ch == p[i] {
                matched = true;
            }
            i += 1;
        }
    }
    None
}

fn expand_glob(path: &Path) -> Vec<PathBuf> {
    let text = path.to_string_lossy();
    let mut parts: Vec<String> = Vec::new();
    let mut roots: Vec<PathBuf> = if path.is_absolute() {
        vec![PathBuf::from("/")]
    } else {
        vec![PathBuf::from(".")]
    };
    for comp in path.components() {
        match comp {
            Component::ParentDir => parts.push("..".to_owned()),
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    for part in parts {
        let mut next_roots = Vec::new();
        let has_magic = part.contains(['*', '?', '[']);
        for root in roots {
            if !has_magic {
                let candidate = root.join(&part);
                if candidate.exists() {
                    next_roots.push(candidate);
                }
                continue;
            }
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            let include_hidden = part.starts_with('.');
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !include_hidden && name.starts_with('.') {
                    continue;
                }
                if glob_match_component(&part, &name) {
                    next_roots.push(entry.path());
                }
            }
        }
        roots = next_roots;
        if roots.is_empty() {
            break;
        }
    }
    if !roots.is_empty() {
        roots.sort();
        return roots;
    }
    let first_magic = text.find(['*', '?', '[']).unwrap_or(text.len());
    let prefix = &text[..first_magic];
    let dir = prefix
        .rsplit_once('/')
        .map_or("/", |(head, _)| if head.is_empty() { "/" } else { head });
    vec![PathBuf::from(dir)]
}

fn expand_word(word: &str, cwd: &str, env: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let mut expanded = substitute_vars(word, env);
    if let Some(home) = env.get("HOME") {
        if expanded == "~" {
            expanded.clone_from(home);
        } else if let Some(rest) = expanded.strip_prefix("~/") {
            expanded = format!("{home}/{rest}");
        }
    }
    let joined = normal(&Path::new(cwd).join(&expanded));
    if !expanded.contains(['*', '?', '[']) {
        return vec![joined];
    }
    expand_glob(&joined)
}

fn unquoted_newlines_to_semicolons(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut quote: Option<char> = None;
    for ch in command.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            out.push(ch);
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
            out.push(ch);
        } else if ch == '\n' {
            out.push(';');
        } else {
            out.push(ch);
        }
    }
    out
}

fn tokenize(command: &str) -> Vec<String> {
    let normalized = unquoted_newlines_to_semicolons(command);
    shlex_tokens(&normalized, ";&|<>()", false)
        .unwrap_or_else(|_| command.split_whitespace().map(str::to_owned).collect())
}

struct CommandSegment {
    argv: Vec<String>,
    targets: Vec<String>,
    separator: String,
}

fn segments(tokens: Vec<String>) -> Vec<CommandSegment> {
    let mut out = Vec::new();
    let mut argv = Vec::new();
    let mut targets = Vec::new();
    let mut it = tokens.into_iter();
    while let Some(tok) = it.next() {
        if tok.contains('>') && tok.bytes().all(|b| b"&>|0123456789".contains(&b)) {
            if !tok.ends_with('&')
                && let Some(target) = it.next()
                && !target.is_empty()
                && !target.starts_with('&')
                && target != "/dev/null"
            {
                targets.push(target);
            }
            continue;
        }
        if matches!(tok.as_str(), "<" | "<<" | "<<<" | "<<-") {
            let _ = it.next();
            continue;
        }
        if !tok.is_empty() && tok.bytes().all(|b| b";&|()".contains(&b)) {
            out.push(CommandSegment {
                argv: std::mem::take(&mut argv),
                targets: std::mem::take(&mut targets),
                separator: tok,
            });
            continue;
        }
        argv.push(tok);
    }
    out.push(CommandSegment {
        argv,
        targets,
        separator: String::new(),
    });
    out
}

fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn wrapper_options_with_arg(head: &str) -> &'static [&'static str] {
    match head {
        "xargs" => XARGS_OPTIONS_WITH_ARG,
        "sudo" => &[
            "-C",
            "--chdir",
            "-c",
            "--close-from",
            "-g",
            "--group",
            "-h",
            "--host",
            "-p",
            "--prompt",
            "-R",
            "--chroot",
            "-T",
            "--command-timeout",
            "-u",
            "--user",
        ],
        "env" => &[
            "-a",
            "--argv0",
            "-C",
            "--chdir",
            "-S",
            "--split-string",
            "-u",
            "--unset",
        ],
        "exec" => &["-a"],
        "nice" => &["-n", "--adjustment"],
        "time" => &["-f", "--format", "-o", "--output"],
        _ => &[],
    }
}

fn strip_wrappers(mut argv: Vec<String>) -> Vec<String> {
    let mut i = 0;
    while i < argv.len() {
        if ASSIGNMENT_RE.is_match(&argv[i]) {
            i += 1;
            continue;
        }
        let head = basename(&argv[i]);
        if !WRAPPERS.contains(&head) {
            break;
        }
        let takes_value = wrapper_options_with_arg(head);
        i += 1;
        while i < argv.len() && argv[i].starts_with('-') {
            if takes_value.contains(&argv[i].as_str()) {
                i = (i + 2).min(argv.len());
            } else {
                i += 1;
            }
        }
    }
    argv.split_off(i)
}

fn operands(args: &[String]) -> Vec<&str> {
    args.iter()
        .map(String::as_str)
        .filter(|a| !a.is_empty() && !a.starts_with('-'))
        .collect()
}

fn target_directory(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut rest = args.to_vec();
    for i in 0..rest.len() {
        if let Some(dir) = rest[i].strip_prefix("--target-directory=") {
            let dir = dir.to_owned();
            rest.remove(i);
            return (Some(dir), rest);
        }
        if matches!(rest[i].as_str(), "-t" | "--target-directory") && i + 1 < rest.len() {
            let dir = rest[i + 1].clone();
            rest.drain(i..=i + 1);
            return (Some(dir), rest);
        }
        if rest[i].starts_with("-t") && rest[i].len() > 2 && !rest[i].starts_with("--") {
            let dir = rest[i][2..].to_owned();
            rest.remove(i);
            return (Some(dir), rest);
        }
    }
    (None, rest)
}

struct Scope<'a> {
    ctx: &'a GuardContext<'a>,
    cwd: &'a str,
    depth: usize,
    env: &'a BTreeMap<String, String>,
}

impl Scope<'_> {
    fn hit(&self, word: &str, ancestor: Ancestor) -> Option<String> {
        expand_word(word, self.cwd, self.env)
            .into_iter()
            .find_map(|path| self.ctx.hit(&path, ancestor))
    }

    fn first_hit(&self, words: &[&str], ancestor: Ancestor) -> Option<String> {
        words.iter().find_map(|w| self.hit(w, ancestor))
    }
}

fn check_unlock(verb: &str, args: &[String]) -> Option<String> {
    let is_hermes = verb == "hermes"
        || (verb.starts_with("python") && args.iter().any(|a| a == "hermes_cli.main"));
    if is_hermes
        && let Some(pos) = args.iter().position(|a| a == "curator")
        && args[pos..].iter().any(|a| a == "unlock")
    {
        return Some(UNLOCK_REFUSAL.to_owned());
    }
    None
}

fn check_file_verbs(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    if WRITES_EVERY_OPERAND.contains(&verb) || verb == "tee" {
        let ancestor = if RECURSIVE.contains(&verb) {
            Ancestor::Any
        } else {
            Ancestor::None
        };
        return scope.first_hit(&operands(args), ancestor);
    }
    if !WRITES_LAST_OPERAND.contains(&verb) {
        return None;
    }
    let (target, rest) = target_directory(args);
    let ops = operands(&rest);
    let dest = target.as_deref().or_else(|| ops.last().copied())?;
    let merges = verb == "rsync" || rest.iter().any(|a| RECURSIVE_COPY_FLAGS.is_match(a));
    scope.hit(
        dest,
        if merges {
            Ancestor::Skills
        } else {
            Ancestor::None
        },
    )
}

fn check_inplace(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    let inplace = args.iter().any(|a| {
        a.starts_with("--in-place")
            || (a.starts_with('-') && !a.starts_with("--") && a.contains('i'))
    });
    if INPLACE_EDITORS.contains(&verb) && inplace {
        return scope.first_hit(&operands(args), Ancestor::None);
    }
    None
}

fn find_exec_commands(args: &[String]) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    let mut group: Option<Vec<String>> = None;
    for arg in args {
        if matches!(arg.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            group = Some(Vec::new());
        } else if let Some(current) = group.as_mut() {
            if matches!(arg.as_str(), ";" | "+") {
                commands.push(std::mem::take(current));
                group = None;
            } else {
                current.push(arg.clone());
            }
        }
    }
    if let Some(current) = group
        && !current.is_empty()
    {
        commands.push(current);
    }
    commands
}

fn check_find(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    if verb != "find" {
        return None;
    }
    let mut starts: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .take_while(|a| !a.starts_with('-'))
        .collect();
    if starts.is_empty() {
        starts.push(".");
    }
    let mut writes = args.iter().any(|a| a == "-delete");
    let target = scope
        .ctx
        .locked
        .first()
        .map_or_else(
            || scope.ctx.record.to_path_buf(),
            |(_, root)| root.join("SKILL.md"),
        )
        .to_string_lossy()
        .into_owned();
    for cmd in find_exec_commands(args) {
        let probe: Vec<String> = cmd
            .into_iter()
            .map(|w| if w == "{}" { target.clone() } else { w })
            .collect();
        if !probe.is_empty()
            && argv_refusal(&probe, scope.cwd, scope.ctx, scope.depth, scope.env).is_some()
        {
            writes = true;
        }
    }
    if writes {
        scope.first_hit(&starts, Ancestor::Any)
    } else {
        None
    }
}

fn check_git(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    if verb != "git" {
        return None;
    }
    let mut where_path = PathBuf::from(scope.cwd);
    let mut idx = 0;
    while idx < args.len() && args[idx].starts_with('-') {
        let flag = args[idx].as_str();
        idx += 1;
        if flag == "-C" && idx < args.len() {
            if let Some(first) = expand_word(&args[idx], scope.cwd, scope.env)
                .into_iter()
                .next()
            {
                where_path = first;
            }
            idx += 1;
        } else if matches!(flag, "-c" | "--git-dir" | "--work-tree") && idx < args.len() {
            idx += 1;
        }
    }
    if idx < args.len() && GIT_MUTATIONS.contains(&args[idx].as_str()) {
        return scope.ctx.hit(&where_path, Ancestor::Any);
    }
    None
}

fn check_extract(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    if !matches!(verb, "tar" | "unzip" | "bsdtar") {
        return None;
    }
    let mut dest = PathBuf::from(scope.cwd);
    for pair in args.windows(2) {
        if matches!(pair[0].as_str(), "-C" | "--directory" | "-d")
            && let Some(first) = expand_word(&pair[1], scope.cwd, scope.env)
                .into_iter()
                .next()
        {
            dest = first;
        }
    }
    let bundled = args
        .first()
        .is_some_and(|first| !first.starts_with('-') && first.contains('x'));
    let extracting = verb == "unzip"
        || bundled
        || args.iter().any(|a| {
            a == "--extract" || (a.starts_with('-') && !a.starts_with("--") && a.contains('x'))
        });
    if extracting {
        scope.ctx.hit(&dest, Ancestor::Skills)
    } else {
        None
    }
}

fn check_interpreter(verb: &str, args: &[String], scope: &Scope<'_>) -> Option<String> {
    if !INTERPRETERS.is_match(verb) {
        return None;
    }
    for pair in args.windows(2) {
        if !matches!(
            pair[0].as_str(),
            "-c" | "-e" | "-E" | "--eval" | "-Command" | "-r"
        ) {
            continue;
        }
        let reason = if matches!(verb, "bash" | "sh" | "zsh" | "dash" | "ksh") && scope.depth < 3 {
            command_refusal_inner(&pair[1], scope.cwd, scope.ctx, scope.depth + 1)
        } else {
            code_refusal(&pair[1], scope.ctx, scope.cwd)
        };
        if reason.is_some() {
            return reason;
        }
    }
    None
}

fn argv_refusal(
    argv: &[String],
    cwd: &str,
    ctx: &GuardContext<'_>,
    depth: usize,
    env: &BTreeMap<String, String>,
) -> Option<String> {
    let first = argv.first()?;
    let rest = &argv[1..];
    let verb = basename(first);
    let scope = Scope {
        ctx,
        cwd,
        depth,
        env,
    };
    check_unlock(verb, rest)
        .or_else(|| check_file_verbs(verb, rest, &scope))
        .or_else(|| check_inplace(verb, rest, &scope))
        .or_else(|| check_find(verb, rest, &scope))
        .or_else(|| check_git(verb, rest, &scope))
        .or_else(|| check_extract(verb, rest, &scope))
        .or_else(|| check_interpreter(verb, rest, &scope))
}

fn code_refusal(code: &str, ctx: &GuardContext<'_>, cwd: &str) -> Option<String> {
    if !WRITEISH_CODE.is_match(code) {
        return None;
    }
    if !cwd.is_empty()
        && let Some(reason) = ctx.hit(Path::new(cwd), Ancestor::None)
    {
        return Some(reason);
    }
    let home = ctx
        .host
        .user_home()
        .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
    let h_home = hermes_home(ctx.host).to_string_lossy().into_owned();
    let text = code.replace("$HERMES_HOME", &h_home).replace('~', &home);
    if text.contains(".usage.json") {
        return Some(RECORD_REFUSAL.to_owned());
    }
    for (name, root) in ctx.locked {
        let root_str = root.to_string_lossy();
        if text.contains(root_str.as_ref()) {
            return Some(skill_refusal(name));
        }
        if let Ok(rel) = root.strip_prefix(ctx.skills_root) {
            let rel_str = rel.to_string_lossy();
            if !rel_str.is_empty() && text.contains(&format!("skills/{rel_str}")) {
                return Some(skill_refusal(name));
            }
        }
        if let Some(base) = root.file_name().map(|n| n.to_string_lossy())
            && text.contains(&format!("skills/{base}"))
        {
            return Some(skill_refusal(name));
        }
    }
    None
}

fn parse_assignment<'a>(re: &Regex, word: &'a str) -> Option<(&'a str, &'a str)> {
    let caps = re.captures(word)?;
    Some((caps.get(1)?.as_str(), caps.get(2)?.as_str()))
}

fn command_refusal_inner(
    command: &str,
    initial_cwd: &str,
    ctx: &GuardContext<'_>,
    depth: usize,
) -> Option<String> {
    if command.contains("<<")
        && let Some(reason) = code_refusal(command, ctx, initial_cwd)
    {
        return Some(reason);
    }
    let mut env = shell_env(ctx.host);
    let mut cwd = initial_cwd.to_owned();
    let mut subshells: Vec<String> = Vec::new();
    let assign_re = ASSIGNMENT_RE.get();

    for seg in segments(tokenize(command)) {
        let mut argv = seg.argv;
        let words: &[String] = if argv.first().is_some_and(|w| w == "export") {
            &argv[1..]
        } else {
            &argv
        };
        if let Some(re) = assign_re
            && !words.is_empty()
            && words.iter().all(|w| re.is_match(w))
        {
            for w in words {
                if let Some((name, value)) = parse_assignment(re, w) {
                    let expanded = substitute_vars(value, &env);
                    env.insert(name.to_owned(), expanded);
                }
            }
            argv.clear();
        }
        for target in &seg.targets {
            if let Some(reason) = expand_word(target, &cwd, &env)
                .into_iter()
                .find_map(|path| ctx.hit(&path, Ancestor::None))
            {
                return Some(reason);
            }
        }
        let argv = strip_wrappers(argv);
        if argv
            .first()
            .is_some_and(|w| matches!(w.as_str(), "cd" | "pushd"))
            && argv.len() > 1
        {
            if let Some(next_cwd) = expand_word(&argv[1], &cwd, &env).into_iter().next() {
                cwd = next_cwd.to_string_lossy().into_owned();
            }
        } else if !argv.is_empty()
            && let Some(reason) = argv_refusal(&argv, &cwd, ctx, depth, &env)
        {
            return Some(reason);
        }
        for ch in seg.separator.chars() {
            if ch == '(' {
                subshells.push(cwd.clone());
            } else if ch == ')'
                && let Some(prev) = subshells.pop()
            {
                cwd = prev;
            }
        }
    }
    None
}

/// Terminal guard: refusal text when `command` writes into a locked skill, modifies
/// `skills/.usage.json`, or runs `hermes curator unlock`. Returns `None` when nothing is locked.
/// An unreadable/corrupt `.usage.json` fails closed over every skill in the profile.
pub(crate) fn command_refusal(host: &Host, command: &str, cwd: &str) -> Option<String> {
    let (locked, unreadable) = match load_locked_names_strict(host) {
        Ok(names) => (skill_dirs(host, Some(&names)), None),
        Err(detail) => (skill_dirs(host, None), Some(detail)),
    };
    if unreadable.is_none() && locked.is_empty() {
        return None;
    }
    let record = real(&usage_file(host));
    let skills_root = real(&skills_dir(host));
    let skills_roots: Vec<PathBuf> = all_skills_dirs(host).iter().map(|d| real(d)).collect();
    let ctx = GuardContext {
        host,
        locked: &locked,
        record: &record,
        skills_roots: &skills_roots,
        skills_root: &skills_root,
    };
    let effective_cwd = if cwd.is_empty() {
        std::env::current_dir()
            .map_or_else(|_| "/".to_owned(), |p| p.to_string_lossy().into_owned())
    } else {
        cwd.to_owned()
    };
    let reason = command_refusal_inner(command, &effective_cwd, &ctx, 0)?;
    match unreadable {
        Some(detail) => Some(unreadable_record_refusal(&detail)),
        None => Some(reason),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use ferrmes_yaml::Yaml;

    use super::*;
    use crate::host::EnvMap;

    fn setup_locked_home() -> Result<(tempfile::TempDir, PathBuf, Host), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let skills = home.join("skills");
        for (rel, display) in [
            ("ops/locked-skill", "locked-skill"),
            ("ops/free-skill", "free-skill"),
        ] {
            let scripts = skills.join(rel).join("scripts");
            fs::create_dir_all(&scripts)?;
            fs::write(
                skills.join(rel).join("SKILL.md"),
                format!("---\nname: {display}\ndescription: x\n---\nbody\n"),
            )?;
        }
        fs::write(
            skills.join(".usage.json"),
            r#"{"locked-skill": {"locked": true}}"#,
        )?;
        let mut env = EnvMap::new();
        env.insert("HOME".into(), home.as_os_str().to_owned());
        env.insert("HERMES_HOME".into(), home.as_os_str().to_owned());
        let host = Host::new(env, home.clone(), Yaml::Null);
        Ok((dir, home, host))
    }

    #[test]
    fn refuses_writes_into_locked_skill_and_allows_reads_and_unlocked() -> Result<(), Box<dyn Error>>
    {
        let (_dir, home, host) = setup_locked_home()?;
        let lock_dir = home.join("skills/ops/locked-skill");
        let l = lock_dir.to_string_lossy();
        let h = home.to_string_lossy();
        let cwd = h.as_ref();

        let blocked_cases = [
            format!("echo x > {l}/SKILL.md"),
            format!("sed -i s/a/b/ {l}/SKILL.md"),
            format!("cd {l} && echo x > SKILL.md"),
            format!("rm -rf {h}/skills/ops"),
            format!("mv {l}/SKILL.md {h}/moved.md"),
            format!("git -C {l} checkout -- ."),
            format!("bash -c 'cp /etc/hosts {l}/SKILL.md'"),
            format!("python3 -c \"open('{l}/SKILL.md','w').write('x')\""),
            format!("echo {{}} > {h}/skills/.usage.json"),
            "hermes curator unlock locked-skill".to_owned(),
            format!("echo checking\nsed -i s/body/x/ {l}/SKILL.md"),
            format!("sudo -u root rm -rf {l}"),
            format!("cd {l} && (cd /) ; echo x > SKILL.md"),
            format!("cp -t {l} {h}/SKILL.md"),
            format!("cp --target-directory={l} {h}/SKILL.md"),
            format!("cp -r {h}/locked-skill {h}/skills/ops"),
            format!("tar xf {h}/a.tar -C {h}/skills/ops"),
            format!("sed -i s/body/x/ {h}/skills/ops/*/SKILL.md"),
            format!("p={l}/SKILL.md; printf x > \"$p\""),
            format!("export D={l} && cp /etc/hosts $D/SKILL.md"),
            format!(
                "cd {l} && python3 -c \"from pathlib import Path; Path('SKILL.md').write_text('x')\""
            ),
            format!("find {h}/skills -name SKILL.md -exec sed -i s/a/b/ {{}} +"),
        ];
        for cmd in &blocked_cases {
            let reason = command_refusal(&host, cmd, cwd);
            assert!(reason.is_some(), "expected blocked: {cmd}");
        }

        let allowed_cases = [
            format!("cat {l}/SKILL.md"),
            format!("python3 {l}/scripts/run.py > {h}/out.log 2>&1"),
            format!("cp {l}/SKILL.md {h}/copy.md"),
            format!("echo x > {h}/skills/ops/free-skill/SKILL.md"),
            format!("git -C {l} log --oneline"),
            format!("tar xf {h}/a.tar -C {h}"),
            format!("python3 -c \"print(open('{l}/SKILL.md').read())\""),
            format!("find {h}/skills -name SKILL.md -exec cat {{}} +"),
            format!("p={h}/out.txt; echo x > \"$p\""),
            format!("cp -r {h}/new-skill {h}/skills/ops/new-skill"),
        ];
        for cmd in &allowed_cases {
            let reason = command_refusal(&host, cmd, cwd);
            assert!(reason.is_none(), "expected allowed: {cmd}, got {reason:?}");
        }
        Ok(())
    }

    #[test]
    fn corrupt_usage_json_fails_closed() -> Result<(), Box<dyn Error>> {
        let (_dir, home, host) = setup_locked_home()?;
        let free = home.join("skills/ops/free-skill");
        let record = home.join("skills/.usage.json");
        let cwd = home.to_string_lossy();

        for corrupt in [r#"{"locked-skill": "#, "[]", "null", r#""x""#] {
            fs::write(&record, corrupt)?;
            for cmd in [
                format!("echo x > {}/SKILL.md", free.display()),
                format!("rm -rf {}/skills/ops", home.display()),
                format!("sed -i s/body/x/ {}/SKILL.md", free.display()),
                format!("echo '{{}}' > {}", record.display()),
            ] {
                let reason = command_refusal(&host, &cmd, &cwd);
                assert!(
                    reason
                        .as_deref()
                        .is_some_and(|r| r.contains("cannot be read")),
                    "expected fail-closed for {corrupt:?} on {cmd}, got {reason:?}"
                );
            }
            assert!(
                command_refusal(
                    &host,
                    &format!("echo x > {}/notes.md", home.display()),
                    &cwd
                )
                .is_none()
            );
            assert!(
                command_refusal(&host, &format!("cat {}/SKILL.md", free.display()), &cwd).is_none()
            );
        }
        Ok(())
    }

    #[test]
    fn readable_record_with_no_locks_allows_everything() -> Result<(), Box<dyn Error>> {
        let (_dir, home, host) = setup_locked_home()?;
        let record = home.join("skills/.usage.json");
        fs::write(&record, r#"{"locked-skill": {"locked": false}}"#)?;
        let cwd = home.to_string_lossy();
        assert!(command_refusal(&host, &format!("echo x > {}", record.display()), &cwd).is_none());
        assert!(command_refusal(&host, "hermes curator unlock locked-skill", &cwd).is_none());
        Ok(())
    }
}
