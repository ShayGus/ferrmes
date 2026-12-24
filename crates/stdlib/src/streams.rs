//! `asyncio.start_server`, `asyncio.start_unix_server`, `asyncio.open_unix_connection` and their streams.
//! `asyncio.open_connection` can have TLS, so it is in `ferrmes_web_objects`.

use std::{
    io,
    net::SocketAddr,
    os::fd::{AsFd, OwnedFd},
    path::PathBuf,
};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream, UnixListener, UnixStream},
    sync::{Mutex as Waiting, mpsc, watch},
    task::JoinHandle,
};

use crate::{errors::InPython, prelude::*, socket};

/// The most bytes that `readline` takes, as in Python.
const LIMIT: usize = 1 << 16;
const READER: &str = "asyncio.streams:StreamReader";
const WRITER: &str = "asyncio.streams:StreamWriter";
const SERVER: &str = "asyncio.base_events:Server";

/// `asyncio.StreamReader`. The bytes that came stay here when somebody ends a call that waits.
struct Reader {
    source: Waiting<Source>,
    limit: usize,
}

struct Source {
    stream: Box<dyn AsyncRead + Send + Unpin>,
    came: Vec<u8>,
    is_at_end: bool,
}

impl Source {
    /// Waits for more bytes. `false` means that no more come.
    async fn more(&mut self) -> Result<bool> {
        if !self.is_at_end {
            self.is_at_end = self.stream.read_buf(&mut self.came).await.here()? == 0;
        }
        Ok(!self.is_at_end)
    }

    fn take(&mut self, length: usize) -> Vec<u8> {
        let rest = self.came.split_off(length.min(self.came.len()));
        std::mem::replace(&mut self.came, rest)
    }

    /// Everything up to the mark, and the mark. `false` is for the rest at the end, without a mark.
    async fn until(&mut self, mark: &[u8], limit: usize) -> Result<(Vec<u8>, bool)> {
        loop {
            let place = self
                .came
                .windows(mark.len())
                .position(|part| part == mark)
                .map(|place| place + mark.len());
            match place {
                Some(end) if end - mark.len() > limit => {
                    let text = "Separator is found, but chunk is longer than limit";
                    return Err(too_long(text, end));
                }
                Some(end) => return Ok((self.take(end), true)),
                None if self.came.len() > limit + mark.len() => {
                    let text = "Separator is not found, and chunk exceed the limit";
                    return Err(too_long(text, self.came.len()));
                }
                None => {}
            }
            if !self.more().await? {
                return Ok((self.take(usize::MAX), false));
            }
        }
    }
}

fn too_long(text: &str, consumed: usize) -> Error {
    Error::new("asyncio.exceptions:LimitOverrunError", text).with("consumed", consumed)
}

fn incomplete(partial: Vec<u8>, expected: Option<usize>) -> Error {
    let wanted = expected.map_or_else(|| "undefined".to_owned(), |number| number.to_string());
    let text = format!(
        "{} bytes read on a total of {wanted} expected bytes",
        partial.len()
    );
    Error::new("asyncio.exceptions:IncompleteReadError", text)
        .with("partial", partial)
        .with("expected", expected.map_or(Val::None, Val::from))
}

impl Object for Reader {
    fn class(&self) -> &'static str {
        READER
    }
}

impl Reader {
    fn new(stream: impl AsyncRead + Send + Unpin + 'static, limit: usize) -> Val {
        let source = Source {
            stream: Box::new(stream),
            came: Vec::new(),
            is_at_end: false,
        };
        Val::object(Self {
            source: Waiting::new(source),
            limit,
        })
    }

    async fn read_line(&self) -> Result<Vec<u8>> {
        let mut source = self.source.lock().await;
        match source.until(b"\n", self.limit).await {
            Err(error) if error.class() == "asyncio.exceptions:LimitOverrunError" => {
                source.came.clear();
                Err(value_error(error.to_string()))
            }
            done => done.map(|(line, _)| line),
        }
    }

