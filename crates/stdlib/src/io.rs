//! `open`, and the files of `io`.

use std::{
    fs,
    os::fd::OwnedFd,
    path::{Path as FilePath, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use rustix::{
    fs::{Mode, OFlags, SeekFrom},
    io::Errno,
};

use ferrmes_objects::codec::Codec;

use crate::{
    arguments::class_name,
    descriptors::{self, Descriptor},
    errors::InPython,
    forms::apart,
    prelude::*,
};

const CHUNK: usize = 64 * 1024;

/// Where the bytes of a file are.
enum Store {
    Disk(Descriptor),
    Memory {
        bytes: Vec<u8>,
        at: usize,
    },
    /// After `close`.
    Closed,
}

impl Store {
    fn read(&mut self, most: usize) -> Result<Vec<u8>> {
        match self {
            Self::Disk(file) => {
                let mut bytes = vec![0; most];
                loop {
                    match rustix::io::read(&*file, &mut bytes) {
                        Err(Errno::INTR) => {}
                        Err(error) => return Err(io_error(&error.into(), &[])),
                        Ok(count) => {
                            bytes.truncate(count);
                            return Ok(bytes);
                        }
                    }
                }
            }
            Self::Memory { bytes, at } => {
                let start = (*at).min(bytes.len());
                let end = start.saturating_add(most).min(bytes.len());
                *at = end.max(*at);
                Ok(bytes[start..end].to_vec())
            }
            Self::Closed => Err(closed()),
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Self::Disk(file) => {
                let mut rest = data;
                while !rest.is_empty() {
                    match rustix::io::write(&*file, rest) {
                        Err(Errno::INTR) => {}
                        Err(error) => return Err(io_error(&error.into(), &[])),
                        Ok(count) => rest = &rest[count..],
                    }
                }
                Ok(())
            }
            Self::Memory { bytes, at } => {
                if bytes.len() < *at {
                    bytes.resize(*at, 0);
                }
                let end = *at + data.len();
                let old = end.min(bytes.len());
                bytes.splice(*at..old, data.iter().copied());
                *at = end;
                Ok(())
            }
            Self::Closed => Err(closed()),
        }
    }

    fn seek(&mut self, place: SeekFrom) -> Result<u64> {
        match self {
            Self::Disk(file) => rustix::fs::seek(&*file, place).here(),
            Self::Memory { bytes, at } => {
                let from = |start: usize, place: i64| {
                    let place = i64::try_from(start).unwrap_or(i64::MAX) + place;
                    usize::try_from(place).unwrap_or_default()
                };
                *at = match place {
                    SeekFrom::Start(place) => usize::try_from(place).unwrap_or(usize::MAX),
                    SeekFrom::End(place) => from(bytes.len(), place),
                    SeekFrom::Current(place) => from(*at, place),
                    _ => return Err(value_error("invalid whence")),
                };
                Ok(*at as u64)
            }
            Self::Closed => Err(closed()),
        }
    }
}

fn closed() -> Error {
    value_error("I/O operation on closed file.")
}

/// The bytes of a file with the ones that are read or written ahead.
struct State {
    store: Store,
    input: Vec<u8>,
    used: usize,
    output: Vec<u8>,
    at_end: bool,
}

impl State {
    fn new(store: Store) -> Self {
        Self {
            store,
            input: Vec::new(),
            used: 0,
            output: Vec::new(),
            at_end: false,
        }
    }

    fn waiting(&self) -> &[u8] {
        &self.input[self.used..]
    }

    /// Reads one more part. `false` is the end of the file.
    fn fill(&mut self) -> Result<bool> {
        self.flush()?;
        if self.used > 0 {
            self.input.drain(..self.used);
            self.used = 0;
        }
        let part = self.store.read(CHUNK)?;
        self.input.extend(&part);
        self.at_end = part.is_empty();
        Ok(!part.is_empty())
    }

    fn take(&mut self, count: usize) -> Vec<u8> {
        let end = (self.used + count).min(self.input.len());
        let bytes = self.input[self.used..end].to_vec();
        self.used = end;
        bytes
    }

    fn read(&mut self, count: Option<usize>) -> Result<Vec<u8>> {
        while count.is_none_or(|count| self.waiting().len() < count) && self.fill()? {}
        Ok(self.take(count.unwrap_or(usize::MAX - self.used)))
    }

    /// Reads up to the end of the next line. `ends` tells where a line ends: the number of bytes with the line break.
    fn line(
        &mut self,
        limit: Option<usize>,
        ends: impl Fn(&[u8], bool) -> Option<usize>,
    ) -> Result<Vec<u8>> {
        loop {
            let limit = limit.filter(|limit| self.waiting().len() >= *limit);
            let end = ends(self.waiting(), self.at_end);
            match (end, limit) {
                (Some(end), Some(limit)) => return Ok(self.take(end.min(limit))),
                (Some(end), None) | (None, Some(end)) => return Ok(self.take(end)),
                (None, None) if self.fill()? => {}
                (None, None) => {
                    let end = ends(self.waiting(), true);
                    let rest = self.waiting().len();
                    return Ok(self.take(end.unwrap_or(rest)));
                }
            }
        }
    }

    fn flush(&mut self) -> Result<()> {
        if self.output.is_empty() {
            return Ok(());
        }
        let output = std::mem::take(&mut self.output);
        self.store.write(&output)
    }

    /// Goes back to the place that the caller sees, when some bytes were read ahead.
    fn settle(&mut self) -> Result<()> {
        let ahead = self.waiting().len();
        if ahead > 0 {
            self.store
                .seek(SeekFrom::Current(-i64::try_from(ahead).unwrap_or(0)))?;
        }
        self.input.clear();
        self.used = 0;
        self.at_end = false;
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        if matches!(self.store, Store::Closed) {
            return Err(closed());
        }
        self.settle()?;
        self.output.extend(bytes);
        if self.output.len() >= CHUNK || matches!(self.store, Store::Memory { .. }) {
            self.flush()?;
        }
        Ok(())
    }

    fn seek(&mut self, place: SeekFrom) -> Result<u64> {
        self.flush()?;
        self.settle()?;
        self.store.seek(place)
    }

    fn close(&mut self) -> Result<()> {
        let done = self.flush();
        self.store = Store::Closed;
        self.input.clear();
        self.used = 0;
        done
    }
}

impl Drop for State {
    fn drop(&mut self) {
        // Nobody is there any more who could get an error.
        self.flush().ok();
    }
}

/// How the bytes of a file are a text.
#[derive(Clone)]
struct Form {
    codec: Codec,
    encoding: String,
    errors: String,
    /// `newline`: `None` turns each line break into `\n`.
    newline: Option<String>,
}

impl Form {
    /// Where the first line ends.
    fn end_of_line(&self, bytes: &[u8], is_all: bool) -> Option<usize> {
        if let Some(newline @ ("\n" | "\r" | "\r\n")) = self.newline.as_deref() {
            let place = bytes
                .windows(newline.len())
                .position(|part| part == newline.as_bytes())?;
            return Some(place + newline.len());
        }
        let place = bytes
            .iter()
            .position(|byte| matches!(byte, b'\n' | b'\r'))?;
        match (bytes[place], bytes.get(place + 1)) {
            (b'\r', Some(b'\n')) => Some(place + 2),
            // A `\n` can still come.
            (b'\r', None) if !is_all => None,
            _ => Some(place + 1),
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<String> {
        let text = self.codec.decode(bytes, &self.errors)?;
        Ok(if self.newline.is_none() && text.contains('\r') {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text
        })
    }

    fn write(&self, text: &str) -> Result<Vec<u8>> {
        let text = match self.newline.as_deref() {
            Some(newline @ ("\r" | "\r\n")) => &text.replace('\n', newline),
            _ => text,
        };
        Ok(self.codec.encode(text, &self.errors)?.into_owned())
    }

    /// The length of the first `count` letters.
    fn length_of(&self, bytes: &[u8], count: usize) -> Option<usize> {
        let is_single = !matches!(self.codec, Codec::Utf8 | Codec::Utf8Sig);
        let (mut at, mut left) = (0, count);
        while left > 0 {
            let first = *bytes.get(at)?;
            at += match first {
                b'\r' if self.newline.is_none() && bytes.get(at + 1)? == &b'\n' => 2,
                0xc2..=0xdf if !is_single => 2,
                0xe0..=0xef if !is_single => 3,
                0xf0..=0xf4 if !is_single => 4,
                _ => 1,
            };
            left -= 1;
        }
        (at <= bytes.len()).then_some(at)
    }
}

/// A file object.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a setting of `open`"
)]
pub struct File {
    state: Arc<Mutex<State>>,
    is_closed: Arc<AtomicBool>,
    class: &'static str,
    name: Val,
    mode: String,
    number: Option<i32>,
    can_read: bool,
    can_write: bool,
    /// `None` is a file of bytes.
    form: Option<Form>,
    /// Writes each line at once.
    has_lines: bool,
    is_unbuffered: bool,
    /// Removes a file of `tempfile` when it closes.
    temporary: Option<PathBuf>,
}

impl Drop for File {
    fn drop(&mut self) {
        if let Some(path) = self.temporary.take()
            && !self.is_closed.load(Ordering::Acquire)
        {
            fs::remove_file(path).ok();
        }
    }
}

impl Object for File {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let form = self.form.as_ref();
        match name {
            "closed" => Some(self.is_closed.load(Ordering::Acquire).into()),
            "name" if !self.name.is_none() => Some(self.name.clone()),
            "mode" if !self.mode.is_empty() => Some(self.mode.as_str().into()),
            "encoding" => Some(form?.encoding.as_str().into()),
            "errors" => Some(form?.errors.as_str().into()),
            "newlines" if form.is_some() => Some(Val::None),
            "line_buffering" if form.is_some() => Some(self.has_lines.into()),
            "buffer" if form.is_some() && self.class != "io:StringIO" => Some(Val::object(Self {
                state: Arc::clone(&self.state),
                is_closed: Arc::clone(&self.is_closed),
                class: bytes_class(self.can_read, self.can_write),
                name: self.name.clone(),
                mode: self.mode.clone(),
                number: self.number,
                can_read: self.can_read,
                can_write: self.can_write,
                form: None,
                has_lines: false,
                is_unbuffered: false,
                temporary: None,
            })),
            _ => None,
        }
    }

    fn repr(&self) -> Option<String> {
        let class = self.class.replace("io:", "_io.");
        let form = self.form.as_ref()?;
        if self.name.is_none() {
            return None;
        }
        let (name, mode) = (self.name.repr(), &self.mode);
        let encoding = &form.encoding;
        Some(format!(
            "<{class} name={name} mode='{mode}' encoding='{encoding}'>"
        ))
    }
}

const fn bytes_class(can_read: bool, can_write: bool) -> &'static str {
    match (can_read, can_write) {
        (true, true) => "io:BufferedRandom",
        (false, true) => "io:BufferedWriter",
        _ => "io:BufferedReader",
    }
}

