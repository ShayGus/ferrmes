//! `pathlib.Path`.

use std::{
    ffi::OsStr,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{self, PathBuf},
    sync::Arc,
};

use crate::{Object, Val};

/// A path. It is written as Python writes it: without `.` and without a second `/`.
pub struct Path {
    path: PathBuf,
    /// Whether it is a `PurePosixPath`, which cannot look at the disk.
    is_pure: bool,
}

impl Path {
    pub fn of(path: impl AsRef<path::Path>) -> Val {
        Self::with(path.as_ref(), false)
    }

    pub fn pure(path: impl AsRef<path::Path>) -> Val {
        Self::with(path.as_ref(), true)
    }

    fn with(path: &path::Path, is_pure: bool) -> Val {
        let path = normal(path);
        Val::object(Self { path, is_pure })
    }

    /// Another path of the same class.
    pub fn like(&self, path: impl AsRef<path::Path>) -> Val {
        Self::with(path.as_ref(), self.is_pure)
    }

    /// The path in a `Path` object. A text is no path.
    pub fn get(value: &Val) -> Option<PathBuf> {
        value.as_object::<Self>().map(|path| path.path.clone())
    }

    pub fn path(&self) -> &path::Path {
        &self.path
    }

    pub fn name(&self) -> &[u8] {
        name(self.path.as_os_str().as_bytes())
    }

    /// The name without the last ending, and that ending with its point.
    pub fn stem_and_suffix(&self) -> (&[u8], &[u8]) {
        let name = self.name();
        let first = name.iter().take_while(|letter| **letter == b'.').count();
        match name.iter().rposition(|letter| *letter == b'.') {
            Some(point) if point > first => name.split_at(point),
            _ => (name, b""),
        }
    }

    pub fn parent(&self) -> PathBuf {
        let bytes = self.path.as_os_str().as_bytes();
        let root = root(bytes);
        let end = bytes.len() - name(bytes).len();
        let parent = bytes[..end].strip_suffix(b"/").unwrap_or(&bytes[..end]);
        let parent = if parent.len() < root.len() {
            root
        } else {
            parent
        };
        if parent.is_empty() && bytes != b"." {
            return PathBuf::from(".");
        }
        let parent = if parent.is_empty() { bytes } else { parent };
        PathBuf::from(OsStr::from_bytes(parent))
    }

    /// `/` or `//` first, and then each name.
    fn parts(&self) -> Vec<Val> {
        let bytes = self.path.as_os_str().as_bytes();
        let root = root(bytes);
        let first = (!root.is_empty()).then(|| text(root));
        let names = bytes[root.len()..]
            .split(|letter| *letter == b'/')
            .filter(|name| !name.is_empty() && *name != b".");
        first.into_iter().chain(names.map(text)).collect()
    }
}

/// The two or one `/` at the start. Three and more count as one, and two stay two, as in Python and POSIX.
fn root(path: &[u8]) -> &[u8] {
    match path {
        [b'/', b'/', b'/', ..] => &path[..1],
        [b'/', b'/', ..] => &path[..2],
        [b'/', ..] => &path[..1],
        _ => &[],
    }
}

fn name(path: &[u8]) -> &[u8] {
    let rest = &path[root(path).len()..];
    let name = rest.rsplit(|letter| *letter == b'/').next();
    name.filter(|name| *name != b".").unwrap_or_default()
}

fn text(bytes: &[u8]) -> Val {
    String::from_utf8_lossy(bytes).into_owned().into()
}

fn normal(path: &path::Path) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let root = root(bytes);
    let mut result = root.to_vec();
    let names = bytes[root.len()..]
        .split(|letter| *letter == b'/')
        .filter(|name| !name.is_empty() && *name != b".");
    for (index, name) in names.enumerate() {
        if index > 0 {
            result.push(b'/');
        }
        result.extend(name);
    }
    if result.is_empty() {
        result.push(b'.');
    }
    std::ffi::OsString::from_vec(result).into()
}

impl Object for Path {
    fn class(&self) -> &'static str {
        if self.is_pure {
            "pathlib:PurePosixPath"
        } else {
            "pathlib:PosixPath"
        }
    }

    fn get(&self, field: &str) -> Option<Val> {
        let bytes = self.path.as_os_str().as_bytes();
        Some(match field {
            "name" => text(self.name()),
            "stem" => text(self.stem_and_suffix().0),
            "suffix" => text(self.stem_and_suffix().1),
            "suffixes" => {
                let name = String::from_utf8_lossy(self.name());
                let ends = name.trim_start_matches('.').split('.').skip(1);
                ends.map(|end| format!(".{end}")).collect()
            }
            "parent" => self.like(self.parent()),
            "parents" => {
                let mut all = Vec::new();
                let mut path = self.path.clone();
                loop {
                    let parent = Self {
                        path: path.clone(),
                        is_pure: true,
                    }
                    .parent();
                    if parent == path {
                        break;
                    }
                    all.push(self.like(&parent));
                    path = parent;
                }
                Val::tuple(all)
            }
            "parts" => Val::tuple(self.parts()),
            "root" | "anchor" => text(root(bytes)),
            "drive" => "".into(),
            _ => return None,
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.path.to_string_lossy().into_owned())
    }

    fn repr(&self) -> Option<String> {
        let class = self.class().rsplit(':').next().unwrap_or_default();
        let text = Val::from(self.path.to_string_lossy().into_owned());
        Some(format!("{class}({})", text.repr()))
    }

    /// A path is equal to another path, and never to a text.
    fn key(&self) -> Option<Val> {
        // Python orders paths by their parts.
        let parts = self.path.as_os_str().as_bytes().split(|byte| *byte == b'/');
        let parts = parts.map(|part| Val::Bytes(Arc::from(part)));
        Some(Val::tuple([
            "pathlib:PurePosixPath".into(),
            Val::tuple(parts),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results come from `pathlib` of Python 3.14.
    #[test]
    fn a_path_has_the_parts_of_python() {
        let of = |path: &str, field: &str| {
            let path = Path::of(path).as_object::<Path>().unwrap();
            path.get(field).unwrap().repr()
        };
        assert_eq!(Path::of("").repr(), "PosixPath('.')");
        assert_eq!(Path::of("a//b/./c/").repr(), "PosixPath('a/b/c')");
        assert_eq!(Path::of("//a/../b").repr(), "PosixPath('//a/../b')");
        assert_eq!(Path::of("///a").repr(), "PosixPath('/a')");
        assert_eq!(of("/a/b.tar.gz", "suffixes"), "['.tar', '.gz']");
        assert_eq!(of("/a/b.tar.gz", "stem"), "'b.tar'");
        assert_eq!(of("/a/.env", "suffix"), "''");
        assert_eq!(of("a..b.", "suffixes"), "['.', '.b', '.']");
        assert_eq!(of("a/..", "parent"), "PosixPath('a')");
        assert_eq!(of("/", "name"), "''");
        assert_eq!(of("/", "parent"), "PosixPath('/')");
        assert_eq!(of("a", "parent"), "PosixPath('.')");
        assert_eq!(of(".", "parent"), "PosixPath('.')");
        assert_eq!(of("/a/b", "parts"), "('/', 'a', 'b')");
        assert_eq!(of("a/b", "parents"), "(PosixPath('a'), PosixPath('.'))");
        assert!(Path::of("a/b").is_equal(&Path::of("a//b")));
        assert!(!Path::of("a").is_equal(&"a".into()));
    }
}