    async fn read_until(&self, mark: &[u8]) -> Result<Vec<u8>> {
        let mut source = self.source.lock().await;
        let (part, has_mark) = source.until(mark, self.limit).await?;
        if has_mark {
            Ok(part)
        } else {
            Err(incomplete(part, None))
        }
    }

    async fn read(&self, length: Option<usize>) -> Result<Vec<u8>> {
        let mut source = self.source.lock().await;
        match length {
            Some(0) => {}
            Some(_) if !source.came.is_empty() => {}
            Some(_) => {
                source.more().await?;
            }
            None => while source.more().await? {},
        }
        Ok(source.take(length.unwrap_or(usize::MAX)))
    }

    async fn read_exactly(&self, length: usize) -> Result<Vec<u8>> {
        let mut source = self.source.lock().await;
        while source.came.len() < length {
            if !source.more().await? {
                return Err(incomplete(source.take(usize::MAX), Some(length)));
            }
        }
        Ok(source.take(length))
    }
}

/// What the task behind a writer has to do.
enum Work {
    Bytes(Vec<u8>),
    /// No more bytes come, but the other side can still answer.
    End,
}

/// `asyncio.StreamWriter`. `write` never waits: a task sends the bytes.
struct Writer {
    work: Mutex<Option<mpsc::UnboundedSender<Work>>>,
    /// How many bytes were given, and how many of them left.
    given: Mutex<usize>,
    left: watch::Receiver<Progress>,
    socket: Val,
    peer: Val,
    own: Val,
}

#[derive(Clone, Default)]
struct Progress {
    bytes: usize,
    error: Option<Error>,
    is_closed: bool,
}

impl Object for Writer {
    fn class(&self) -> &'static str {
        WRITER
    }
}

impl Writer {
    fn new(
        mut stream: impl AsyncWrite + Send + Unpin + 'static,
        socket: Val,
        peer: Val,
        own: Val,
    ) -> Val {
        let (sender, mut work) = mpsc::unbounded_channel();
        let (progress, left) = watch::channel(Progress::default());
        tokio::spawn(async move {
            while let Some(part) = work.recv().await {
                let done = match &part {
                    Work::Bytes(bytes) => stream.write_all(bytes).await,
                    Work::End => stream.shutdown().await,
                };
                progress.send_modify(|progress| match done.here() {
                    Ok(()) => {
                        if let Work::Bytes(bytes) = part {
                            progress.bytes += bytes.len();
                        }
                    }
                    Err(error) => {
                        progress.error.get_or_insert(error);
                    }
                });
            }
            stream.shutdown().await.ok();
            progress.send_modify(|progress| progress.is_closed = true);
        });
        Val::object(Self {
            work: Mutex::new(Some(sender)),
            given: Mutex::default(),
            left,
            socket,
            peer,
            own,
        })
    }

    fn send(&self, work: Work) {
        if let Work::Bytes(bytes) = &work {
            *lock(&self.given) += bytes.len();
        }
        if let Some(sender) = &*lock(&self.work) {
            sender.send(work).ok();
        }
    }

    async fn wait(&self, is_done: impl Fn(&Progress) -> bool) -> Result<()> {
        let mut left = self.left.clone();
        let progress = left
            .wait_for(|progress| progress.error.is_some() || is_done(progress))
            .await;
        let error = progress.ok().and_then(|progress| progress.error.clone());
        error.map_or(Ok(()), Err)
    }

    async fn drain(&self) -> Result<()> {
        let given = *lock(&self.given);
        self.wait(|progress| progress.is_closed || progress.bytes >= given)
            .await
    }

    fn extra(&self, name: &str) -> Option<Val> {
        match name {
            "socket" => Some(self.socket.clone()),
            "peername" => Some(self.peer.clone()),
            "sockname" => Some(self.own.clone()),
            _ => None,
        }
    }
}

fn bytes_of(args: &Args) -> Result<Vec<u8>> {
    let value = args.need(1, "data")?;
    value
        .bytes()
        .map(<[u8]>::to_vec)
        .ok_or_else(|| type_error("data argument must be a bytes-like object".to_owned()))
}

