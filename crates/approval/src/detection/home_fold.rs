//! Fold resolved user home and `HERMES_HOME` prefixes to `~/` and `~/.hermes/`, plus ECMA-48 ANSI stripping.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/home_fold.py` and `utils/text.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_redact::pattern::{Flags, Found};

use crate::detection::OsFamily;
use crate::re::{Re, escape};

const PATH_TOKEN_STOP: &str = r#"\s'"`;|&<>()"#;

static ANSI_ESCAPE_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        concat!(
            r"\x1b",
            r"(?:",
            r"\[[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
            r"|\][\s\S]*?(?:\x07|\x1b\\)",
            r"|[PX^_][\s\S]*?(?:\x1b\\)",
            r"|[\x20-\x2f]+[\x30-\x7e]",
            r"|[\x30-\x7e]",
            r")",
            r"|\x9b[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
            r"|\x9d[\s\S]*?(?:\x07|\x9c)",
            r"|[\x80-\x9f]",
        ),
        Flags::DOT_ALL,
    )
});

static MSYS_DRIVE_PATH_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^([A-Za-z]):[/\\](.+)$"));

/// Remove ANSI/ECMA-48 escape sequences (fast path when no ESC or C1 control bytes exist).
#[must_use]
pub fn strip_ansi(text: &str) -> String {
    if !text
        .chars()
        .any(|c| c == '\x1b' || ('\u{80}'..='\u{9f}').contains(&c))
    {
        return text.to_owned();
    }
    ANSI_ESCAPE_RE.replace_all(text, |_| String::new())
}

fn spell_component(component: &str) -> String {
    escape(component).replace(r"\ ", r"\\? ")
}

