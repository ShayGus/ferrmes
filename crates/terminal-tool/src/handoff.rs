//! The secret exports that go from one command to the next in memory, never in a file.
//!
//! The snapshot of a shell is a file with its exports. A command sends each secret export through a pipe and puts only
//! the id of this dump in the first line of the file. The next command gets the open file and a pipe with the secrets of
//! exactly that dump. The rules are copied from `terminal_backends/local_secret_handoff.py` of Hermes Agent v1.0.8 (MIT,
//! see `test-kit/HERMES-LICENSE`).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, PipeReader, PipeWriter, Read as _, Write as _};
use std::os::unix::fs::FileExt as _;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use crate::errors::of_system;
use crate::script::is_shell_name;

/// The most that one dump can hold. An export without end must not fill the memory of the program.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// How many dumps stay beside the one that the file names. With two commands at a time, the last one to report is not
/// always the last one to write the file.
const WAITING_DUMPS: usize = 8;
/// A pipe takes this much at once on each system.
const PIPE_BYTES: usize = 4096;
const FIRST_LINE: &[u8] = b"__hermes_sgen=";

/// The name of a variable and the line of bash that declares it. The value can have bytes that are no text.
type Declaration = (String, Vec<u8>);

#[derive(Debug, Default)]
struct Dumps {
    by_generation: Vec<(String, Vec<Declaration>)>,
    names: BTreeSet<String>,
}

/// The secret exports of one shell.
#[derive(Debug, Default, Clone)]
pub(crate) struct Handoff(Arc<Mutex<Dumps>>);

/// The end of a dump that is still on its way.
#[derive(Debug)]
pub(crate) struct Arrival(mpsc::Receiver<()>);

impl Arrival {
    /// Waits until the dump is here, so the next command has it. A shell that never closes its end must not hold the call.
    pub(crate) fn wait(self) {
        // An error says that the reader ended or that the time is over. Both end the wait.
        self.0.recv_timeout(Duration::from_secs(2)).ok();
    }
}

impl Handoff {
    fn lock(&self) -> MutexGuard<'_, Dumps> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The open snapshot and a pipe with its secrets, for the next command. Without a file both are empty.
    pub(crate) fn open_snapshot(
        &self,
        snapshot: &Path,
        excluded: &BTreeSet<String>,
    ) -> io::Result<(File, PipeReader)> {
        let mut script = Vec::new();
        let file = match File::open(snapshot) {
            Ok(file) => {
                if let Some(generation) = named_generation(&file)? {
                    let dumps = self.lock();
                    let known = dumps
                        .by_generation
                        .iter()
                        .find(|(known, _)| *known == generation);
                    for (name, line) in known.into_iter().flat_map(|(_, lines)| lines) {
                        if !excluded.contains(name) {
                            script.extend_from_slice(line);
                            script.push(b'\n');
                        }
                    }
                }
                file
            }
            Err(_) => File::open("/dev/null")?,
        };
        Ok((file, pipe_with(script)?))
    }

    /// The pipe for the secrets of a new dump. A thread reads it while the command runs, because a full pipe stops the
    /// shell.
    pub(crate) fn receive(
        &self,
        snapshot: &Path,
        generation: &str,
    ) -> io::Result<(PipeWriter, Arrival)> {
        let (reader, writer) = io::pipe()?;
        let (done, arrival) = mpsc::channel();
        let dumps = self.clone();
        let (snapshot, generation) = (snapshot.to_owned(), generation.to_owned());
        thread::Builder::new()
            .name("hermes-secret-handoff".to_owned())
            .spawn(move || {
                if let Some(lines) = read_dump(reader) {
                    dumps.keep(&snapshot, generation, lines);
                }
                // The command may not wait for it any more.
                done.send(()).ok();
            })?;
        Ok((writer, Arrival(arrival)))
    }

    fn keep(&self, snapshot: &Path, generation: String, lines: Vec<Declaration>) {
        let mut dumps = self.lock();
        dumps
            .names
            .extend(lines.iter().map(|(name, _)| name.clone()));
        dumps.by_generation.push((generation, lines));
        let mut extra = dumps.by_generation.len().saturating_sub(WAITING_DUMPS + 1);
        if extra > 0 {
            // The dump that the file names must stay, because the next command needs it.
            let named = File::open(snapshot)
                .ok()
                .and_then(|file| named_generation(&file).ok()?);
            dumps.by_generation.retain(|(generation, _)| {
                let goes = extra > 0 && Some(generation) != named.as_ref();
                extra -= usize::from(goes);
                !goes
            });
        }
    }

    /// Each name that a dump ever had. It stays a secret, also when the user takes it out of `.env`.
    pub(crate) fn names(&self) -> BTreeSet<String> {
        self.lock().names.clone()
    }

    pub(crate) fn forget(&self) {
        *self.lock() = Dumps::default();
    }
}

/// The id in the first line of the snapshot. The read does not move the place in the file, because the shell reads the
/// same open file from its start.
///
/// # Errors
///
/// The snapshot is no file any more. The command must not run then, because it would run without the exports.
fn named_generation(file: &File) -> io::Result<Option<String>> {
    let mut start = [0; 64];
    let length = file
        .read_at(&mut start, 0)
        .map_err(|error| of_system(&error, None))?;
    let id = start[..length]
        .strip_prefix(FIRST_LINE)
        .and_then(|rest| rest.split(|byte| *byte == b'\n').next());
    Ok(id.map(|id| String::from_utf8_lossy(id).into_owned()))
}

/// A pipe that gives the bytes and then ends.
fn pipe_with(bytes: Vec<u8>) -> io::Result<PipeReader> {
    let (reader, mut writer) = io::pipe()?;
    if bytes.len() <= PIPE_BYTES {
        writer.write_all(&bytes)?;
    } else {
        thread::Builder::new()
            .name("hermes-secret-restore".to_owned())
            .spawn(move || {
                // A shell that ends early closes its end. Then nobody needs the rest.
                writer.write_all(&bytes).ok();
            })?;
    }
    Ok(reader)
}

/// The declarations of a dump, or nothing when the shell did not close it. A part of a value must never come back.
fn read_dump(mut reader: PipeReader) -> Option<Vec<Declaration>> {
    let mut bytes = Vec::new();
    let mut part = vec![0; 65536];
    while bytes.len() <= MAX_BYTES && bytes != [0] && !bytes.ends_with(&[0, 0]) {
        match reader.read(&mut part) {
            Ok(0) => break,
            Ok(length) => bytes.extend_from_slice(&part[..length]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    parse(&bytes)
}

/// Reads `NAME=<declaration>\0` records with one empty record at the end.
fn parse(bytes: &[u8]) -> Option<Vec<Declaration>> {
    if bytes.starts_with(&[0]) {
        return Some(Vec::new());
    }
    let end = bytes.windows(2).position(|pair| pair == [0, 0])?;
    let mut lines: Vec<Declaration> = Vec::new();
    for record in bytes[..end].split(|byte| *byte == 0) {
        let Some(at) = record.iter().position(|byte| *byte == b'=') else {
            continue;
        };
        if let Ok(name) = std::str::from_utf8(&record[..at])
            && is_shell_name(name)
        {
            lines.push((name.to_owned(), record[at + 1..].to_vec()));
        }
    }
    Some(lines)
}