/// `asyncio.Server`.
struct Server {
    sockets: Mutex<Vec<Val>>,
    listeners: Mutex<Vec<JoinHandle<()>>>,
    is_closed: watch::Sender<bool>,
    /// The file of a Unix socket that goes away with the server.
    file: Option<PathBuf>,
}

impl Object for Server {
    fn class(&self) -> &'static str {
        SERVER
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "sockets").then(|| Val::tuple(lock(&self.sockets).clone()))
    }
}

impl Server {
    fn close(&self) {
        for listener in lock(&self.listeners).drain(..) {
            listener.abort();
        }
        lock(&self.sockets).clear();
        if !self.is_closed.send_replace(true)
            && let Some(file) = &self.file
        {
            std::fs::remove_file(file).ok();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        for listener in lock(&self.listeners).drain(..) {
            listener.abort();
        }
    }
}

/// The two ends of a connection, for `get_extra_info`.
pub struct Ends {
    socket: Val,
    own: Val,
    peer: Val,
}

impl Ends {
    pub fn of(stream: &TcpStream) -> Result<Self> {
        let (own, peer) = stream.places();
        Ok(Self {
            socket: stream.socket()?,
            own,
            peer,
        })
    }

    /// The reader and the writer for this connection. `stream` can be TLS over it.
    pub fn streams(
        self,
        stream: impl AsyncRead + AsyncWrite + Send + Unpin + 'static,
        limit: usize,
    ) -> [Val; 2] {
        let (read, write) = tokio::io::split(stream);
        [
            Reader::new(read, limit),
            Writer::new(write, self.socket, self.peer, self.own),
        ]
    }
}

/// A connection that came or that the gateway opened.
trait Connection: AsyncRead + AsyncWrite + Send + Unpin + Sized + 'static {
    fn socket(&self) -> Result<Val>;

    fn places(&self) -> (Val, Val);

    fn streams(self, limit: usize) -> Result<[Val; 2]> {
        let (own, peer) = self.places();
        let ends = Ends {
            socket: self.socket()?,
            own,
            peer,
        };
        Ok(ends.streams(self, limit))
    }
}

/// A second number for the same open file.
fn copy(file: &impl AsFd) -> Result<OwnedFd> {
    file.as_fd().try_clone_to_owned().here()
}

impl Connection for UnixStream {
    fn socket(&self) -> Result<Val> {
        socket::of_file(copy(self)?)
    }

    fn places(&self) -> (Val, Val) {
        let name = |address: io::Result<tokio::net::unix::SocketAddr>| {
            let address = address.ok();
            let path = address.as_ref().and_then(|address| address.as_pathname());
            Val::from(path.map_or_else(String::new, |path| path.to_string_lossy().into_owned()))
        };
        (name(self.local_addr()), name(self.peer_addr()))
    }
}

impl Connection for TcpStream {
    fn socket(&self) -> Result<Val> {
        socket::of_file(copy(self)?)
    }

    fn places(&self) -> (Val, Val) {
        let name = |address: io::Result<SocketAddr>| address.map_or(Val::None, socket::tuple_of);
        (name(self.local_addr()), name(self.peer_addr()))
    }
}

/// Gives a connection to the function of Hermes, which can be `async`.
fn begin(connection: impl Connection, function: &Val, limit: usize, world: &World) {
    let (function, own) = (function.clone(), world.clone());
    world.start_on_loop(async move {
        let streams = connection.streams(limit)?;
        let done = own.run(&function, Args::new(streams)).await;
        if let Err(error) = &done
            && error.class() != "asyncio.exceptions:CancelledError"
        {
            tracing::error!(
                target: "asyncio",
                "Unhandled exception in client_connected_cb: {error}"
            );
        }
        done
    });
}

/// `limit=`, or the usual one.
pub fn limit_of(args: &Args) -> Result<usize> {
    let limit = args.whole(usize::MAX, "limit")?;
    Ok(limit
        .and_then(|limit| usize::try_from(limit).ok())
        .unwrap_or(LIMIT))
}