fn unsupported(text: &str) -> Error {
    Error::new("io:UnsupportedOperation", text)
}

impl File {
    /// The file object for an open file, for example for the output of a program.
    pub(crate) fn new(file: Arc<OwnedFd>, name: Val, options: &Options) -> Self {
        let number = descriptors::publish(&file);
        Self::over(Store::Disk(Descriptor::File(file)), number, name, options)
    }

    fn over(store: Store, number: i32, name: Val, options: &Options) -> Self {
        let (can_read, can_write) = (options.can_read, options.can_write);
        let class = if options.form.is_some() {
            "io:TextIOWrapper"
        } else if options.is_unbuffered {
            "io:FileIO"
        } else {
            bytes_class(can_read, can_write)
        };
        Self {
            state: Arc::new(Mutex::new(State::new(store))),
            is_closed: Arc::default(),
            class,
            name,
            mode: options.mode.clone(),
            number: Some(number),
            can_read,
            can_write,
            form: options.form.clone(),
            has_lines: options.has_lines,
            is_unbuffered: options.is_unbuffered,
            temporary: None,
        }
    }

    /// `sys.stdin`, `sys.stdout` or `sys.stderr`.
    pub(crate) fn standard(number: i32, name: &str) -> Result<Val> {
        let options = Options::new(if number == 0 { "r" } else { "w" }, None, None, None)?;
        let store = Store::Disk(descriptors::find(number)?);
        let mut file = Self::over(store, number, name.into(), &options);
        file.has_lines = number != 0;
        Ok(Val::object(file))
    }

