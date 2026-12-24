//! `asyncio.start_unix_server` and its streams. tokio has the sockets, and this gives them the names of Python.

use std::{
    fs, io,
    os::{fd::AsFd, unix::fs::FileTypeExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use ferrmes_objects::{Args, Context, Error, Names, Native, Object, Result, Val, World};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        UnixListener, UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Mutex as AsyncMutex, mpsc, watch},
    task::AbortHandle,
};

use crate::{
    arguments::{Arguments, int_of, lock, text_of},
    errors::{InPython, io_error, os_error, os_error_as, type_error, value_error},
    forms::{class, later, quick, quickly},
    socket,
};

/// The longest line of a reader, unless the caller gives another number.
const LIMIT: usize = 64 * 1024;

/// So much can wait for the other side before `drain` waits too.
const HIGH: usize = 64 * 1024;

// The server.

/// The server of `asyncio.start_unix_server`.
struct Server {
    listen: AbortHandle,
    /// The file of the socket, when `close` has to remove it.
    file: Mutex<Option<PathBuf>>,
    /// The number of open connections, and whether the server is closed.
    state: watch::Sender<(usize, bool)>,
}

impl Object for Server {
    fn class(&self) -> &'static str {
        "asyncio.base_events:Server"
    }
}

impl Server {
    fn close(&self) {
        self.listen.abort();
        self.state.send_modify(|(_, is_closed)| *is_closed = true);
        if let Some(file) = lock(&self.file).take()
            && let Err(error) = fs::remove_file(&file)
        {
            tracing::debug!(%error, file = %file.display(), "the socket is not there any more");
        }
    }

    async fn wait_closed(&self) {
        let mut state = self.state.subscribe();
        // The sender is in this object, so an error cannot come.
        drop(
            state
                .wait_for(|(open, is_closed)| *is_closed && *open == 0)
                .await,
        );
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

/// `start_unix_server(client_connected_cb, path, *, limit, cleanup_socket)`
async fn start_unix_server(args: Args, world: World) -> Result {
    let connected = args.given(0, "client_connected_cb").cloned();
    let connected = connected.ok_or_else(|| type_error("a server needs a function"))?;
    let path = args.path(1, "path")?;
    let option = |name: &str| args.given(usize::MAX, name);
    let limit = option("limit")
        .and_then(int_of)
        .and_then(|limit| usize::try_from(limit).ok())
        .unwrap_or(LIMIT);
    let is_removed = option("cleanup_socket").is_none_or(Val::is_true);
    remove_old(&path);
    let listener = UnixListener::bind(&path).map_err(|error| refused(&error, &path))?;
    let state = watch::Sender::new((0, false));
    let (own, context) = (state.clone(), Context::copy());
    let listen = tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    own.send_modify(|(open, _)| *open += 1);
                    let end = own.clone();
                    let (reader, writer) = streams(stream, limit, move || {
                        end.send_modify(|(open, _)| *open -= 1);
                    });
                    let (own, connected) = (world.clone(), connected.clone());
                    let work = async move {
                        let streams = Args::new([Val::Object(reader), Val::Object(writer.clone())]);
                        let done = own.run(&connected, streams).await;
                        if let Err(error) = &done {
                            tracing::error!(%error, "Unhandled exception in client_connected_cb");
                            writer.close();
                        }
                        done
                    };
                    Arc::clone(&context).sync_scope(|| world.start_on_loop(work));
                }
                Err(error) => {
                    tracing::warn!(%error, "a server did not get a connection");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    });
    Ok(Val::object(Server {
        listen: listen.abort_handle(),
        file: Mutex::new(is_removed.then_some(path)),
        state,
    }))
}

/// A socket of an earlier server at this place. Python removes it too, and all other errors come from `bind`.
fn remove_old(path: &Path) {
    let is_socket = |file: fs::Metadata| file.file_type().is_socket();
    if fs::metadata(path).is_ok_and(is_socket) {
        fs::remove_file(path).ok();
    }
}

fn refused(error: &io::Error, path: &Path) -> Error {
    if error.kind() == io::ErrorKind::AddrInUse {
        let path = Val::from(path.to_string_lossy().into_owned());
        let text = format!("Address {} is already in use", path.repr());
        let number = error.raw_os_error().unwrap_or_default();
        return os_error_as("builtins:OSError", number, text, &[]);
    }
    io_error(error, &[])
}

// The streams.

/// `asyncio.StreamReader`
struct Reader {
    stream: AsyncMutex<Input>,
    limit: usize,
}

struct Input {
    half: OwnedReadHalf,
    /// What came and nobody read yet. It stays here when somebody stops to wait for a line.
    kept: Vec<u8>,
    is_ended: bool,
}