fn server(sockets: Vec<Val>, listeners: Vec<JoinHandle<()>>, file: Option<PathBuf>) -> Val {
    Val::object(Server {
        sockets: Mutex::new(sockets),
        listeners: Mutex::new(listeners),
        is_closed: watch::Sender::new(false),
        file,
    })
}

/// How long the server waits when the computer has no place for one more connection, as in Python.
const NO_PLACE: std::time::Duration = std::time::Duration::from_secs(1);

async fn start_unix_server(args: Args, world: World) -> Result {
    let function = args.need(0, "client_connected_cb")?.clone();
    let limit = limit_of(&args)?;
    let path = args.path(1, "path")?;
    // An old socket with this name goes away, as in Python. Another file stays, and then `bind` fails.
    if let Ok(known) = std::fs::symlink_metadata(&path)
        && std::os::unix::fs::FileTypeExt::is_socket(&known.file_type())
    {
        std::fs::remove_file(&path).here()?;
    }
    let listener = UnixListener::bind(&path).map_err(|error| match error.kind() {
        io::ErrorKind::AddrInUse => {
            let text = format!(
                "Address {} is already in use",
                Val::from(path.to_string_lossy().as_ref()).repr()
            );
            Error::with_args(
                "builtins:OSError",
                vec![
                    rustix::io::Errno::ADDRINUSE.raw_os_error().into(),
                    text.into(),
                ],
            )
        }
        _ => io_error(&error, &[&path]),
    })?;
    let own = socket::of_file(copy(&listener)?)?;
    let task = tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => begin(stream, &function, limit, &world),
                Err(_) => tokio::time::sleep(NO_PLACE).await,
            }
        }
    });
    let file = args
        .flag(usize::MAX, "cleanup_socket", true)
        .then_some(path);
    Ok(server(vec![own], vec![task], file))
}

async fn start_server(args: Args, world: World) -> Result {
    let function = args.need(0, "client_connected_cb")?.clone();
    let limit = limit_of(&args)?;
    if args.named("ssl").is_some() {
        return Err(Error::new(
            "builtins:NotImplementedError",
            "a server with TLS is not in Rust yet",
        ));
    }
    let port = u16::try_from(args.whole(2, "port")?.unwrap_or_default())
        .map_err(|_| Error::new("builtins:OverflowError", "port must be 0-65535."))?;
    let host = args.maybe_text(1, "host").filter(|host| !host.is_empty());
    let hosts = host.map_or_else(
        || vec!["0.0.0.0".to_owned(), "::".to_owned()],
        |host| vec![host],
    );
    let (mut sockets, mut tasks) = (Vec::new(), Vec::new());
    for host in hosts {
        let listener = TcpListener::bind((host.as_str(), port)).await.here()?;
        sockets.push(socket::of_file(copy(&listener)?)?);
        let (function, world) = (function.clone(), world.clone());
        tasks.push(tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => begin(stream, &function, limit, &world),
                    Err(_) => tokio::time::sleep(NO_PLACE).await,
                }
            }
        }));
    }
    Ok(server(sockets, tasks, None))
}

async fn open_unix_connection(args: Args, _: World) -> Result {
    let stream = UnixStream::connect(args.path(0, "path")?).await.here()?;
    Ok(Val::tuple(stream.streams(limit_of(&args)?)?))
}

/// How many bytes somebody wants. `None` means everything.
fn number(args: &Args, place: usize, name: &str) -> Result<Option<usize>> {
    let number = args.whole(place, name)?;
    // `-1` is the usual number for that.
    Ok(number.and_then(|number| usize::try_from(number).ok()))
}