    fn memory(bytes: Vec<u8>, class: &'static str, form: Option<Form>) -> Val {
        let store = Store::Memory { bytes, at: 0 };
        Val::object(Self {
            state: Arc::new(Mutex::new(State::new(store))),
            is_closed: Arc::default(),
            class,
            name: Val::None,
            mode: String::new(),
            number: None,
            can_read: true,
            can_write: true,
            form,
            has_lines: false,
            is_unbuffered: false,
            temporary: None,
        })
    }

    /// `io.BytesIO(bytes)`.
    pub fn of_bytes(bytes: Vec<u8>) -> Val {
        Self::memory(bytes, "io:BytesIO", None)
    }

    pub(crate) fn remove_at_end(mut self, path: PathBuf) -> Self {
        self.temporary = Some(path);
        self
    }

    fn check(&self) -> Result<()> {
        if self.is_closed.load(Ordering::Acquire) {
            // `StringIO` has the same text without the point.
            let is_letters = self.class == "io:StringIO";
            return Err(if is_letters {
                value_error("I/O operation on closed file")
            } else {
                closed()
            });
        }
        Ok(())
    }

    fn check_read(&self) -> Result<()> {
        self.check()?;
        if self.can_read {
            Ok(())
        } else {
            Err(unsupported("not readable"))
        }
    }

    fn value(&self, bytes: Vec<u8>) -> Result<Val> {
        match &self.form {
            Some(form) => Ok(form.read(&bytes)?.into()),
            None => Ok(bytes.into()),
        }
    }

