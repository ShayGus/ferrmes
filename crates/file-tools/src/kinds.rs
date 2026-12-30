//! Which files are not text, by their names (`tools/builtin/files/binary.py`).

/// Pictures, films, sounds, archives, programs, documents, fonts, byte code, databases, designs, Flash and locks. `.pdf`
/// is not here, because a person can write the text of a PDF.
const BINARY: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".ico", ".webp", ".tiff", ".tif", ".mp4", ".mov",
    ".avi", ".mkv", ".webm", ".wmv", ".flv", ".m4v", ".mpeg", ".mpg", ".mp3", ".wav", ".ogg",
    ".flac", ".aac", ".m4a", ".wma", ".aiff", ".opus", ".zip", ".tar", ".gz", ".bz2", ".7z",
    ".rar", ".xz", ".z", ".tgz", ".iso", ".exe", ".dll", ".so", ".dylib", ".bin", ".o", ".a",
    ".obj", ".lib", ".app", ".msi", ".deb", ".rpm", ".doc", ".docx", ".xls", ".xlsx", ".ppt",
    ".pptx", ".odt", ".ods", ".odp", ".ttf", ".otf", ".woff", ".woff2", ".eot", ".pyc", ".pyo",
    ".class", ".jar", ".war", ".ear", ".node", ".wasm", ".rlib", ".sqlite", ".sqlite3", ".db",
    ".mdb", ".idx", ".psd", ".ai", ".eps", ".sketch", ".fig", ".xd", ".blend", ".3ds", ".max",
    ".swf", ".fla", ".lockb", ".dat", ".data",
];
/// Documents that are never plain text. `read_file` shows their text, so the model can try to write it back.
const DOCUMENTS: &[&str] = &[
    ".doc", ".docx", ".docm", ".xls", ".xlsx", ".xlsm", ".xlsb", ".ppt", ".pps", ".pot", ".pptx",
    ".pptm", ".ppsx", ".ppsm", ".odt", ".ods", ".odp", ".rtf", ".epub",
];
const DATABASES: &[&str] = &[".db", ".sqlite", ".sqlite3"];

/// From the last dot of the whole path (`_lower_suffix`).
fn lower_extension(path: &str) -> String {
    path.rfind('.')
        .map_or_else(String::new, |dot| path[dot..].to_lowercase())
}

/// The extension of the database for its journal: `.db` for `.db-wal`.
fn database_of(extension: &str) -> Option<&str> {
    ["-wal", "-shm", "-journal"]
        .iter()
        .filter_map(|marker| extension.strip_suffix(marker))
        .find(|base| DATABASES.contains(base))
}

fn is_one_of(path: &str, extensions: &[&str]) -> bool {
    let extension = lower_extension(path);
    extensions.contains(&database_of(&extension).unwrap_or(&extension))
}

pub(crate) fn is_database(path: &str) -> bool {
    DATABASES.contains(&lower_extension(path).as_str())
}

/// `x.db-wal`, `x.sqlite3-shm` and `x.db-journal`
pub(crate) fn is_journal(path: &str) -> bool {
    database_of(&lower_extension(path)).is_some()
}

pub(crate) fn is_binary(path: &str) -> bool {
    is_one_of(path, BINARY)
}

pub(crate) fn is_document(path: &str) -> bool {
    is_one_of(path, DOCUMENTS)
}

pub(crate) fn is_pdf(path: &str) -> bool {
    path.to_lowercase().ends_with(".pdf")
}
