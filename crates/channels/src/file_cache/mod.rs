//! The files that came with messages. A chat app deletes its own copy soon.

mod download;
mod sniff;
#[cfg(test)]
mod tests;
mod types;
pub(crate) use types::{document_extension, media_type};

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use tracing::debug;
use uuid::Uuid;

use crate::{channel::LOG, python, text::first_characters};

/// The folders for files in the home of ferrmes.
///
/// Its methods write to the disk and wait for it.
#[derive(Clone)]
pub struct FileCache {
    home: PathBuf,
    urls: crate::UrlPolicy,
    download_retries: u32,
    most_bytes: Option<u64>,
    close_folder: Option<CloseFolder>,
}

/// Keeps other users out of a folder.
pub type CloseFolder = Arc<dyn Fn(&Path) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Audio,
    Video,
    Document,
}

/// What a chat app says about a file. It can be wrong.
#[derive(Clone, Copy, Debug, Default)]
pub struct FileHint<'a> {
    pub name: &'a str,
    pub media_type: &'a str,
    /// The kind, if the name and the type do not say another one.
    pub kind: Option<FileKind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedFile {
    pub path: PathBuf,
    pub media_type: String,
    pub kind: FileKind,
    /// The name for the agent.
    pub display_name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("Inbound {kind} payload is too large ({size} bytes > {most} bytes)")]
    TooLarge {
        kind: &'static str,
        size: usize,
        most: u64,
    },
    /// For example the page of an error in place of an image.
    #[error("Refusing to cache non-image data as {extension} (starts with: {start})")]
    NotAnImage { extension: String, start: String },
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl FileKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Document => "document",
        }
    }

    /// The folder, and the one of an older Hermes.
    fn folders(self) -> (&'static str, &'static str) {
        match self {
            Self::Image => ("cache/images", "image_cache"),
            Self::Audio => ("cache/audio", "audio_cache"),
            Self::Video => ("cache/videos", "video_cache"),
            Self::Document => ("cache/documents", "document_cache"),
        }
    }
}

impl FileCache {
    /// The profile that owns the cache and the channel's other state.
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// `most_bytes` is `gateway.max_inbound_media_bytes`. As in Hermes, 0 is no limit. Without `close_folder`, the folders get the usual rights,
    /// because a package manager owns the home.
    #[must_use]
    pub fn new(home: PathBuf, most_bytes: Option<u64>, close_folder: Option<CloseFolder>) -> Self {
        Self {
            home,
            urls: crate::UrlPolicy::default(),
            download_retries: 2,
            most_bytes: most_bytes.filter(|most| *most > 0),
            close_folder,
        }
    }

    /// Saves a file of any type. There is no file if the chat app says that it is an image, and it is none.
    ///
    /// # Errors
    ///
    /// If the file is too large, or if the disk does not take it.
    pub fn save(&self, data: &[u8], hint: &FileHint<'_>) -> Result<Option<CachedFile>, CacheError> {
        let media_type = hint.media_type.to_lowercase();
        let extension = types::extension(hint.name, &media_type);
        let display_name = if hint.name.is_empty() {
            let name = extension.trim_start_matches('.');
            if name.is_empty() { "file" } else { name }.to_owned()
        } else {
            types::display_name(hint.name)
        };
        let fits = |kind: FileKind| {
            media_type.starts_with(&format!("{}/", kind.as_str()))
                || self::media_type(kind, &extension).is_some()
                || hint.kind == Some(kind)
        };
        let kinds = [FileKind::Image, FileKind::Video, FileKind::Audio];
        let Some(kind) = kinds.into_iter().find(|kind| fits(*kind)) else {
            let name = match (hint.name, extension.as_str()) {
                ("", "") => "document.bin".to_owned(),
                ("", extension) => format!("document{extension}"),
                (name, _) => name.to_owned(),
            };
            let known = self::media_type(FileKind::Document, &extension);
            return Ok(Some(CachedFile {
                path: self.save_document(data, &name)?,
                media_type: match (known, media_type.as_str()) {
                    (Some(known), _) => known.to_owned(),
                    (None, "") => "application/octet-stream".to_owned(),
                    (None, _) => media_type,
                },
                kind: FileKind::Document,
                display_name,
            }));
        };
        let (extension, usual_type) = match self::media_type(kind, &extension) {
            Some(media_type) => (extension.as_str(), media_type),
            None => types::usual(kind),
        };
        let path = match kind {
            FileKind::Image => match self.save_image(data, extension) {
                Err(CacheError::NotAnImage { .. } | CacheError::TooLarge { .. }) => {
                    return Ok(None);
                }
                path => path?,
            },
            FileKind::Audio => self.save_audio(data, extension)?,
            _ => self.save_video(data, extension)?,
        };
        // The type of a video comes only from its name.
        let keeps_type =
            kind != FileKind::Video && media_type.starts_with(&format!("{}/", kind.as_str()));
        Ok(Some(CachedFile {
            path,
            media_type: if keeps_type {
                media_type
            } else {
                usual_type.to_owned()
            },
            kind,
            display_name,
        }))
    }

