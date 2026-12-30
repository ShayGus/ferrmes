//! `read_file` of a document whose text is inside of another format (`tools/builtin/files/extract.py`), and of an old
//! result of a tool.

use std::{
    io::{self, Read},
    sync::LazyLock,
};

use ferrmes_tools::pageable_archive_text;
use pyo3::{
    PyErr, PyResult, Python,
    exceptions::PyValueError,
    types::{PyAnyMethods, PyBytes},
};
use regex::Regex;
use serde_json::{Map, Value};

use crate::{
    kinds::is_database,
    operations::{Found, MOST_BYTES, no_file, unreadable},
    pages::numbered,
    posix::extension,
    python::{self, encode, with_commas},
    read_tool::{Lines, limit_chars},
    regex,
    script::Script,
    task::Task,
    version::Version,
};

/// The number of a line, `|` and the line feed.
const GUTTER: usize = 16;
/// `EXTRACTABLE_EXTENSIONS`
const DOCUMENTS: &[&str] = &[".ipynb", ".docx", ".xlsx", ".db", ".sqlite", ".sqlite3"];
/// `ANYDOC_EXTENSIONS`: only with the package `firecrawl-anydoc`.
const OTHER_DOCUMENTS: &[&str] = &[
    ".doc", ".docm", ".ppt", ".pps", ".pot", ".pptx", ".pptm", ".ppsx", ".ppsm", ".xls", ".xlsm",
    ".xlsb", ".odt", ".ods", ".odp", ".rtf", ".epub", ".pdf",
];

static READERS: Script = Script::new(c"ferrmes_file_documents", include_str!("documents.py"));

/// Why a document has no text.
enum NoText {
    /// The document is damaged, or has no text.
    Because(String),
    /// An error that Hermes does not expect. The model gets only its text.
    Raised(String),
    /// Hermes reads the file as if it were no document.
    Unknown,
}

impl Task<'_> {
    /// Nothing for a file that is no document: then its bytes are its text. `path` is the one of the model.
    pub(crate) fn read_document(
        &self,
        path: &str,
        resolved: &str,
        lines: Lines<'_>,
    ) -> Option<Result<Map<String, Value>, String>> {
        // A result has one long line of JSON. The usual limit for a line would cut it, and nothing could show the rest.
        static OLD_RESULT: LazyLock<Regex> =
            LazyLock::new(|| regex(r"(?:^|[/\\])cache[/\\]pruned[/\\][^/\\]+\.(?:json|txt)$"));
        if OLD_RESULT.is_match(resolved) {
            let bytes = self.bytes_of_document(resolved).ok()?;
            let width = self
                .ctx
                .output_limits
                .max_line_length
                .min(self.settings.max_read_chars.saturating_sub(GUTTER))
                .max(1);
            let (text, is_wrapped) =
                pageable_archive_text(&String::from_utf8_lossy(&bytes), resolved, width);
            let document = Document {
                text,
                size: bytes.len(),
                wrapped_at: is_wrapped.then_some(width),
            };
            return Some(Ok(document.page(self, resolved, lines)));
        }
        let extension = extension(resolved);
        let kind = extension.as_str();
        if !(DOCUMENTS.contains(&kind) || OTHER_DOCUMENTS.contains(&kind) && has_converter()) {
            return None;
        }
        let document = self
            .bytes_of_document(resolved)
            .map_err(NoText::Because)
            .and_then(|bytes| {
                Ok(Document {
                    text: self.text_of_document(resolved, &bytes)?,
                    size: bytes.len(),
                    wrapped_at: None,
                })
            });
        match document {
            Ok(document) => Some(Ok(document.page(self, resolved, lines))),
            Err(NoText::Raised(error)) => Some(Err(error)),
            Err(NoText::Because(reason)) if kind != ".ipynb" => Some(Err(format!(
                "Cannot read '{path}' ({kind}): document extraction failed — {reason}. Use terminal utilities to \
                 inspect or convert the file."
            ))),
            Err(NoText::Because(_) | NoText::Unknown) => None,
        }
    }

    /// `read_file_bytes`
    fn bytes_of_document(&self, path: &str) -> Result<Vec<u8>, String> {
        if let Some(failure) = self.shell_failure() {
            return Err(failure);
        }
        match self.find(path) {
            Found::Missing => return Err(format!("File not found: {path}")),
            Found::NoFile => return Err(no_file(path)),
            Found::File { size } if size > MOST_BYTES => {
                return Err(format!(
                    "File is too large ({} bytes, limit is {})",
                    with_commas(size),
                    with_commas(MOST_BYTES)
                ));
            }
            Found::File { .. } => {}
        }
        let bytes = if is_database(path) {
            self.read_with_cat(path)
        } else {
            self.open(path).and_then(|mut file| {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            })
        };
        bytes.map_err(|_| unreadable(path))
    }

    /// When this process closes a file, it loses all locks that it has on this file, and it can have this database open. So
    /// another process reads it.
    fn read_with_cat(&self, path: &str) -> io::Result<Vec<u8>> {
        let cat = self.find_program("cat").ok_or(io::ErrorKind::NotFound)?;
        let output = self.command(&cat, &["--", path], "/").output()?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&output.stderr)))
        }
    }

    /// `extract_document_bytes`
    fn text_of_document(&self, path: &str, bytes: &[u8]) -> Result<String, NoText> {
        let pdftotext = self.find_program("pdftotext");
        Python::try_attach(|python| {
            let text = || -> PyResult<String> {
                READERS
                    .module(python)?
                    .getattr("extract")?
                    .call1((
                        PyBytes::new(python, bytes),
                        PyBytes::new(python, &encode(path)),
                        pdftotext,
                    ))?
                    .extract()
            };
            text().map_err(|error| why(python, &error))
        })
        .unwrap_or(Err(NoText::Unknown))
    }
}