    /// Reads all of the file, or this many letters or bytes.
    pub(crate) fn read(&self, count: Option<usize>) -> Result<Val> {
        self.check_read()?;
        let mut state = lock(&self.state);
        let bytes = match (&self.form, count) {
            (Some(form), Some(count)) => loop {
                if let Some(length) = form.length_of(state.waiting(), count) {
                    break state.take(length);
                }
                if !state.fill()? {
                    let rest = state.waiting().len();
                    break state.take(rest);
                }
            },
            _ => state.read(count)?,
        };
        drop(state);
        self.value(bytes)
    }

    fn line(&self, limit: Option<usize>) -> Result<Val> {
        self.check_read()?;
        let mut state = lock(&self.state);
        let bytes = match &self.form {
            Some(form) => state.line(None, |bytes, is_all| form.end_of_line(bytes, is_all))?,
            None => state.line(limit, |bytes, _| {
                bytes
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map(|place| place + 1)
            })?,
        };
        drop(state);
        self.value(bytes)
    }

    pub(crate) fn write(&self, data: &Val) -> Result<usize> {
        self.check()?;
        if !self.can_write {
            return Err(unsupported("not writable"));
        }
        let (bytes, count) = match (&self.form, data) {
            (Some(form), Val::Text(text)) => (form.write(text)?, text.chars().count()),
            (None, Val::Bytes(bytes)) => (bytes.to_vec(), bytes.len()),
            (Some(_), other) if self.class == "io:StringIO" => {
                let class = class_name(other);
                return Err(type_error(format!(
                    "string argument expected, got '{class}'"
                )));
            }
            (Some(_), other) => {
                let class = class_name(other);
                return Err(type_error(format!(
                    "write() argument must be str, not {class}"
                )));
            }
            (None, other) => {
                let class = class_name(other);
                return Err(type_error(format!(
                    "a bytes-like object is required, not '{class}'"
                )));
            }
        };
        let mut state = lock(&self.state);
        state.write(&bytes)?;
        if self.is_unbuffered
            || self.has_lines && bytes.iter().any(|byte| matches!(byte, b'\n' | b'\r'))
        {
            state.flush()?;
        }
        Ok(count)
    }

    pub(crate) fn flush(&self) -> Result<()> {
        self.check()?;
        lock(&self.state).flush()
    }

    pub(crate) fn close(&self) -> Result<()> {
        if self.is_closed.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let done = lock(&self.state).close();
        if let Some(path) = &self.temporary {
            match fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(io_error(&error, &[path]));
                }
                _ => {}
            }
        }
        done
    }

    fn seek(&self, place: i64, whence: i64) -> Result<u64> {
        self.check()?;
        let mut state = lock(&self.state);
        let is_letters = self.class == "io:StringIO";
        if is_letters && whence != 0 && place != 0 && (1..=2).contains(&whence) {
            return Err(Error::new(
                "builtins:OSError",
                "Can't do nonzero cur-relative seeks",
            ));
        }
        if self.form.is_some() && place != 0 && (1..=2).contains(&whence) {
            let which = if whence == 1 { "cur" } else { "end" };
            return Err(unsupported(&format!(
                "can't do nonzero {which}-relative seeks"
            )));
        }
        let from = match whence {
            0 => {
                let place = u64::try_from(place).map_err(|_| match self.class {
                    "io:StringIO" => value_error(format!("Negative seek position {place}")),
                    "io:BytesIO" => value_error(format!("negative seek value {place}")),
                    _ if self.form.is_some() => {
                        value_error(format!("negative seek position {place}"))
                    }
                    _ => os_error(Errno::INVAL.raw_os_error(), &[]),
                })?;
                SeekFrom::Start(self.bytes_before(&state, place))
            }
            1 => SeekFrom::Current(place),
            2 => SeekFrom::End(place),
            _ => {
                let word = if is_letters { "Invalid" } else { "invalid" };
                return Err(value_error(format!(
                    "{word} whence ({whence}, should be 0, 1 or 2)"
                )));
            }
        };
        let place = state.seek(from)?;
        Ok(self.letters_before(&state, place))
    }

    /// A `StringIO` counts letters, and every other file counts bytes.
    fn bytes_before(&self, state: &State, letters: u64) -> u64 {
        match (&state.store, &self.form) {
            (Store::Memory { bytes, .. }, Some(form)) => {
                let count = usize::try_from(letters).unwrap_or(usize::MAX);
                let length = form.length_of(bytes, count).unwrap_or(bytes.len());
                length as u64
            }
            _ => letters,
        }
    }

    fn letters_before(&self, state: &State, place: u64) -> u64 {
        match (&state.store, &self.form) {
            (Store::Memory { bytes, .. }, Some(_)) => {
                let end = usize::try_from(place)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                String::from_utf8_lossy(&bytes[..end]).chars().count() as u64
            }
            _ => place,
        }
    }

    fn tell(&self) -> Result<u64> {
        self.check()?;
        let mut state = lock(&self.state);
        let place = state.store.seek(SeekFrom::Current(0))?;
        let place = place + state.output.len() as u64 - state.waiting().len() as u64;
        Ok(self.letters_before(&state, place))
    }

    fn truncate(&self, size: Option<u64>) -> Result<u64> {
        self.check()?;
        if !self.can_write {
            return Err(unsupported("truncate"));
        }
        let size = match size {
            Some(size) => size,
            None => self.tell()?,
        };
        let mut state = lock(&self.state);
        state.flush()?;
        let end = self.bytes_before(&state, size);
        match &mut state.store {
            Store::Disk(file) => rustix::fs::ftruncate(&*file, end).here()?,
            Store::Memory { bytes, .. } => {
                bytes.truncate(usize::try_from(end).unwrap_or(usize::MAX));
            }
            Store::Closed => return Err(closed()),
        }
        Ok(size)
    }

    fn everything(&self) -> Result<Val> {
        self.check()?;
        let bytes = match &lock(&self.state).store {
            Store::Memory { bytes, .. } => bytes.clone(),
            _ => return Err(unsupported("getvalue")),
        };
        match &self.form {
            Some(_) => Ok(String::from_utf8_lossy(&bytes).into_owned().into()),
            None => Ok(bytes.into()),
        }
    }

    pub(crate) fn fileno(&self) -> Result<i32> {
        self.check()?;
        self.number.ok_or_else(|| unsupported("fileno"))
    }
}

