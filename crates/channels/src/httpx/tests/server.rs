//! Loopback peer for the same scripts as test-kit/httpx_oracle.py. The test
//! inspects the request line, headers and body that reached the socket.

use futures_util::stream;
use serde::Deserialize;
use serde_json::{Value, json};
use socket2::{Domain, SockRef, Socket, Type};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{
        AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _,
        BufReader, duplex, join, split,
    },
    net::TcpListener,
    task::{JoinHandle, JoinSet},
    time::{advance, sleep},
};
use tokio_util::{io::StreamReader, sync::CancellationToken};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Reply {
    pub(crate) text: String,
    pub(crate) hex: Option<String>,
    pub(crate) parts: Vec<String>,
    pub(crate) pause: f64,
    pub(crate) then: Option<String>,
    /// Seconds in which the thread of the client and the server does nothing after the text, each part that is not empty, and
    /// the end of the connection. It needs a paused clock.
    pub(crate) stands_still: f64,
}

struct Script {
    replies: VecDeque<Reply>,
    requests: Vec<Value>,
    connections: usize,
}

#[derive(Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Reads {
    #[default]
    Immediately,
    Slowly,
    Never,
}

async fn stand_still(seconds: f64) {
    if seconds > 0.0 {
        // This ends when nothing else can run. What the server did is then on its way, see `in_memory`.
        sleep(Duration::from_millis(1)).await;
        advance(Duration::from_secs_f64(seconds)).await;
    }
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    socket: S,
    script: Arc<Mutex<Script>>,
    reads: Reads,
    reset: impl FnOnce(S) -> io::Result<()>,
) -> io::Result<()> {
    if matches!(reads, Reads::Never) {
        std::future::pending::<()>().await;
    }
    let mut reader = BufReader::new(socket);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 {
            return Ok(());
        }
        let mut headers = BTreeMap::new();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).await? == 0 {
                return Ok(());
            }
            if header == "\r\n" {
                break;
            }
            let (name, value) = header
                .strip_suffix("\r\n")
                .unwrap()
                .split_once(": ")
                .unwrap();
            headers.insert(name.to_ascii_lowercase(), value.to_owned());
        }
        if let Some(value) = headers.remove("connection") {
            assert_eq!(value, "keep-alive");
        }
        let size = headers
            .get("content-length")
            .map_or(0, |value| value.parse().unwrap());
        let mut body = vec![0; size];
        for chunk in body.chunks_mut(65_536) {
            reader.read_exact(chunk).await?;
            if matches!(reads, Reads::Slowly) {
                sleep(Duration::from_millis(50)).await;
            }
        }
        let mut body = String::from_utf8(body).unwrap();
        if let Some(kind) = headers.get("content-type")
            && let Some(mark) = kind.strip_prefix("multipart/form-data; boundary=")
        {
            assert_eq!(headers["content-length"], body.len().to_string());
            body = body.replace(mark, "BOUNDARY");
            headers.insert(
                "content-type".into(),
                "multipart/form-data; boundary=BOUNDARY".to_owned(),
            );
            headers.remove("content-length");
        }
        if body.chars().count() > 2000 {
            body = format!("{} letters", body.chars().count());
        }
        let reply = {
            let mut state = script.lock().unwrap();
            state
                .requests
                .push(json!({"line":line.trim_end(),"headers":headers,"body":body}));
            state.replies.pop_front().unwrap_or_else(|| Reply {
                text: "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".to_owned(),
                ..Reply::default()
            })
        };
        let bytes = reply.hex.map_or_else(
            || reply.text.into_bytes(),
            |value| base16ct::lower::decode_vec(value).unwrap(),
        );
        let socket = reader.get_mut();
        socket.write_all(&bytes).await?;
        stand_still(reply.stands_still).await;
        for part in reply.parts {
            sleep(Duration::from_secs_f64(reply.pause)).await;
            socket.write_all(part.as_bytes()).await?;
            if !part.is_empty() {
                stand_still(reply.stands_still).await;
            }
        }
        match reply.then.as_deref() {
            Some(end @ ("close" | "reset")) => {
                let socket = reader.into_inner();
                if end == "reset" {
                    reset(socket)?;
                } else {
                    drop(socket);
                }
                stand_still(reply.stands_still).await;
                return Ok(());
            }
            Some("wait") => std::future::pending::<()>().await,
            None => {}
            Some(action) => panic!("unknown action {action}"),
        }
    }
}

/// A client that gives up leaves its server with one of these errors.
fn check_end(result: io::Result<()>) {
    match result {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            ) => {}
        result => result.unwrap(),
    }
}

