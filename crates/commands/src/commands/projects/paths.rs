//! Folders as the tree of projects compares them. A path can come from another computer, so it can have the form of
//! Windows.

use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::super::step::Step;
use crate::{
    python::{pattern, strip},
    rules::live::Live,
};

const SLASHES: [char; 2] = ['/', '\\'];

/// The names in a path. It is `tui_gateway.project_tree:_segments` of Hermes.
pub(super) fn names(path: &str) -> impl DoubleEndedIterator<Item = &str> {
    path.split(SLASHES).filter(|name| !name.is_empty())
}

/// It is `tui_gateway.project_tree:base_name` of Hermes.
pub(super) fn last_name(path: &str) -> &str {
    names(path).next_back().unwrap_or_default()
}

/// The path without the slashes at its end.
pub(super) fn without_end(path: &str) -> &str {
    path.trim_end_matches(SLASHES)
}

/// The last name, or the path itself if it has none.
pub(super) fn title(path: &str) -> &str {
    Some(last_name(path))
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

/// It is `tui_gateway.project_tree:_is_windows_path` of Hermes.
fn is_of_windows(path: &str) -> bool {
    let path = strip(path);
    let mut signs = path.chars();
    let has_drive = signs.next().is_some_and(|sign| sign.is_ascii_alphabetic())
        && signs.next() == Some(':')
        && signs.next().is_some_and(|sign| SLASHES.contains(&sign));
    has_drive || path.starts_with('\\') || path.starts_with("//")
}

/// The names of a path in the form for a comparison: one form for each accent, and on Windows no capital letters.
/// It is `tui_gateway.project_tree:_comparison_segments` of Hermes.
pub(super) fn parts(path: &str) -> Vec<String> {
    let is_of_windows = is_of_windows(path);
    let same = names(path).map(|name| {
        let name: String = name.nfc().collect();
        if is_of_windows { fold(&name) } else { name }
    });
    same.collect()
}

/// Texts that `casefold` makes equal are equal here too: `ß` is `ss`, and a Greek sigma has one form.
fn fold(name: &str) -> String {
    let small = name.chars().flat_map(char::to_lowercase);
    let large = small.flat_map(|sign| {
        // The large form of the Turkish i without a point is the one of the usual i.
        let sign = if sign == 'ı' {
            [sign].iter().copied().collect()
        } else {
            sign.to_uppercase().collect::<Vec<_>>()
        };
        sign.into_iter()
    });
    let mut same = String::with_capacity(name.len());
    same.extend(large.flat_map(char::to_lowercase));
    same
}

/// It is `tui_gateway.project_tree:_path_key` of Hermes.
pub(super) fn key(path: &str) -> String {
    parts(path).join("/")
}

const BRANCH: &str = "::branch::";
const KANBAN: &str = "::kanban";

/// The name of a lane in the main checkout. The app compares it with its own.
/// It is `tui_gateway.project_tree:_branch_lane_id` of Hermes.
pub(super) fn lane_of_branch(root: &str, branch: &str) -> String {
    format!("{root}{BRANCH}{}", strip(branch))
}

/// It is `tui_gateway.project_tree:_kanban_lane_id` of Hermes.
pub(super) fn lane_of_kanban(root: &str) -> String {
    format!("{root}{KANBAN}")
}

/// The name of a lane in the form for a comparison. The name of a branch stays as it is.
/// It is `tui_gateway.project_tree:_lane_key` of Hermes.
pub(super) fn lane_key(lane: &str) -> String {
    let mark = [BRANCH, KANBAN]
        .into_iter()
        .find(|mark| lane.contains(mark));
    match mark.and_then(|mark| Some((mark, lane.split_once(mark)?))) {
        Some((mark, (root, rest))) => format!("{}{mark}{rest}", key(root)),
        None => key(lane),
    }
}

/// The folder `.worktrees` of a task of the kanban board.
/// It is `tui_gateway.project_tree:kanban_worktree_dir` of Hermes.
pub(super) fn folder_of_kanban(path: &str) -> Option<&str> {
    static FORM: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^(.*[/\\]\.worktrees)[/\\]t_[0-9a-f]+[/\\]?$"));
    Some(FORM.captures(path)?.get(1)?.as_str())
}

/// The path with another last name. It is `tui_gateway.project_tree:_with_base_name` of Hermes.
pub(super) fn with_name(path: &str, name: &str) -> String {
    let path = without_end(path);
    let folder = &path[..path.rfind(SLASHES).map_or(0, |at| at + 1)];
    if name.is_empty() {
        without_end(folder).to_owned()
    } else if folder.len() == path.len() {
        path.to_owned()
    } else {
        format!("{folder}{name}")
    }
}

/// `os.path.realpath` for a folder of this computer.
pub(super) async fn real(any: &Live<'_>, path: &str) -> Step<String> {
    any.function("os.path:realpath", [path]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_windows_has_no_capital_letters_and_each_accent_has_one_form() {
        assert_eq!(key("C:\\Work\\Straße\\"), "c:/work/strasse");
        assert_eq!(key("/Work/cafe\u{301}"), "Work/café");
        assert_eq!(key("//Server/A"), "server/a");
    }

    #[test]
    fn a_lane_keeps_the_name_of_its_branch() {
        assert_eq!(
            lane_key("C:/Repo::branch::Feature"),
            "c:/repo::branch::Feature"
        );
        assert_eq!(lane_key("/a/b/::kanban"), "a/b::kanban");
    }

    #[test]
    fn the_last_name_changes() {
        for (path, name, expected) in [
            ("/a/b-c/", "b", "/a/b"),
            ("/a/b", "", "/a"),
            ("/a", "", ""),
            ("a", "b", "b"),
        ] {
            assert_eq!(with_name(path, name), expected);
        }
        assert_eq!(
            folder_of_kanban("/r/.worktrees/t_1a2b/"),
            Some("/r/.worktrees")
        );
        assert_eq!(folder_of_kanban("/r/.worktrees/mine"), None);
    }
}