/// What `open` got besides the file.
#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a setting of `open`"
)]
pub(crate) struct Options {
    mode: String,
    pub(crate) flags: OFlags,
    can_read: bool,
    can_write: bool,
    form: Option<Form>,
    has_lines: bool,
    is_unbuffered: bool,
}

impl Options {
    pub(crate) fn new(
        mode: &str,
        encoding: Option<&str>,
        errors: Option<&str>,
        newline: Option<&str>,
    ) -> Result<Self> {
        let invalid = || value_error(format!("invalid mode: '{mode}'"));
        let letters: Vec<_> = mode.chars().collect();
        let is_twice = |place: usize| letters[..place].contains(&letters[place]);
        if letters.iter().any(|letter| !"axrwb+t".contains(*letter))
            || (0..letters.len()).any(is_twice)
        {
            return Err(invalid());
        }
        let has = |letter: char| letters.contains(&letter);
        let (is_text, is_bytes, both) = (has('t'), has('b'), has('+'));
        if is_text && is_bytes {
            return Err(value_error("can't have text and binary mode at once"));
        }
        let kinds = ['r', 'w', 'x', 'a']
            .iter()
            .filter(|kind| has(**kind))
            .count();
        if kinds == 0 {
            let text =
                "Must have exactly one of create/read/write/append mode and at most one plus";
            return Err(value_error(text));
        }
        if kinds != 1 {
            return Err(value_error(
                "must have exactly one of create/read/write/append mode",
            ));
        }
        if is_bytes {
            let what = [
                ("encoding", encoding),
                ("errors", errors),
                ("newline", newline),
            ];
            if let Some((name, _)) = what.iter().find(|(_, value)| value.is_some()) {
                let article = if *name == "encoding" || *name == "errors" {
                    "an"
                } else {
                    "a"
                };
                return Err(value_error(format!(
                    "binary mode doesn't take {article} {name} argument"
                )));
            }
        }
        if let Some(newline) = newline
            && !["", "\n", "\r", "\r\n"].contains(&newline)
        {
            let shown = Val::from(newline).repr();
            return Err(value_error(format!("illegal newline value: {shown}")));
        }
        let (can_read, can_write) = (has('r') || both, !has('r') || both);
        let mut flags = match (can_read, can_write) {
            (true, true) => OFlags::RDWR,
            (false, true) => OFlags::WRONLY,
            _ => OFlags::RDONLY,
        };
        flags.set(OFlags::CREATE, !has('r'));
        flags.set(OFlags::TRUNC, has('w'));
        flags.set(OFlags::EXCL, has('x'));
        flags.set(OFlags::APPEND, has('a'));
        let encoding = encoding.unwrap_or("UTF-8");
        let form = (!is_bytes).then(|| {
            Ok(Form {
                codec: Codec::named(encoding)?,
                encoding: encoding.to_owned(),
                errors: errors.unwrap_or("strict").to_owned(),
                newline: newline.map(str::to_owned),
            })
        });
        Ok(Self {
            mode: mode.to_owned(),
            flags: flags | OFlags::CLOEXEC,
            can_read,
            can_write,
            form: form.transpose()?,
            has_lines: false,
            is_unbuffered: false,
        })
    }

    /// The options of `open(file, mode, buffering, encoding, errors, newline)`, where `mode` has this place.
    pub(crate) fn of(args: &Args, mode: usize) -> Result<Self> {
        Self::with_default(args, mode, "r")
    }

