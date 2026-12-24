//! A text file that a person sends. The agent gets its content together with the message.

use std::{fs, io, path::Path};

const ENDINGS: &[&str] = &[
    "txt", "md", "csv", "json", "xml", "yaml", "yml", "log", "py", "js", "ts", "html", "css",
];
/// The other chat apps have the same limit.
pub(super) const MOST_BYTES: u64 = 100 * 1024;

/// What is in a file that has a text.
pub(super) enum Content {
    Text(String),
    /// It has more than [`MOST_BYTES`].
    TooLarge(u64),
}

/// The content of a file, or `None` when its name does not say that it is a text.
pub(super) fn read(path: &Path) -> Option<io::Result<Content>> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    ENDINGS.contains(&ending.as_str()).then(|| read_text(path))
}

fn read_text(path: &Path) -> io::Result<Content> {
    let size = fs::metadata(path)?.len();
    if size > MOST_BYTES {
        return Ok(Content::TooLarge(size));
    }
    let bytes = fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // Python reads each end of a line as `\n`.
    Ok(Content::Text(
        text.replace("\r\n", "\n").replace('\r', "\n"),
    ))
}

/// The message with the content of the file before it.
pub(super) fn before(name: &str, content: &str, message: &str) -> String {
    let content = format!("[Content of {name}]:\n{content}");
    if message.is_empty() {
        content
    } else {
        format!("{content}\n\n{message}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn only_a_small_text_file_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: &str, content: &[u8]| {
            let path = folder.path().join(name);
            fs::write(&path, content).unwrap();
            path
        };
        let read = |path: PathBuf| match read(&path) {
            Some(Ok(Content::Text(text))) => Some(text),
            Some(Ok(Content::TooLarge(size))) => Some(format!("{size} bytes")),
            Some(Err(_)) => Some("broken".to_owned()),
            None => None,
        };
        let text = "\u{feff}a\r\nb\rc".as_bytes();
        assert_eq!(read(file("a.TXT", text)).as_deref(), Some("a\nb\nc"));
        assert_eq!(read(file("a.png", text)), None);
        assert_eq!(
            read(file("a.md", &vec![b'a'; 102_401])).as_deref(),
            Some("102401 bytes")
        );
        assert_eq!(
            read(folder.path().join("none.md")).as_deref(),
            Some("broken")
        );
        assert_eq!(before("a", "b", ""), "[Content of a]:\nb");
        assert_eq!(before("a", "b", "c"), "[Content of a]:\nb\n\nc");
    }
}