fn fold_matches(pattern: &Re, command: &str, replace: impl Fn(&Found<'_>) -> String) -> String {
    pattern.replace_all(command, |found| {
        let place = found.place(0);
        let text = &command[place.clone()];
        let backslashes = text.bytes().rev().take_while(|&byte| byte == b'\\').count();
        if !command[place.end..].starts_with([' ', '\t']) || backslashes % 2 == 0 {
            return replace(found);
        }
        let tail = found.named("tail").map_or("", |tail| tail.as_str());
        if tail.trim_matches('\\').is_empty() {
            return text.to_owned();
        }
        match pattern.match_at(&command[..place.end - 1], place.start) {
            Some(shorter) => replace(&shorter) + &command[shorter.place(0).end..place.end],
            None => text.to_owned(),
        }
    })
}

fn longest_first(paths: &[String]) -> Vec<&str> {
    let mut sorted: Vec<&str> = Vec::new();
    for path in paths {
        if !path.is_empty() && !sorted.contains(&path.as_str()) {
            sorted.push(path);
        }
    }
    sorted.sort_by_key(|path| std::cmp::Reverse(path.chars().count()));
    sorted
}

fn home_prefix_fold_regex(path: &str, os_family: OsFamily) -> Option<Re> {
    let components: Vec<&str> = path.split(['/', '\\']).filter(|c| !c.is_empty()).collect();
    if components.is_empty() {
        return None;
    }
    if components.len() == 1
        && components[0].len() == 2
        && components[0].as_bytes()[0].is_ascii_alphabetic()
        && components[0].as_bytes()[1] == b':'
    {
        return None;
    }
    let single_posix_abs =
        components.len() == 1 && os_family != OsFamily::Windows && path.starts_with('/');
    let sep = if single_posix_abs {
        r"(?:\\?/)"
    } else {
        r"[/\\]"
    };
    let lead = if components.len() == 1 {
        format!(r"(?<![\w.~$}}/\\-]){sep}+")
    } else {
        format!("{sep}*")
    };
    let tail = if single_posix_abs {
        format!(r"(?P<tail>(?:\\?/[^/\\{PATH_TOKEN_STOP}]*)+)")
    } else {
        format!(r"(?P<tail>(?:[/\\][^/\\{PATH_TOKEN_STOP}]*)+)")
    };
    let joined = components
        .iter()
        .map(|c| spell_component(c))
        .collect::<Vec<_>>()
        .join(&format!("{sep}+"));
    Some(Re::new(&format!("{lead}{joined}{tail}")))
}

fn bare_home_fold_regex(path: &str) -> Option<Re> {
    let components: Vec<&str> = path.split(['/', '\\']).filter(|c| !c.is_empty()).collect();
    if components.len() < 2 {
        return None;
    }
    let joined = components
        .iter()
        .map(|c| spell_component(c))
        .collect::<Vec<_>>()
        .join(r"[/\\]+");
    let pat = format!(r#"(?<![^\s'"`=;|&<>(])[/\\]*{joined}[/\\]?(?=[{PATH_TOKEN_STOP}*]|$)"#);
    Some(Re::new(&pat))
}

fn fold_home_prefixes(
    mut command: String,
    paths: &[String],
    replacement: &str,
    os_family: OsFamily,
) -> String {
    for path in longest_first(paths) {
        if let Some(pattern) = home_prefix_fold_regex(path, os_family) {
            command = fold_matches(&pattern, &command, |found| {
                let tail = found
                    .named("tail")
                    .map_or("", |tail| tail.as_str())
                    .replace(r"\/", "/")
                    .replace('\\', "/");
                format!("{replacement}{tail}")
            });
        }
    }
    command
}

#[must_use]
pub(crate) fn msys_drive_spellings(path: &str) -> Vec<String> {
    let Some(found) = MSYS_DRIVE_PATH_RE.find(path, 0) else {
        return Vec::new();
    };
    let part = |n| found.get(n).map_or("", |part| part.as_str());
    let (letter, rest) = (part(1), part(2));
    vec![
        format!("/{}/{rest}", letter.to_ascii_lowercase()),
        format!("/{}/{rest}", letter.to_ascii_uppercase()),
    ]
}

fn path_below(root: &str, path: &str, os_family: OsFamily) -> Option<String> {
    let root_parts: Vec<&str> = root.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let path_parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if root_parts.is_empty() || path_parts.len() <= root_parts.len() {
        return None;
    }
    let eq = if os_family == OsFamily::Windows {
        root_parts
            .iter()
            .zip(&path_parts)
            .all(|(r, p)| r.to_lowercase() == p.to_lowercase())
    } else {
        root_parts.iter().zip(&path_parts).all(|(r, p)| r == p)
    };
    if !eq {
        return None;
    }
    Some(path_parts[root_parts.len()..].join("/"))
}

fn dedup_strings(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        if !item.is_empty() && !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// Resolved home prefix environment inputs for folding.
#[derive(Clone, Debug, Default)]
pub struct HomeFoldContext {
    pub user_homes: Vec<String>,
    pub hermes_homes: Vec<String>,
    pub env_home: String,
    pub env_local_appdata: String,
    pub env_appdata: String,
    pub env_userprofile: String,
    pub os_family: OsFamily,
}

impl HomeFoldContext {
    fn home_spellings(&self, paths: &[String], command: &str) -> Vec<String> {
        let mut absolute = Vec::new();
        for path in paths {
            absolute.push(path.clone());
            absolute.extend(msys_drive_spellings(path));
        }
        let absolute = dedup_strings(absolute);
        if !command.contains('~') && !command.contains('$') && !command.contains('%') {
            return absolute;
        }
        let home = if self.env_home.is_empty() {
            self.user_homes.first().map_or("", String::as_str)
        } else {
            self.env_home.as_str()
        };
        let named = [
            ("HOME", home),
            ("LOCALAPPDATA", self.env_local_appdata.as_str()),
            ("APPDATA", self.env_appdata.as_str()),
            ("USERPROFILE", self.env_userprofile.as_str()),
        ];
        let mut roots: Vec<(String, &str)> = vec![("~".to_owned(), home)];
        for (name, root) in named {
            roots.push((format!("${name}"), root));
            roots.push((format!("${{{name}}}"), root));
            roots.push((format!("%{name}%"), root));
        }
        let mut relative = Vec::new();
        for (prefix, root) in roots {
            if root.is_empty() {
                continue;
            }
            let mut spelled_roots = vec![root.to_owned()];
            spelled_roots.extend(msys_drive_spellings(root));
            let spelled_roots = dedup_strings(spelled_roots);
            for spelled_root in &spelled_roots {
                for candidate in &absolute {
                    if let Some(tail) = path_below(spelled_root, candidate, self.os_family) {
                        relative.push(format!("{prefix}/{tail}"));
                    }
                }
            }
        }
        let mut combined = absolute;
        combined.extend(dedup_strings(relative));
        combined
    }

    /// Fold resolved user home prefixes to `~/`.
    #[must_use]
    pub fn rewrite_resolved_user_home(&self, command: &str) -> String {
        let mut paths = self.user_homes.clone();
        if !self.env_home.is_empty() {
            paths.push(self.env_home.clone());
        }
        let extra: Vec<String> = paths.iter().flat_map(|p| msys_drive_spellings(p)).collect();
        paths.extend(extra);
        fold_home_prefixes(command.to_owned(), &paths, "~", self.os_family)
    }

    /// Fold resolved `HERMES_HOME` prefixes to `~/.hermes/` (and bare home word to `~/.hermes`).
    #[must_use]
    pub fn rewrite_resolved_hermes_home(&self, command: &str) -> String {
        let paths = self.home_spellings(&self.hermes_homes, command);
        let mut out = fold_home_prefixes(command.to_owned(), &paths, "~/.hermes", self.os_family);
        for path in longest_first(&paths) {
            if let Some(pattern) = bare_home_fold_regex(path) {
                out = fold_matches(&pattern, &out, |_| "~/.hermes".to_owned());
            }
        }
        out
    }
}