/// `asyncio.StreamWriter`
struct Writer {
    /// `None` after `close`.
    bytes: Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>,
    /// What the other side did not take yet, and the error or the end of the connection.
    state: watch::Sender<Sent>,
    socket: Val,
}

#[derive(Default)]
struct Sent {
    waiting: usize,
    error: Option<i32>,
    is_ended: bool,
}

impl Object for Reader {
    fn class(&self) -> &'static str {
        "asyncio.streams:StreamReader"
    }
}

impl Object for Writer {
    fn class(&self) -> &'static str {
        "asyncio.streams:StreamWriter"
    }
}

fn streams(
    stream: UnixStream,
    limit: usize,
    at_end: impl FnOnce() + Send + 'static,
) -> (Arc<Reader>, Arc<Writer>) {
    let socket = stream.as_fd().try_clone_to_owned();
    let socket = socket.map_or(Val::None, socket::of_connection);
    let (half, mut output) = stream.into_split();
    let (bytes, mut waiting) = mpsc::unbounded_channel::<Vec<u8>>();
    let state = watch::Sender::new(Sent::default());
    let own = state.clone();
    tokio::spawn(async move {
        while let Some(bytes) = waiting.recv().await {
            if let Err(error) = output.write_all(&bytes).await {
                own.send_modify(|sent| sent.error = error.raw_os_error().or(Some(0)));
                break;
            }
            own.send_modify(|sent| sent.waiting -= bytes.len());
        }
        end(output).await;
        own.send_modify(|sent| sent.is_ended = true);
        at_end();
    });
    let reader = Reader {
        stream: AsyncMutex::new(Input {
            half,
            kept: Vec::new(),
            is_ended: false,
        }),
        limit,
    };
    let writer = Writer {
        bytes: Mutex::new(Some(bytes)),
        state,
        socket,
    };
    (Arc::new(reader), Arc::new(writer))
}

async fn end(mut output: OwnedWriteHalf) {
    if let Err(error) = output.shutdown().await {
        tracing::debug!(%error, "the other side is gone");
    }
}

impl Input {
    /// Reads more. Without more, it is at its end.
    async fn more(&mut self) -> Result<()> {
        let count = self.half.read_buf(&mut self.kept).await.here()?;
        self.is_ended = count == 0;
        Ok(())
    }

    fn take(&mut self, count: usize) -> Val {
        let rest = self.kept.split_off(count.min(self.kept.len()));
        std::mem::replace(&mut self.kept, rest).into()
    }
}

impl Reader {
    async fn line(&self) -> Result {
        let mut stream = self.stream.lock().await;
        let mut seen = 0;
        loop {
            let new = stream.kept.iter().skip(seen);
            if let Some(end) = new.copied().position(|byte| byte == b'\n') {
                let end = seen + end;
                if end <= self.limit {
                    return Ok(stream.take(end + 1));
                }
                stream.take(end + 1);
                let text = "Separator is found, but chunk is longer than limit";
                return Err(value_error(text));
            }
            seen = stream.kept.len();
            if seen > self.limit {
                stream.kept.clear();
                let text = "Separator is not found, and chunk exceed the limit";
                return Err(value_error(text));
            }
            if stream.is_ended {
                return Ok(stream.take(seen));
            }
            stream.more().await?;
        }
    }

    /// `read(n=-1)`: what is there, at most this many bytes, or all up to the end.
    async fn read(&self, count: Option<usize>) -> Result {
        let mut stream = self.stream.lock().await;
        while !stream.is_ended && (count.is_none() || stream.kept.is_empty()) && count != Some(0) {
            stream.more().await?;
        }
        Ok(stream.take(count.unwrap_or(usize::MAX)))
    }

    async fn exactly(&self, count: usize) -> Result {
        let mut stream = self.stream.lock().await;
        while !stream.is_ended && stream.kept.len() < count {
            stream.more().await?;
        }
        if stream.kept.len() >= count {
            return Ok(stream.take(count));
        }
        let partial = stream.take(count);
        let text = format!(
            "{} bytes read on a total of {count} expected bytes",
            partial.bytes().map_or(0, <[u8]>::len)
        );
        let error = Error::new("asyncio.exceptions:IncompleteReadError", text);
        let expected = i64::try_from(count).unwrap_or(i64::MAX);
        Err(error
            .with("partial", partial)
            .with("expected", Val::Int(expected.into())))
    }
}

impl Writer {
    fn write(&self, bytes: &[u8]) {
        self.state.send_modify(|sent| sent.waiting += bytes.len());
        if let Some(sender) = &*lock(&self.bytes) {
            // Without a connection, `drain` gives the error.
            sender.send(bytes.to_vec()).ok();
        }
    }

    fn close(&self) {
        lock(&self.bytes).take();
    }