pub(crate) static NAMES: Names = &[
    ("asyncio:start_unix_server", later!(start_unix_server)),
    ("asyncio:start_server", later!(start_server)),
    ("asyncio:open_unix_connection", later!(open_unix_connection)),
    ("asyncio:StreamReader", Native::Same(READER)),
    ("asyncio:StreamWriter", Native::Same(WRITER)),
    (
        "asyncio:IncompleteReadError",
        Native::Same("asyncio.exceptions:IncompleteReadError"),
    ),
    (
        "asyncio.exceptions:IncompleteReadError",
        Native::Error(&["builtins:EOFError"]),
    ),
    (
        "asyncio:LimitOverrunError",
        Native::Same("asyncio.exceptions:LimitOverrunError"),
    ),
    ("asyncio.exceptions:LimitOverrunError", Native::Error(&[])),
    (
        "asyncio.streams:StreamReader.readline",
        later!(|args: Args, _| async move { args.me::<Reader>()?.read_line().await }),
    ),
    (
        "asyncio.streams:StreamReader.read",
        later!(
            |args: Args, _| async move { args.me::<Reader>()?.read(number(&args, 1, "n")?).await }
        ),
    ),
    (
        "asyncio.streams:StreamReader.readexactly",
        later!(|args: Args, _| async move {
            let length = number(&args, 1, "n")?.unwrap_or_default();
            args.me::<Reader>()?.read_exactly(length).await
        }),
    ),
    (
        "asyncio.streams:StreamReader.readuntil",
        later!(|args: Args, _| async move {
            let own = args.me::<Reader>()?;
            let mark = args
                .given(1, "separator")
                .and_then(|mark| mark.bytes().map(<[u8]>::to_vec));
            let mark = mark.unwrap_or_else(|| b"\n".to_vec());
            own.read_until(&mark).await
        }),
    ),
    (
        "asyncio.streams:StreamReader.at_eof",
        quick!(|args: &Args| {
            let own = args.me::<Reader>()?;
            Ok(own
                .source
                .try_lock()
                .is_ok_and(|source| source.is_at_end && source.came.is_empty()))
        }),
    ),
    (
        "asyncio.streams:StreamWriter.write",
        quick!(|args: &Args| {
            args.me::<Writer>()?.send(Work::Bytes(bytes_of(args)?));
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamWriter.write_eof",
        quick!(|args: &Args| {
            args.me::<Writer>()?.send(Work::End);
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamWriter.can_write_eof",
        quick!(|_: &Args| Ok(true)),
    ),
    (
        "asyncio.streams:StreamWriter.drain",
        later!(|args: Args, _| async move { args.me::<Writer>()?.drain().await }),
    ),
    (
        "asyncio.streams:StreamWriter.close",
        quick!(|args: &Args| {
            lock(&args.me::<Writer>()?.work).take();
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamWriter.is_closing",
        quick!(|args: &Args| Ok(lock(&args.me::<Writer>()?.work).is_none())),
    ),
    (
        "asyncio.streams:StreamWriter.wait_closed",
        later!(|args: Args, _| async move {
            args.me::<Writer>()?
                .wait(|progress| progress.is_closed)
                .await
        }),
    ),
    (
        "asyncio.streams:StreamWriter.get_extra_info",
        quick!(|args: &Args| {
            let own = args.me::<Writer>()?;
            let found = own.extra(args.text(1, "name")?);
            Ok(found
                .or_else(|| args.get(2, "default").cloned())
                .unwrap_or_default())
        }),
    ),
    (
        "asyncio.base_events:Server.close",
        quick!(|args: &Args| {
            args.me::<Server>()?.close();
            Ok(())
        }),
    ),
    (
        "asyncio.base_events:Server.is_serving",
        quick!(|args: &Args| Ok(!lock(&args.me::<Server>()?.listeners).is_empty())),
    ),
    (
        "asyncio.base_events:Server.wait_closed",
        later!(|args: Args, _| async move {
            let mut closed = args.me::<Server>()?.is_closed.subscribe();
            closed.wait_for(|closed| *closed).await.ok();
            Ok(())
        }),
    ),
    (
        "asyncio.base_events:Server.__aenter__",
        later!(|args: Args, _| async move { Ok(args.items.first().cloned().unwrap_or_default()) }),
    ),
    (
        "asyncio.base_events:Server.__aexit__",
        later!(|args: Args, _| async move {
            args.me::<Server>()?.close();
            Ok(())
        }),
    ),
];
