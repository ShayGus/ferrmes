//! The kind of a file for its name, such as `image/png`: `mimetypes` of Python, with the same table and the same files
//! of the computer.

use std::{collections::HashMap, fs, sync::LazyLock};

use crate::python::words;

/// The endings of Python 3.14 with their kinds. A line with `common` is no official kind.
const TABLE: &str = include_str!("mimes.tsv");
/// Files of the computer with more kinds.
const FILES: [&str; 8] = [
    "/etc/mime.types",
    "/etc/httpd/mime.types",
    "/etc/httpd/conf/mime.types",
    "/etc/apache/mime.types",
    "/etc/apache2/mime.types",
    "/usr/local/etc/httpd/conf/mime.types",
    "/usr/local/lib/netscape/mime.types",
    "/usr/local/etc/mime.types",
];
/// An ending that stands for two.
const TWO: [(&str, &str); 6] = [
    (".svgz", ".svg.gz"),
    (".tgz", ".tar.gz"),
    (".taz", ".tar.gz"),
    (".tz", ".tar.gz"),
    (".tbz2", ".tar.bz2"),
    (".txz", ".tar.xz"),
];
/// An ending that says how a file is packed.
const PACKED: [(&str, &str); 5] = [
    (".gz", "gzip"),
    (".Z", "compress"),
    (".bz2", "bzip2"),
    (".xz", "xz"),
    (".br", "br"),
];

static KINDS: LazyLock<Kinds> = LazyLock::new(|| {
    let texts = FILES
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok());
    Kinds::new(texts)
});

/// The kind of a file for its name or address, and how it is packed. Without `strict`, common kinds that are not
/// official count too.
pub fn guess(name: &str, strict: bool) -> (Option<&str>, Option<&'static str>) {
    KINDS.guess(name, strict)
}

/// All endings for a kind, the usual one first.
pub fn endings(kind: &str, strict: bool) -> Vec<&'static str> {
    KINDS.endings(kind, strict)
}

#[derive(Default)]
struct Kinds {
    official: Table,
    common: Table,
}

#[derive(Default)]
struct Table {
    kinds: HashMap<String, String>,
    endings: HashMap<String, Vec<String>>,
}

impl Table {
    fn add(&mut self, ending: &str, kind: &str) {
        self.kinds.insert(ending.to_owned(), kind.to_owned());
        let endings = self.endings.entry(kind.to_owned()).or_default();
        if !endings.iter().any(|known| known == ending) {
            endings.push(ending.to_owned());
        }
    }
}

/// The name without its ending, and the ending. A dot at the beginning of the name is no ending.
fn split(path: &str) -> (&str, &str) {
    let start = path.rfind('/').map_or(0, |slash| slash + 1);
    let name = &path[start..];
    let dots = name.len() - name.trim_start_matches('.').len();
    match name.rfind('.') {
        Some(dot) if dot >= dots => path.split_at(start + dot),
        _ => (path, ""),
    }
}

/// The path in an address such as `https://example.org/a.png?b`. A name without a scheme stays as it is.
fn path_of(address: &str) -> &str {
    let is_scheme = |scheme: &str| {
        scheme.len() > 1
            && scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
    };
    let Some((_, rest)) = address
        .split_once(':')
        .filter(|(scheme, _)| is_scheme(scheme))
    else {
        return address;
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    match rest.strip_prefix("//") {
        Some(host) => host.find('/').map_or("", |slash| &host[slash..]),
        None => rest,
    }
}

/// The kind in an address that holds the file itself, such as `data:image/png;base64,…`.
fn kind_of_data(data: &str) -> Option<&str> {
    let (head, _) = data.split_once(',')?;
    let kind = head.split(';').next().unwrap_or_default();
    Some(if kind.contains('=') || !kind.contains('/') {
        "text/plain"
    } else {
        kind
    })
}

impl Kinds {
    fn new(files: impl IntoIterator<Item = String>) -> Self {
        let mut kinds = Self::default();
        for line in TABLE.lines() {
            let mut parts = line.split('\t');
            if let (Some(ending), Some(kind)) = (parts.next(), parts.next()) {
                let table = if parts.next().is_some() {
                    &mut kinds.common
                } else {
                    &mut kinds.official
                };
                table.add(ending, kind);
            }
        }
        for file in files {
            for line in file.lines() {
                let mut parts = words(line).take_while(|word| !word.starts_with('#'));
                if let Some(kind) = parts.next() {
                    for ending in parts {
                        kinds.official.add(&format!(".{ending}"), kind);
                    }
                }
            }
        }
        kinds
    }

    fn guess<'t>(&'t self, name: &'t str, strict: bool) -> (Option<&'t str>, Option<&'static str>) {
        if let Some(data) = name.strip_prefix("data:") {
            return (kind_of_data(data), None);
        }
        let (mut base, mut ending) = split(path_of(name));
        let long;
        let two = |ending: &str| {
            let small = ending.to_lowercase();
            TWO.iter()
                .find(|(one, _)| *one == small)
                .map(|(_, two)| *two)
        };
        if let Some(two) = two(ending) {
            long = format!("{base}{two}");
            (base, ending) = split(&long);
        }
        let packed = PACKED.iter().find(|(one, _)| *one == ending);
        if packed.is_some() {
            (_, ending) = split(base);
        }
        let ending = ending.to_lowercase();
        let kind = self.official.kinds.get(&ending);
        let kind = kind.or_else(|| self.common.kinds.get(&ending).filter(|_| !strict));
        (kind.map(String::as_str), packed.map(|(_, how)| *how))
    }

    fn endings(&self, kind: &str, strict: bool) -> Vec<&str> {
        let kind = kind.to_lowercase();
        let mut all: Vec<&str> = Vec::new();
        for table in [Some(&self.official), (!strict).then_some(&self.common)] {
            for ending in table
                .and_then(|table| table.endings.get(&kind))
                .into_iter()
                .flatten()
            {
                if !all.contains(&ending.as_str()) {
                    all.push(ending);
                }
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_follows_from_the_ending() {
        let kinds = Kinds::new([]);
        for (name, kind, packed) in [
            ("a.png", Some("image/png"), None),
            ("/tmp/x.y/A.JPG", Some("image/jpeg"), None),
            ("a.tar.gz", Some("application/x-tar"), Some("gzip")),
            ("a.tgz", Some("application/x-tar"), Some("gzip")),
            ("a.svgz", Some("image/svg+xml"), Some("gzip")),
            ("notes.gz", None, Some("gzip")),
            (".png", None, None),
            ("png", None, None),
            ("https://example.org/a.mp3?x=.png", Some("audio/mpeg"), None),
            ("https://example.org", None, None),
            ("data:image/png;base64,AA==", Some("image/png"), None),
            ("data:,AA==", Some("text/plain"), None),
        ] {
            assert_eq!(kinds.guess(name, true), (kind, packed), "{name}");
        }
        assert_eq!(kinds.guess("a.xul", true).0, None);
        assert_eq!(kinds.guess("a.xul", false).0, Some("text/xul"));
    }

    #[test]
    fn a_file_of_the_computer_adds_kinds() {
        let file = "# comment\napplication/x-new new nw # more\napplication/x-empty\n";
        let kinds = Kinds::new([file.to_owned()]);
        assert_eq!(kinds.guess("a.nw", true).0, Some("application/x-new"));
        assert_eq!(kinds.endings("application/x-new", true), [".new", ".nw"]);
        assert_eq!(kinds.endings("IMAGE/JPEG", true)[0], ".jpg");
    }
}