    async fn drain(&self) -> Result<()> {
        let mut state = self.state.subscribe();
        let sent = state.wait_for(|sent| sent.is_ended || sent.waiting <= HIGH);
        let error = sent.await.ok().and_then(|sent| {
            let lost = sent.is_ended && sent.waiting > 0;
            sent.error.or(lost.then_some(0))
        });
        match error {
            None => Ok(()),
            Some(0) => {
                let class = "builtins:ConnectionResetError";
                Err(Error::new(class, "Connection lost"))
            }
            Some(number) => Err(os_error(number, &[])),
        }
    }

    async fn wait_closed(&self) {
        let mut state = self.state.subscribe();
        drop(state.wait_for(|sent| sent.is_ended).await);
    }

    fn extra(&self, args: &Args) -> Val {
        let name = args.given(1, "name").and_then(text_of);
        match name.as_deref() {
            Some("socket") => self.socket.clone(),
            Some("peername" | "sockname") => String::new().into(),
            _ => args.given(2, "default").cloned().unwrap_or_default(),
        }
    }
}

fn count(args: &Args) -> Result<Option<usize>> {
    Ok(args
        .whole(1, "n")?
        .and_then(|count| usize::try_from(count).ok()))
}

fn bytes_of(args: &Args) -> Result<&[u8]> {
    let bytes = args.given(1, "data").and_then(Val::bytes);
    bytes.ok_or_else(|| type_error("data argument must be a bytes-like object"))
}

fn never(name: &str) -> Error {
    type_error(format!("only a server makes a {name}"))
}

pub(crate) const NAMES: Names = &[
    ("asyncio:start_unix_server", later!(start_unix_server)),
    (
        "asyncio.streams:start_unix_server",
        Native::Same("asyncio:start_unix_server"),
    ),
    (
        "asyncio.base_events:Server",
        class!(&[], quickly!(|_: &Args| Err::<Val, _>(never("Server")))),
    ),
    (
        "asyncio.base_events:Server.close",
        quick!(|args: &Args| args.me::<Server>().map(|server| server.close())),
    ),
    (
        "asyncio.base_events:Server.is_serving",
        quick!(|args: &Args| args.me::<Server>().map(|server| !server.state.borrow().1)),
    ),
    (
        "asyncio.base_events:Server.wait_closed",
        later!(async |args: Args, _: World| {
            args.me::<Server>()?.wait_closed().await;
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamReader",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(never("StreamReader")))
        ),
    ),
    (
        "asyncio:StreamReader",
        Native::Same("asyncio.streams:StreamReader"),
    ),
    (
        "asyncio.streams:StreamReader.readline",
        later!(async |args: Args, _: World| args.me::<Reader>()?.line().await),
    ),
    (
        "asyncio.streams:StreamReader.read",
        later!(async |args: Args, _: World| args.me::<Reader>()?.read(count(&args)?).await),
    ),
    (
        "asyncio.streams:StreamReader.readexactly",
        later!(async |args: Args, _: World| {
            let count = count(&args)?;
            let count =
                count.ok_or_else(|| value_error("readexactly size can not be less than zero"))?;
            args.me::<Reader>()?.exactly(count).await
        }),
    ),
    (
        "asyncio.streams:StreamReader.at_eof",
        quick!(|args: &Args| {
            let reader = args.me::<Reader>()?;
            let stream = reader.stream.try_lock();
            Ok(stream.is_ok_and(|stream| stream.is_ended && stream.kept.is_empty()))
        }),
    ),
    (
        "asyncio.streams:StreamWriter",
        class!(
            &[],
            quickly!(|_: &Args| Err::<Val, _>(never("StreamWriter")))
        ),
    ),
    (
        "asyncio:StreamWriter",
        Native::Same("asyncio.streams:StreamWriter"),
    ),
    (
        "asyncio.streams:StreamWriter.write",
        quick!(|args: &Args| {
            args.me::<Writer>()?.write(bytes_of(args)?);
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamWriter.drain",
        later!(async |args: Args, _: World| args.me::<Writer>()?.drain().await),
    ),
    (
        "asyncio.streams:StreamWriter.close",
        quick!(|args: &Args| args.me::<Writer>().map(|writer| writer.close())),
    ),
    (
        "asyncio.streams:StreamWriter.is_closing",
        quick!(|args: &Args| {
            let writer = args.me::<Writer>()?;
            Ok(lock(&writer.bytes).is_none() || writer.state.borrow().is_ended)
        }),
    ),
    (
        "asyncio.streams:StreamWriter.wait_closed",
        later!(async |args: Args, _: World| {
            args.me::<Writer>()?.wait_closed().await;
            Ok(())
        }),
    ),
    (
        "asyncio.streams:StreamWriter.get_extra_info",
        quick!(|args: &Args| Ok(args.me::<Writer>()?.extra(args))),
    ),
];
