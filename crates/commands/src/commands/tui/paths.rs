//! Paths as texts, as `posixpath` of Python has them. A path of a terminal on another computer has the same form.

/// `join`.
pub(super) fn join(folder: &str, path: &str) -> String {
    if path.starts_with('/') || folder.is_empty() {
        path.to_owned()
    } else if folder.ends_with('/') {
        format!("{folder}{path}")
    } else {
        format!("{folder}/{path}")
    }
}

/// `split`: the folder, and the last name.
pub(super) fn split(path: &str) -> (&str, &str) {
    let (folder, name) = path.split_at(path.rfind('/').map_or(0, |at| at + 1));
    let without_end = folder.trim_end_matches('/');
    let is_root = without_end.is_empty();
    (if is_root { folder } else { without_end }, name)
}

/// `normpath`.
pub(super) fn normal(path: &str) -> String {
    // Two slashes at the start, and not three, have a meaning of their own.
    let start = match path.len() - path.trim_start_matches('/').len() {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let parts = parts(path, start.is_empty()).join("/");
    if start.is_empty() && parts.is_empty() {
        return ".".to_owned();
    }
    format!("{start}{parts}")
}

fn parts(path: &str, keeps_up: bool) -> Vec<&str> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if !keeps_up => {}
            part => parts.push(part),
        }
    }
    parts
}

/// `relpath` for two paths that both start at `/`, or both at the same unknown folder.
pub(super) fn relative(path: &str, start: &str) -> Option<String> {
    let is_at_root = path.starts_with('/');
    if is_at_root != start.starts_with('/') {
        return None;
    }
    let (path, start) = (parts(path, !is_at_root), parts(start, !is_at_root));
    if path.first() == Some(&"..") || start.first() == Some(&"..") {
        return None;
    }
    let same = path.iter().zip(&start).take_while(|(a, b)| a == b).count();
    let up = start[same..].iter().map(|_| "..");
    let way: Vec<&str> = up.chain(path[same..].iter().copied()).collect();
    Some(if way.is_empty() {
        ".".to_owned()
    } else {
        way.join("/")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_the_form_of_python() {
        for (path, expected) in [
            ("", "."),
            ("./a//b/", "a/b"),
            ("/a/../../b", "/b"),
            ("a/../../b", "../b"),
            ("//a/b", "//a/b"),
            ("///a", "/a"),
            ("../../x", "../../x"),
        ] {
            assert_eq!(normal(path), expected, "{path}");
        }
        assert_eq!(split("/a"), ("/", "a"));
        assert_eq!(split("a/b/"), ("a/b", ""));
        assert_eq!(split("a"), ("", "a"));
    }

    #[test]
    fn a_way_goes_from_one_folder_to_another() {
        let way = |path, start| relative(path, start);
        assert_eq!(way("/a/b/c", "/a").as_deref(), Some("b/c"));
        assert_eq!(way("/a/b", "/a/c/d").as_deref(), Some("../../b"));
        assert_eq!(way("/a", "/a/").as_deref(), Some("."));
        assert_eq!(way("ws/x", "ws").as_deref(), Some("x"));
        assert_eq!(way("~/x", "/ws"), None);
        assert_eq!(way("../x", "ws"), None);
    }
}
