//! Loopback peer for the same scripts as test-kit/httpx_oracle.py. The test
//! inspects the request line, headers and body that reached the socket.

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
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
    time::sleep,
};
use tokio_util::sync::CancellationToken;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Reply {
    pub(crate) text: String,
    pub(crate) hex: Option<String>,
    pub(crate) parts: Vec<String>,
    pub(crate) pause: f64,
    pub(crate) then: Option<String>,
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

async fn serve(socket: TcpStream, script: Arc<Mutex<Script>>, reads: Reads) -> io::Result<()> {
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
        for part in reply.parts {
            sleep(Duration::from_secs_f64(reply.pause)).await;
            socket.write_all(part.as_bytes()).await?;
        }
        match reply.then.as_deref() {
            Some("close") => return Ok(()),
            Some("reset") => {
                SockRef::from(&*socket).set_linger(Some(Duration::ZERO))?;
                return Ok(());
            }
            Some("wait") => std::future::pending::<()>().await,
            None => {}
            Some(action) => panic!("unknown action {action}"),
        }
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
                        tasks.spawn(serve(socket,Arc::clone(&state),reads));
                    }
                }
            }
            tasks.abort_all();
            while let Some(result) = tasks.join_next().await {
                match result {
                    Err(error) if error.is_cancelled() => {}
                    Ok(Err(error))
                        if matches!(
                            error.kind(),
                            io::ErrorKind::ConnectionReset
                                | io::ErrorKind::BrokenPipe
                                | io::ErrorKind::UnexpectedEof
                        ) => {}
                    result => result.unwrap().unwrap(),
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
    pub(crate) async fn finish(self) -> (Vec<Value>, usize) {
        self.stopped.cancel();
        self.running.await.unwrap();
        let script = Arc::into_inner(self.script).unwrap().into_inner().unwrap();
        (script.requests, script.connections)
    }
}
