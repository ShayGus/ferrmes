//! Paths in the form that Python has for them.
//!
//! A name in the file system is bytes, and a text of Python is not. Python puts the byte `NN` as `\udcNN` in a text if it
//! is no part of a character.

use std::{
    env,
    ffi::{OsStr, OsString},
    fmt,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use ferrmes_types::{CodePoint, Wtf8Buf};

/// The text that Python has for a path.
pub(crate) fn path_text(path: &(impl AsRef<OsStr> + ?Sized)) -> Wtf8Buf {
    let mut text = Wtf8Buf::new();
    for part in path.as_ref().as_bytes().utf8_chunks() {
        text.push_str(part.valid());
        for byte in part.invalid() {
            text.push(CodePoint::from(0xDC00 + u16::from(*byte)));
        }
    }
    text
}

/// The path in a message. An unknown byte looks as it does when Hermes writes the message to stderr.
pub(crate) fn show_path(path: &(impl AsRef<OsStr> + ?Sized)) -> impl fmt::Display {
    ShownPath(path.as_ref())
}

struct ShownPath<'a>(&'a OsStr);

impl fmt::Display for ShownPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in self.0.as_bytes().utf8_chunks() {
            f.write_str(part.valid())?;
            for byte in part.invalid() {
                write!(f, "\\udc{byte:02x}")?;
            }
        }
        Ok(())
    }
}

/// `os.path.abspath`: it takes `..` away by the names only, also behind a link.
pub(crate) fn abspath(path: &Path) -> PathBuf {
    let folder = if path.is_absolute() {
        None
    } else {
        env::current_dir().ok()
    };
    let path = folder.map_or_else(|| path.to_owned(), |folder| folder.join(path));
    OsString::from_vec(normpath(path.as_os_str().as_bytes())).into()
}

/// `os.path.normpath`: the path without `.`, `..` and double slashes. It does not look at the disk. Two slashes at the
/// start stay, because they can have a meaning of their own.
pub(crate) fn normpath(path: &[u8]) -> Vec<u8> {
    let mut parts: Vec<&[u8]> = Vec::new();
    let is_absolute = path.starts_with(b"/");
    for part in path.split(|byte| *byte == b'/') {
        match part {
            b"" | b"." => {}
            b".." if parts.last().is_some_and(|last| *last != b"..") => {
                parts.pop();
            }
            b".." if is_absolute => {}
            part => parts.push(part),
        }
    }
    let root: &[u8] = match path {
        [b'/', b'/', b'/', ..] => b"/",
        [b'/', b'/', ..] => b"//",
        [b'/', ..] => b"/",
        _ if parts.is_empty() => b".",
        _ => b"",
    };
    [root, &parts.join(&b'/')].concat()
}

#[cfg(test)]
mod tests {
    use super::{super::repr::str_repr, *};

    /// The answers are those of Python 3.
    #[test]
    fn a_path_gets_the_form_of_python() {
        for (path, expected) in [
            ("/../a", "/a"),
            ("../../a", "../../a"),
            ("a/../../b", "../b"),
            ("a/./b//c/", "a/b/c"),
            ("a/..", "."),
            ("", "."),
            ("/..", "/"),
            ("//a/b", "//a/b"),
            ("//", "//"),
            ("///a", "/a"),
        ] {
            let normal = normpath(path.as_bytes());
            assert_eq!(String::from_utf8(normal).unwrap(), expected, "{path}");
        }
        let here = env::current_dir().unwrap();
        assert_eq!(abspath(Path::new("a/../b")), here.join("b"));
        assert_eq!(abspath(Path::new("")), here);
    }

    /// The texts are those of `os.fsdecode` in Python 3.14. It takes each byte alone, also the three bytes of half of a
    /// surrogate pair.
    #[test]
    fn an_unknown_byte_has_the_form_of_python() {
        for (name, text) in [
            (b"caf\xc3\xa9".as_slice(), "café"),
            (b"a\xffb", r"a\udcffb"),
            (b"\xe2\x82", r"\udce2\udc82"),
            (b"\xed\xa0\x80", r"\udced\udca0\udc80"),
        ] {
            let name = OsStr::from_bytes(name);
            assert_eq!(show_path(name).to_string(), text);
            assert_eq!(str_repr(&path_text(name)), format!("'{text}'"));
        }
    }
}