    pub(crate) fn with_default(args: &Args, mode: usize, default: &str) -> Result<Self> {
        let text = |place: usize, name: &str| args.maybe_text(mode + place, name);
        let (encoding, errors, newline) =
            (text(2, "encoding"), text(3, "errors"), text(4, "newline"));
        let given = text(0, "mode");
        let given = given.as_deref().unwrap_or(default);
        let mut options = Self::new(
            given,
            encoding.as_deref(),
            errors.as_deref(),
            newline.as_deref(),
        )?;
        match args.whole(mode + 1, "buffering")? {
            Some(0) if options.form.is_some() => {
                return Err(value_error("can't have unbuffered text I/O"));
            }
            Some(0) => options.is_unbuffered = true,
            Some(1) => options.has_lines = true,
            _ => {}
        }
        Ok(options)
    }

    /// The options for one end of the pipes of a program.
    pub(crate) fn pipe(can_write: bool, form: Option<(&str, &str)>) -> Result<Self> {
        let (encoding, errors) = form.unzip();
        let mode = match (can_write, form.is_some()) {
            (true, true) => "w",
            (true, false) => "wb",
            (false, true) => "r",
            (false, false) => "rb",
        };
        Self::new(mode, encoding, errors, None)
    }

    /// `bufsize` of `subprocess.Popen`.
    pub(crate) const fn buffer(&mut self, has_lines: bool, is_unbuffered: bool) {
        self.has_lines = has_lines;
        self.is_unbuffered = is_unbuffered;
    }

    /// The text of all bytes of a file.
    pub(crate) fn read(&self, bytes: &[u8]) -> Result<String> {
        let form = self.form.as_ref();
        form.map_or_else(|| Ok(String::new()), |form| form.read(bytes))
    }

    /// The bytes of a text.
    pub(crate) fn write(&self, text: &str) -> Result<Vec<u8>> {
        let form = self.form.as_ref();
        form.map_or_else(|| Ok(text.into()), |form| form.write(text))
    }
}

/// Opens a file as `open` does.
pub(crate) fn open_path(path: &FilePath, name: Val, options: &Options) -> Result<Val> {
    let file = rustix::fs::open(path, options.flags, Mode::from_raw_mode(0o666)).at(path)?;
    let stat = rustix::fs::fstat(&file).at(path)?;
    if crate::stat::kind(stat.st_mode) == crate::stat::FOLDER {
        return Err(os_error(Errno::ISDIR.raw_os_error(), &[path]));
    }
    if options.flags.contains(OFlags::APPEND) {
        // The first `tell()` is the end of the file. A pipe has no places.
        rustix::fs::seek(&file, SeekFrom::End(0)).ok();
    }
    Ok(Val::object(File::new(Arc::new(file), name, options)))
}

/// `open`, for a path or for the number of an open file.
async fn open(args: Args, world: &World) -> Result {
    let options = Options::of(&args, 1)?;
    let value = args.need(0, "file")?.clone();
    if let Some(number) = value.int() {
        return Ok(Val::object(open_number(number, &options)?));
    }
    if let Some(opener) = args.named("opener") {
        let given = [value.clone(), options.flags.bits().into()];
        let number = world.run(opener, Args::new(given)).await?;
        let number = number
            .int()
            .ok_or_else(|| type_error("expected integer from opener"))?;
        let mut file = open_number(number, &options)?;
        file.name = value;
        return Ok(Val::object(file));
    }
    let path = path_of(&value)?;
    let name = match &value {
        Val::Object(_) => value.to_text().into(),
        value => value.clone(),
    };
    apart(move || open_path(&path, name, &options)).await
}

pub(crate) fn open_number(number: i128, options: &Options) -> Result<File> {
    let wrong = || os_error(Errno::BADF.raw_os_error(), &[]);
    let number = i32::try_from(number).map_err(|_| wrong())?;
    if (0..=2).contains(&number) && descriptors::take(number).is_err() {
        let store = Store::Disk(descriptors::find(number)?);
        return Ok(File::over(store, number, number.into(), options));
    }
    Ok(File::new(
        descriptors::take(number)?,
        number.into(),
        options,
    ))
}

/// `size` of `read` and the like. A number below zero means all.
fn size(args: &Args) -> Result<Option<usize>> {
    Ok(args
        .whole(1, "size")?
        .and_then(|size| usize::try_from(size).ok()))
}

/// `readinto` needs a buffer that the caller can change, and no function of the gateway has one.
fn lines(args: &Args) -> Result<Val> {
    let file = args.me::<File>()?;
    let (hint, mut total, mut lines) = (size(args)?.filter(|hint| *hint > 0), 0, Vec::new());
    loop {
        let line = file.line(None)?;
        if !line.is_true() {
            break;
        }
        total += line.text().map_or_else(
            || line.bytes().map_or(0, <[u8]>::len),
            |line| line.chars().count(),
        );
        lines.push(line);
        if hint.is_some_and(|hint| total >= hint) {
            break;
        }
    }
    Ok(lines.into_iter().collect())
}