    /// Saves an image.
    ///
    /// # Errors
    ///
    /// If it is no image or too large, or if the disk does not take it.
    pub fn save_image(&self, data: &[u8], extension: &str) -> Result<PathBuf, CacheError> {
        self.check_size(data, FileKind::Image)?;
        if !sniff::is_image(data) {
            let start = String::from_utf8_lossy(&data[..data.len().min(80)]);
            return Err(CacheError::NotAnImage {
                extension: extension.to_owned(),
                start: python::str_repr(&start),
            });
        }
        self.write(FileKind::Image, "img", extension, data)
    }

    /// Saves a sound. The content decides about the extension, because chat apps often give a wrong one.
    ///
    /// # Errors
    ///
    /// If it is too large, or if the disk does not take it.
    pub fn save_audio(&self, data: &[u8], extension: &str) -> Result<PathBuf, CacheError> {
        self.check_size(data, FileKind::Audio)?;
        let extension = match sniff::audio_extension(data) {
            Some(extension) => extension.to_owned(),
            None => format!(".{}", extension.strip_prefix('.').unwrap_or(extension)),
        };
        self.write(FileKind::Audio, "audio", &extension, data)
    }

    /// Saves a video.
    ///
    /// # Errors
    ///
    /// If it is too large, or if the disk does not take it.
    pub fn save_video(&self, data: &[u8], extension: &str) -> Result<PathBuf, CacheError> {
        self.check_size(data, FileKind::Video)?;
        self.write(FileKind::Video, "video", extension, data)
    }

    /// Saves another file. The end of its path is the name that the sender gave to it.
    ///
    /// # Errors
    ///
    /// If the disk does not take it.
    pub fn save_document(&self, data: &[u8], name: &str) -> Result<PathBuf, CacheError> {
        // The path stands in the text for the agent, and `@` would point to a file there.
        let name = types::last_part(name).replace('\0', "").replace('@', "_");
        let name = match python::strip(&name) {
            "" | "." | ".." => "document",
            name => name,
        };
        let path = self
            .folder(FileKind::Document)?
            .join(format!("doc_{}_{name}", random_name()));
        fs::write(&path, data)?;
        Ok(path)
    }

    /// Deletes the files that are older than `age`, and says how many. A file that cannot be deleted stays.
    ///
    /// # Errors
    ///
    /// If the folder is missing, and cannot be made.
    pub fn delete_old(&self, kind: FileKind, age: Duration) -> io::Result<usize> {
        let oldest = SystemTime::now() - age;
        let Ok(files) = fs::read_dir(self.folder(kind)?) else {
            return Ok(0);
        };
        let is_old = |path: &PathBuf| {
            fs::metadata(path).is_ok_and(|file| {
                file.is_file() && file.modified().is_ok_and(|changed| changed < oldest)
            })
        };
        let deleted = files
            .flatten()
            .map(|file| file.path())
            .filter(is_old)
            .filter(|path| fs::remove_file(path).is_ok());
        Ok(deleted.count())
    }

    fn check_size(&self, data: &[u8], kind: FileKind) -> Result<(), CacheError> {
        match self.most_bytes {
            Some(most) if data.len() as u64 > most => Err(CacheError::TooLarge {
                kind: kind.as_str(),
                size: data.len(),
                most,
            }),
            _ => Ok(()),
        }
    }

    /// Writes a file that only the owner can read.
    fn write(
        &self,
        kind: FileKind,
        start: &str,
        extension: &str,
        data: &[u8],
    ) -> Result<PathBuf, CacheError> {
        let name = format!("{start}_{}{extension}", random_name());
        let path = self.folder(kind)?.join(name);
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)?;
        file.write_all(data)?;
        Ok(path)
    }

    /// Finds the folder, and makes it if it is missing.
    pub(crate) fn folder(&self, kind: FileKind) -> io::Result<PathBuf> {
        self.folder_for_store(kind, false)
    }

    pub(crate) fn folder_for_store(&self, kind: FileKind, private: bool) -> io::Result<PathBuf> {
        let (folder, old) = kind.folders();
        let old = self.home.join(old);
        let folder = if is_in_use(&old) {
            old
        } else {
            self.home.join(folder)
        };
        self.make_folder(&folder,private).inspect_err(|error| {
            let reason = error.raw_os_error().map_or_else(
                || error.to_string(),
                |number| format!("{}: {}", python::os_error(number), python::str_repr(&folder.to_string_lossy())),
            );
            debug!(target: LOG, "media cache dir creation failed for {}: {reason}", folder.display());
        })?;
        Ok(folder)
    }

    fn make_folder(&self, folder: &Path, private: bool) -> io::Result<()> {
        let Some(close_folder) = &self.close_folder else {
            return DirBuilder::new()
                .recursive(true)
                .mode(if private { 0o700 } else { 0o777 })
                .create(folder);
        };
        // Like Path.mkdir(parents=True), try the leaf first. A parent that is
        // a file must report ENOTDIR for the leaf, not EEXIST for the parent.
        let create = || DirBuilder::new().mode(0o700).create(folder);
        let result = match create() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Some(parent) = folder.parent() {
                    fs::create_dir_all(parent)?;
                }
                create()
            }
            result => result,
        };
        match result {
            Err(error) if !folder.is_dir() => return Err(error),
            _ => close_folder(folder),
        }
        Ok(())
    }
}

/// If an older Hermes left files there. An empty folder does not count.
fn is_in_use(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(mut files) => files.next().is_some(),
        // Files that nobody can see can still be there.
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

fn random_name() -> String {
    let name = Uuid::new_v4().simple().to_string();
    first_characters(&name, 12).to_owned()
}