fn has_converter() -> bool {
    let answer = Python::try_attach(|python| {
        READERS
            .module(python)?
            .getattr("has_converter")?
            .call0()?
            .extract()
    });
    answer.is_some_and(|answer: PyResult<bool>| {
        answer.unwrap_or_else(|error| {
            tracing::warn!(%error, "the readers of documents do not work");
            false
        })
    })
}

fn why(python: Python<'_>, error: &PyErr) -> NoText {
    let is_expected = READERS
        .module(python)
        .and_then(|module| module.getattr("ExtractionError"))
        .is_ok_and(|expected| error.matches(python, expected).unwrap_or_default());
    let message = error.value(python).to_string();
    if is_expected {
        NoText::Because(message)
    } else if error.is_instance_of::<PyValueError>(python) {
        NoText::Unknown
    } else {
        NoText::Raised(message)
    }
}

struct Document {
    text: String,
    /// The bytes of the file.
    size: usize,
    /// The lines of this text are parts of longer ones.
    wrapped_at: Option<usize>,
}

impl Document {
    fn page(self, task: &Task<'_>, resolved: &str, wanted: Lines<'_>) -> Map<String, Value> {
        let lines: Vec<&str> = python::lines(&self.text).collect();
        let total = i64::try_from(lines.len()).unwrap_or(i64::MAX);
        let offset = wanted.start(total);
        let end = offset.saturating_add(wanted.limit).saturating_sub(1);
        let place = |line: i64| usize::try_from(line).unwrap_or(usize::MAX).min(lines.len());
        let page = &lines[place(offset - 1)..place(end)];
        let (content, is_line_cut) = numbered(
            page.iter().copied(),
            offset,
            task.ctx.output_limits.max_line_length,
        );
        let is_partial = total > end;

        let mut answer = Map::new();
        let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
        put("content", content.into());
        put("total_lines", total.into());
        put("file_size", self.size.into());
        put("truncated", is_partial.into());
        put("extracted_document", true.into());
        if is_line_cut {
            put("truncated_lines", true.into());
        }
        if let Some(width) = self.wrapped_at {
            put("long_lines_wrapped_at", width.into());
        }
        if is_partial {
            put(
                "hint",
                format!(
                    "Use offset={} to continue reading (showing {offset}-{end} of {total} lines)",
                    end + 1
                )
                .into(),
            );
        }
        let is_cut =
            limit_chars(&mut answer, offset, total, task.settings.max_read_chars).is_some();
        let is_redacted = task.hide_keys(&mut answer, resolved);
        if offset == 1 && !is_partial && !is_cut && !is_redacted && !is_line_cut {
            task.state.forget_reads_of(resolved, &task.id);
            // A read of a database here would drop the locks that this process has on it.
            let version = if crate::kinds::is_database(resolved) {
                None
            } else {
                Version::read(resolved)
            };
            task.state
                .ledger(|ledger| ledger.saw(&task.id, resolved, version, true));
        }
        answer
    }
}
