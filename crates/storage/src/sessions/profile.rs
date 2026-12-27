use std::{
    env,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;

use crate::{files::resolved, hermes_format::is_whitespace};

pub(super) fn owner(path: &Path) -> Option<String> {
    let root = default_root()?;
    let real = resolved(path);
    let parent = real.parent()?;
    if parent == root {
        return Some("default".to_owned());
    }
    if parent.parent()? != root.join("profiles") {
        return None;
    }
    let name = parent.file_name()?.to_str()?;
    let valid = (1..=64).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
    valid.then(|| name.to_owned())
}

fn default_root() -> Option<PathBuf> {
    let home = env::home_dir();
    let suffix = env::var_os("HERMES_DATA_DIR_SUFFIX").unwrap_or_default();
    let mut native_name = std::ffi::OsString::from(".hermes");
    native_name.push(suffix);
    let native = home.as_ref().map(|path| resolved(&path.join(native_name)));
    let Some(configured) =
        env::var_os("HERMES_HOME").and_then(|raw| configured_home(raw.into(), home.as_deref()))
    else {
        return native;
    };
    let real = resolved(&configured);
    if let Some(native) = native
        && real.starts_with(&native)
    {
        return Some(native);
    }
    // Hermes strips the profile suffix from the spelling of the path, not from a link's target.
    let layout = if configured
        .components()
        .any(|part| part == std::path::Component::ParentDir)
    {
        crate::files::folder::without_parent_steps(&std::path::absolute(&configured).ok()?)
    } else {
        configured
    };
    Some(
        match layout
            .parent()
            .filter(|parent| parent.ends_with("profiles"))
            .and_then(Path::parent)
        {
            Some(root) => resolved(root),
            None => real,
        },
    )
}

fn configured_home(path: PathBuf, home: Option<&Path>) -> Option<PathBuf> {
    static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
        #[expect(
            clippy::expect_used,
            reason = "the fixed pattern is exercised by profile resolution"
        )]
        Regex::new(r"\$(?:([a-zA-Z0-9_]+)|\{([^}]*)\})").expect("environment variable pattern")
    });
    let Some(text) = path.to_str() else {
        return Some(path);
    };
    let text = text.trim_matches(is_whitespace);
    if text.is_empty() {
        return None;
    }
    let text = VARIABLE.replace_all(text, |captures: &regex::Captures<'_>| {
        captures
            .get(1)
            .or_else(|| captures.get(2))
            .and_then(|name| env::var(name.as_str()).ok())
            .unwrap_or_else(|| captures[0].to_owned())
    });
    if let Some(home) = home {
        if text == "~" {
            return Some(home.to_owned());
        }
        if let Some(tail) = text.strip_prefix("~/") {
            return Some(home.join(tail.trim_start_matches('/')));
        }
    }
    #[cfg(unix)]
    if let Some(named) = text.strip_prefix('~') {
        let (name, tail) = named.split_once('/').unwrap_or((named, ""));
        if !name.is_empty()
            && let Ok(Some(user)) = nix::unistd::User::from_name(name)
        {
            return Some(user.dir.join(tail.trim_start_matches('/')));
        }
    }
    Some(PathBuf::from(&*text))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_named_home_expands_before_profile_lookup() -> Result<(), std::io::Error> {
        // OWN-025: Hermes calls expanduser on HERMES_HOME before looking for the owner.
        let user = nix::unistd::User::from_uid(nix::unistd::getuid())?
            .ok_or_else(|| std::io::Error::other("test account has no home record"))?;
        let configured = format!("~{}/.hermes/profiles/work", user.name);
        let expanded = configured_home(configured.into(), None);
        assert!(expanded.is_some_and(|path| path == user.dir.join(".hermes/profiles/work")));
        Ok(())
    }
}