fn next_line(args: &Args) -> Result<Val> {
    let line = args.me::<File>()?.line(None)?;
    if line.is_true() {
        Ok(line)
    } else {
        Err(Error::with_args("builtins:StopIteration", Vec::new()))
    }
}

async fn write_lines(args: Args, world: &World) -> Result<()> {
    let lines = world.items(args.need(1, "lines")?).await?;
    let Some(file) = file_of(&args)? else {
        for line in lines {
            world
                .call(&args.items[0], "write", Args::new([line]))
                .await?;
        }
        return Ok(());
    };
    apart(move || lines.iter().try_for_each(|line| file.write(line).map(drop))).await
}

fn enter(args: &Args) -> Result<Val> {
    if let Some(file) = file_of(args)? {
        file.check()?;
    }
    Ok(args.items[0].clone())
}

/// The file of a method, or nothing for an object of a class of Hermes that starts from `io.TextIOBase`: that one has no
/// file, and the methods here have only the answers of `io.IOBase` for it.
fn file_of(args: &Args) -> Result<Option<Arc<File>>> {
    match args.me::<File>() {
        Ok(file) => Ok(Some(file)),
        Err(_) if matches!(args.items.first(), Some(Val::Object(_))) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The field of an object without a file, see [`file_of`], that says whether it is closed.
const CLOSED: &str = "__IOBase_closed";

async fn close(args: Args, world: &World) -> Result<()> {
    if let Some(file) = file_of(&args)? {
        return apart(move || file.close()).await;
    }
    let own = &args.items[0];
    if !is_closed(own, world)?.is_true() {
        world.call(own, "flush", Args::default()).await?;
        world.set(own, CLOSED, true.into()).await?;
    }
    Ok(())
}

fn is_closed(own: &Val, _: &World) -> Result<Val> {
    let Val::Object(own) = own else {
        return Ok(false.into());
    };
    Ok(own.get(CLOSED).unwrap_or_else(|| false.into()))
}

/// A field that `io.TextIOBase` has without a value.
fn no_value(_: &Val, _: &World) -> Result<Val> {
    Ok(Val::None)
}

/// `io.StringIO(initial_value, newline)`.
fn string_io(args: &Args) -> Result<Val> {
    let first = args.get(0, "initial_value");
    let first = match first {
        None => "",
        Some(Val::Text(text)) => text,
        Some(other) => {
            let class = class_name(other);
            return Err(type_error(format!(
                "initial_value must be str or None, not {class}"
            )));
        }
    };
    let newline = match args.given(1, "newline") {
        None => Some("\n".to_owned()),
        Some(newline) => text_of(newline),
    };
    let form = Form {
        codec: Codec::Utf8,
        encoding: "utf-8".to_owned(),
        errors: "strict".to_owned(),
        newline,
    };
    let bytes = form.write(first)?;
    Ok(File::memory(bytes, "io:StringIO", Some(form)))
}

fn bytes_io(args: &Args) -> Result<Val> {
    match args.get(0, "initial_bytes") {
        None => Ok(File::of_bytes(Vec::new())),
        Some(Val::Bytes(bytes)) => Ok(File::of_bytes(bytes.to_vec())),
        Some(other) => {
            let class = class_name(other);
            Err(type_error(format!(
                "a bytes-like object is required, not '{class}'"
            )))
        }
    }
}

fn not_made(_: &Args) -> Result<Val> {
    Err(type_error("use open() for a file"))
}

pub(crate) static NAMES: Names = &[
    ("os:fdopen", calls!(open)),
    ("io:open", calls!(open)),
    ("builtins:open", Native::Same("io:open")),
    (
        "io:text_encoding",
        quick!(|args: &Args| {
            let given = args.given(0, "encoding").filter(|given| !given.is_none());
            Ok::<_, Error>(given.cloned().unwrap_or_else(|| "locale".into()))
        }),
    ),
    (
        "io:StringIO",
        class!(&["io:TextIOBase"], quickly!(string_io)),
    ),
    (
        "io:BytesIO",
        class!(&["io:BufferedIOBase"], quickly!(bytes_io)),
    ),
    (
        "io:TextIOWrapper",
        class!(&["io:TextIOBase"], quickly!(not_made)),
    ),
    (
        "io:BufferedReader",
        class!(&["io:BufferedIOBase"], quickly!(not_made)),
    ),
    (
        "io:BufferedWriter",
        class!(&["io:BufferedIOBase"], quickly!(not_made)),
    ),
    (
        "io:BufferedRandom",
        class!(
            &["io:BufferedReader", "io:BufferedWriter"],
            quickly!(not_made)
        ),
    ),
    ("io:FileIO", class!(&["io:RawIOBase"], quickly!(not_made))),
    ("io:TextIOBase", class!(&["io:IOBase"], quickly!(not_made))),
    (
        "io:BufferedIOBase",
        class!(&["io:IOBase"], quickly!(not_made)),
    ),
    ("io:RawIOBase", class!(&["io:IOBase"], quickly!(not_made))),
    ("io:IOBase", class!(&[], quickly!(not_made))),
    // The classes say this module of theirs in Python.
    ("_io:StringIO", Native::Same("io:StringIO")),
    ("_io:BytesIO", Native::Same("io:BytesIO")),
    (
        "io:UnsupportedOperation",
        Native::Error(&["builtins:OSError", "builtins:ValueError"]),
    ),
    ("io:DEFAULT_BUFFER_SIZE", crate::forms::value!(131_072)),
    ("io:SEEK_SET", crate::forms::value!(0)),
    ("io:SEEK_CUR", crate::forms::value!(1)),
    ("io:SEEK_END", crate::forms::value!(2)),
    (
        "io:IOBase.read",
        slow!(|args: &Args| args.me::<File>()?.read(size(args)?)),
    ),
    (
        "io:IOBase.read1",
        slow!(|args: &Args| {
            let file = args.me::<File>()?;
            file.check_read()?;
            let mut state = lock(&file.state);
            if state.waiting().is_empty() {
                state.fill()?;
            }
            Ok(state.take(size(args)?.unwrap_or(CHUNK)))
        }),
    ),
    (
        "io:IOBase.readline",
        slow!(|args: &Args| args.me::<File>()?.line(size(args)?)),
    ),
    ("io:IOBase.readlines", slow!(lines)),
    ("io:IOBase.__iter__", quick!(enter)),
    ("io:IOBase.__next__", slow!(next_line)),
    (
        "io:IOBase.write",
        slow!(|args: &Args| args
            .me::<File>()?
            .write(args.given(1, "s").unwrap_or(&Val::None))),
    ),
    ("io:IOBase.writelines", calls!(write_lines)),
    (
        "io:IOBase.flush",
        slow!(|args: &Args| file_of(args)?.map_or(Ok(()), |file| file.flush())),
    ),
    ("io:IOBase.close", calls!(close)),
    ("io:IOBase.closed", Native::Field(is_closed)),
    ("io:TextIOBase.encoding", Native::Field(no_value)),
    ("io:TextIOBase.errors", Native::Field(no_value)),
    ("io:TextIOBase.newlines", Native::Field(no_value)),
    (
        "io:IOBase.seek",
        quick!(|args: &Args| {
            args.me::<File>()?.seek(
                args.need_whole(1, "cookie")?,
                args.whole(2, "whence")?.unwrap_or(0),
            )
        }),
    ),
    (
        "io:IOBase.tell",
        quick!(|args: &Args| args.me::<File>()?.tell()),
    ),
    (
        "io:IOBase.truncate",
        quick!(|args: &Args| {
            let size = args.whole(1, "size")?.map(u64::try_from).transpose();
            args.me::<File>()?
                .truncate(size.map_err(|_| os_error(Errno::INVAL.raw_os_error(), &[]))?)
        }),
    ),
    (
        "io:IOBase.getvalue",
        quick!(|args: &Args| args.me::<File>()?.everything()),
    ),
    (
        "io:IOBase.getbuffer",
        quick!(|args: &Args| args.me::<File>()?.everything()),
    ),
    (
        "io:IOBase.fileno",
        quick!(|args: &Args| file_of(args)?
            .map_or_else(|| Err(unsupported("fileno")), |file| file.fileno())),
    ),
    (
        "io:IOBase.isatty",
        quick!(|args: &Args| {
            let Some(file) = file_of(args)? else {
                return Ok(false);
            };
            file.check()?;
            Ok(file
                .number
                .and_then(|number| descriptors::find(number).ok())
                .is_some_and(rustix::termios::isatty))
        }),
    ),
    (
        "io:IOBase.readable",
        quick!(|args: &Args| {
            let Some(file) = file_of(args)? else {
                return Ok(false);
            };
            file.check().map(|()| file.can_read)
        }),
    ),
    (
        "io:IOBase.writable",
        quick!(|args: &Args| {
            let Some(file) = file_of(args)? else {
                return Ok(false);
            };
            file.check().map(|()| file.can_write)
        }),
    ),
    (
        "io:IOBase.seekable",
        quick!(|args: &Args| {
            let Some(file) = file_of(args)? else {
                return Ok(false);
            };
            file.check()?;
            Ok(lock(&file.state).store.seek(SeekFrom::Current(0)).is_ok())
        }),
    ),
    ("io:IOBase.reconfigure", quick!(|_: &Args| Ok(()))),
    ("io:IOBase.__enter__", quick!(enter)),
    ("io:IOBase.__exit__", calls!(close)),
];
