//! Python's file type choices affect multipart headers, quoted files and
//! the suffix of a downloaded Relay attachment. The platform's mime.types
//! files extend the interpreter defaults in their original order.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
};

use indexmap::IndexMap;
use serde::Deserialize;
use tokio::{sync::OnceCell, task::spawn_blocking};

use crate::url::SplitUrl;

pub(crate) const BINARY: &str = "application/octet-stream";

/// Telegram's `InputFile` opts into the additional, nonstandard types.
#[derive(Clone, Copy)]
pub(crate) enum Scope {
    Strict,
    IncludeCommon,
}

#[derive(Deserialize)]
pub(crate) struct Registry {
    types: IndexMap<String, String>,
    common: HashMap<String, String>,
    compressed: HashSet<String>,
    suffixes: HashMap<String, String>,
    files: Vec<PathBuf>,
    #[serde(skip)]
    first: HashMap<String, String>,
}

pub(crate) async fn types() -> io::Result<&'static Registry> {
    static TYPES: OnceCell<Registry> = OnceCell::const_new();
    TYPES
        .get_or_try_init(|| async { spawn_blocking(Registry::system).await? })
        .await
}

/// Gives `mimetypes.guess_type(name)[0]` of Python, with the tables of this computer.
///
/// # Errors
///
/// A table of this computer is not readable.
pub async fn media_types() -> io::Result<impl Fn(&str) -> Option<String> + Send + Sync> {
    let types = types().await?;
    Ok(|name: &str| types.guess(name, Scope::Strict))
}

impl Registry {
    fn defaults() -> io::Result<Self> {
        let mut db: Self = serde_json::from_str(include_str!("mime_types.json"))?;
        for (ext, mime) in &db.types {
            db.first.entry(mime.clone()).or_insert_with(|| ext.clone());
        }
        Ok(db)
    }

    fn system() -> io::Result<Self> {
        let mut db = Self::defaults()?;
        for path in std::mem::take(&mut db.files) {
            // Python consults only regular files, in the order of knownfiles.
            if path.is_file() {
                db.add(&fs::read_to_string(path)?);
            }
        }
        Ok(db)
    }

    fn add(&mut self, table: &str) {
        for line in table.lines() {
            let mut words = line.split_whitespace().take_while(|s| !s.starts_with('#'));
            let Some(mime) = words.next() else { continue };
            for suffix in words {
                let ext = format!(".{suffix}");
                // A later definition wins for uploads. Reverse lookups keep
                // the first extension even if it was reassigned later.
                self.first
                    .entry(mime.to_owned())
                    .or_insert_with(|| ext.clone());
                self.types.insert(ext, mime.to_owned());
            }
        }
    }

    pub(crate) fn guess(&self, name: &str, scope: Scope) -> Option<String> {
        let url = SplitUrl::new(name).ok()?;
        let path = match url.scheme.as_str() {
            "data" => {
                let (spec, _) = url.path.split_once(',')?;
                let mime = spec.split_once(';').map_or(spec, |(mime, _)| mime);
                return Some(if mime.contains('/') && !mime.contains('=') {
                    mime.to_owned()
                } else {
                    "text/plain".to_owned()
                });
            }
            scheme if scheme.len() > 1 => url.path.as_str(),
            _ => name,
        };
        let file = path.rsplit('/').next()?;
        let (base, suffix) = split(file)?;
        let expanded = self.suffixes.get(&suffix.to_lowercase());
        let (base, suffix) = match expanded {
            Some(pair) => split(pair)?,
            None => (base, suffix),
        };
        let suffix = if self.compressed.contains(suffix) {
            // Suffix aliases such as .tgz expand to .tar.gz.
            if expanded.is_some() {
                base
            } else {
                split(base)?.1
            }
        } else {
            suffix
        };
        let key = suffix.to_lowercase();
        self.types
            .get(&key)
            .or_else(|| match scope {
                Scope::Strict => None,
                Scope::IncludeCommon => self.common.get(&key),
            })
            .cloned()
    }

    pub(crate) fn extension(&self, media_type: &str) -> &str {
        self.known_extension(media_type).unwrap_or(".bin")
    }

    /// `mimetypes.guess_extension(media_type)`.
    pub(crate) fn known_extension(&self, media_type: &str) -> Option<&str> {
        self.first
            .get(&media_type.to_lowercase())
            .map(String::as_str)
    }
}

/// Leading dots alone do not mark an extension, including in `..name`.
fn split(name: &str) -> Option<(&str, &str)> {
    let (base, suffix) = name.split_at(name.rfind('.')?);
    (!base.trim_start_matches('.').is_empty()).then_some((base, suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::read_json;
    use serde_json::Value;

    #[test]
    fn upload_types_and_download_extensions_match_the_pinned_clients() {
        let answers: Value = read_json("mime_answers.json");
        let mut db = Registry::defaults().unwrap();
        db.add(answers["table"].as_str().unwrap());
        let uploads = answers["uploads"].as_array().unwrap();
        assert_eq!(uploads.len(), 38);
        for row in uploads {
            let name = row["name"].as_str().unwrap();
            let mime = db.guess(name, Scope::Strict);
            assert_eq!(serde_json::json!(mime), row["mime"], "{name}");
            assert_eq!(mime.as_deref().unwrap_or(BINARY), row["httpx"], "{name}");
            let telegram = db.guess(name, Scope::IncludeCommon);
            assert_eq!(
                telegram.as_deref().unwrap_or(BINARY),
                row["telegram"],
                "{name}"
            );
        }
        let downloads = answers["downloads"].as_array().unwrap();
        assert_eq!(downloads.len(), 35);
        for row in downloads {
            if row["name"].is_null() {
                let mime = row["mime"].as_str().unwrap().split(';').next().unwrap();
                assert_eq!(db.extension(mime), row["suffix"], "{mime}");
            }
        }
    }
}
