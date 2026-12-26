//! Adapt HTTP framing before hyper's parser. Hermes checks auth before a
//! malformed Content-Length, reads the first length only and never pipelines.
use super::{Core, Dispatch, Length, MAX_BODY, Source, router};
use crate::{Connected, a2a::LOG, python};
use axum::{Router, http::Request};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use socket2::{Domain, Protocol, Socket, Type};
use std::{io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, BufReader, join},
    net::{TcpListener, TcpStream, lookup_host},
    task::{JoinHandle, JoinSet},
    time::{sleep, timeout},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tower::ServiceExt as _;
use tracing::{debug, error};

pub(in crate::a2a) struct Running {
    addr: SocketAddr,
    stop: CancellationToken,
    handle: JoinHandle<()>,
}

impl Running {
    pub(in crate::a2a) async fn start(core: Arc<Core>) -> io::Result<Self> {
        let host = &core.settings.security.host;
        let port = u16::try_from(core.settings.port)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let ipv6 = host.contains(':');
        let addr = lookup_host((host.as_str(), port))
            .await?
            .find(|addr| addr.is_ipv6() == ipv6)
            .ok_or(io::ErrorKind::AddrNotAvailable)?;
        let socket = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
        socket.set_reuse_address(true)?;
        if ipv6 && let Err(e) = socket.set_only_v6(false) {
            debug!(target:LOG,"A2A: IPv6-only listener: {e}");
        }
        socket.bind(&addr.into())?;
        socket.listen(5)?;
        socket.set_nonblocking(true)?;
        let listener = TcpListener::from_std(socket.into())?;
        let addr = listener.local_addr()?;
        let stop = CancellationToken::new();
        let service = Dispatch {
            core,
            stop: stop.clone(),
            jobs: TaskTracker::new(),
        };
        let handle = tokio::spawn(serve(listener, service));
        Ok(Self { addr, stop, handle })
    }
    pub(in crate::a2a) fn connected(&self) -> Connected {
        Connected {
            listener_url: Some(format!("http://{}", self.addr)),
        }
    }
    pub(in crate::a2a) async fn stop(&mut self) {
        self.stop.cancel();
        if let Err(e) = (&mut self.handle).await {
            error!(target:LOG,"A2A: listener failed: {e}");
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

async fn serve(listener: TcpListener, service: Dispatch) {
    let app = router(service.clone());
    let mut clients = JoinSet::new();
    let watchdog = sleep(Duration::from_secs(60));
    tokio::pin!(watchdog);
    loop {
        tokio::select! {
            biased;
            ()=service.stop.cancelled()=>break,
            ()=&mut watchdog=>{
                service.core.expire();
                watchdog.as_mut().reset(tokio::time::Instant::now()+Duration::from_secs(60));
            }
            Some(result)=clients.join_next(),if !clients.is_empty()=>{
                if let Err(e)=result{error!(target:LOG,"A2A: connection failed: {e}");}
            }
            incoming=listener.accept()=>match incoming{
                Ok((stream,client))=>{
                    clients.spawn(connection(stream,client,app.clone(),service.stop.clone()));
                }
                Err(e)=>{
                    debug!(target:LOG,"A2A: accept failed: {e}");
                    sleep(Duration::from_millis(50)).await;
                }
            }
        }
    }
    drop(listener);
    service.core.store().shutdown();
    while let Some(result) = clients.join_next().await {
        if let Err(e) = result {
            error!(target:LOG,"A2A: connection failed: {e}");
        }
    }
    service.jobs.close();
    service.jobs.wait().await;
}

fn length(value: &[u8]) -> Length {
    let Ok(s) = str::from_utf8(value) else {
        return Length::Invalid;
    };
    let Ok(number) = python::parse_int(s) else {
        return Length::Invalid;
    };
    if number.starts_with('-') {
        return Length::Negative;
    }
    match number.parse::<usize>() {
        Ok(n) if n <= MAX_BODY => Length::Bytes(n),
        _ => Length::TooLarge,
    }
}

async fn read_head<R: tokio::io::AsyncBufRead + Unpin>(
    read: &mut R,
) -> io::Result<(Vec<u8>, Length, String)> {
    const MAX_LINE: u64 = 65_537;
    let mut head = Vec::new();
    let mut original = String::new();
    let mut size = None;
    for index in 0..=100 {
        let mut line = Vec::new();
        let n = (&mut *read)
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)
            .await?;
        if n == 0 || n >= 65_537 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let line = line.strip_suffix(b"\n").unwrap_or(&line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if index == 0 {
            original.extend(line.iter().copied().map(char::from));
            let end = line
                .iter()
                .rposition(|b| *b == b' ')
                .ok_or(io::ErrorKind::InvalidData)?;
            head.extend_from_slice(&line[..end]);
            head.extend_from_slice(b" HTTP/1.0\r\n");
        } else if line.is_empty() {
            let size = size.unwrap_or(Length::Bytes(0));
            if let Length::Bytes(n) = size {
                head.extend_from_slice(format!("Content-Length: {n}\r\n").as_bytes());
            }
            head.extend_from_slice(b"\r\n");
            return Ok((head, size, original));
        } else {
            let split = line
                .iter()
                .position(|b| *b == b':')
                .ok_or(io::ErrorKind::InvalidData)?;
            let name = &line[..split];
            if name.eq_ignore_ascii_case(b"content-length") {
                size.get_or_insert_with(|| length(&line[split + 1..]));
            } else if ![b"connection".as_slice(), b"transfer-encoding", b"expect"]
                .iter()
                .any(|n| name.eq_ignore_ascii_case(n))
            {
                head.extend_from_slice(line);
                head.extend_from_slice(b"\r\n");
            }
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

async fn connection(stream: TcpStream, client: SocketAddr, app: Router, stop: CancellationToken) {
    #[cfg(target_os = "linux")]
    let Ok(local) = stream.local_addr() else {
        return;
    };
    let (incoming, outgoing) = stream.into_split();
    let mut reader = BufReader::new(incoming);
    let Some(Ok((head, length, original))) = stop.run_until_cancelled(read_head(&mut reader)).await
    else {
        return;
    };
    let source = Source {
        client,
        #[cfg(target_os = "linux")]
        local,
        length,
    };
    let service = service_fn(move |mut request: Request<Incoming>| {
        request.extensions_mut().insert(source);
        request.extensions_mut().insert(original.clone());
        app.clone().oneshot(request)
    });
    let io = join(io::Cursor::new(head).chain(reader), outgoing);
    let future = http1::Builder::new()
        .title_case_headers(true)
        .max_buf_size(6_553_700)
        .serve_connection(TokioIo::new(io), service);
    tokio::pin!(future);
    let result = tokio::select! {
        result=&mut future=>result,
        ()=stop.cancelled()=>{
            future.as_mut().graceful_shutdown();
            let Ok(result)=timeout(Duration::from_secs(2),future).await else{return};
            result
        }
    };
    if let Err(e) = result {
        debug!(target:LOG,"A2A: HTTP connection closed: {e}");
    }
}