fn bound() -> Socket {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    socket.set_nonblocking(true).unwrap();
    socket
        .bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into())
        .unwrap();
    socket
}

pub(crate) struct Server {
    pub(crate) ports: [(&'static str, u16); 3],
    script: Arc<Mutex<Script>>,
    stopped: CancellationToken,
    running: JoinHandle<()>,
    _reserved: Vec<Socket>,
}

impl Server {
    pub(crate) fn start(replies: VecDeque<Reply>, reads: Reads) -> Self {
        let listen = bound();
        listen.set_recv_buffer_size(65_536).unwrap();
        listen.listen(128).unwrap();
        let listener = TcpListener::from_std(listen.into()).unwrap();
        let full = bound();
        full.listen(0).unwrap();
        let closed = bound();
        let ports = [
            ("$SERVER", listener.local_addr().unwrap().port()),
            (
                "$CLOSED",
                closed.local_addr().unwrap().as_socket().unwrap().port(),
            ),
            (
                "$FULL",
                full.local_addr().unwrap().as_socket().unwrap().port(),
            ),
        ];
        let mut reserved = Vec::new();
        for _ in 0..3 {
            let socket = bound();
            if let Err(error) = socket.connect(&full.local_addr().unwrap()) {
                assert!(error.raw_os_error().is_some());
            }
            reserved.push(socket);
        }
        reserved.extend([full, closed]);
        let script = Arc::new(Mutex::new(Script {
            replies,
            requests: vec![],
            connections: 0,
        }));
        let stopped = CancellationToken::new();
        let state = Arc::clone(&script);
        let end = stopped.clone();
        let running = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            loop {
                tokio::select! {
                    ()=end.cancelled()=>break,
                    result=listener.accept()=>{
                        let (socket,_)=result.unwrap();
                        state.lock().unwrap().connections+=1;
                        tasks.spawn(serve(socket,Arc::clone(&state),reads,|socket|{
                            SockRef::from(&socket).set_linger(Some(Duration::ZERO))
                        }));
                    }
                }
            }
            tasks.abort_all();
            while let Some(result) = tasks.join_next().await {
                match result {
                    Err(error) if error.is_cancelled() => {}
                    result => check_end(result.unwrap()),
                }
            }
        });
        Self {
            ports,
            script,
            stopped,
            running,
            _reserved: reserved,
        }
    }

    /// One connection without a socket. A paused clock jumps to the next deadline while the program waits for a socket, also
    /// when bytes are on their way through it.
    pub(crate) fn in_memory(
        replies: VecDeque<Reply>,
        reads: Reads,
    ) -> (Self, impl AsyncRead + AsyncWrite + Send + Unpin + use<>) {
        let (near, far) = duplex(65_536);
        let (read, write) = split(near);
        // A socket tells the runtime about news when it next looks for events, and so does this delay. Without it, the server
        // would wake the reader at once.
        let is_reset = CancellationToken::new();
        let state = (read, is_reset.clone());
        let arriving = stream::unfold(state, |(mut read, is_reset)| async {
            let mut bytes = Vec::new();
            let count = read.read_buf(&mut bytes).await.unwrap();
            sleep(Duration::from_millis(10)).await;
            let news: io::Result<_> = if count > 0 {
                Ok(io::Cursor::new(bytes))
            } else if is_reset.is_cancelled() {
                Err(io::ErrorKind::ConnectionReset.into())
            } else {
                return None;
            };
            Some((news, (read, is_reset)))
        });
        let link = join(StreamReader::new(Box::pin(arriving)), write);
        let script = Arc::new(Mutex::new(Script {
            replies,
            requests: vec![],
            connections: 1,
        }));
        let stopped = CancellationToken::new();
        let reset = move |far| {
            is_reset.cancel();
            drop(far);
            Ok(())
        };
        let answers = stopped.clone().run_until_cancelled_owned(serve(
            far,
            Arc::clone(&script),
            reads,
            reset,
        ));
        let running = tokio::spawn(async move {
            if let Some(result) = answers.await {
                check_end(result);
            }
        });
        let server = Self {
            // Nobody listens there, so a client that opens a connection of its own fails.
            ports: [("$SERVER", 65_535), ("$CLOSED", 65_534), ("$FULL", 65_533)],
            script,
            stopped,
            running,
            _reserved: vec![],
        };
        (server, link)
    }

    pub(crate) async fn finish(self) -> (Vec<Value>, usize) {
        self.stopped.cancel();
        self.running.await.unwrap();
        let script = Arc::into_inner(self.script).unwrap().into_inner().unwrap();
        (script.requests, script.connections)
    }
}
