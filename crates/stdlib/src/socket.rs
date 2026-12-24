//! `socket`. A call that waits has a thread of its own, as each function that can block.

use std::{
    ffi::OsStr,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpListener},
    os::{
        fd::{AsFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    time::{Duration, Instant},
};

use dns_lookup::{AddrInfo, AddrInfoHints};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    net::{RecvFlags, SendFlags, sockopt},
    system::uname,
};
use socket2::{Domain, Protocol, SockAddr, SockRef, Socket as System, Type};

use crate::{
    arguments::class_name,
    descriptors,
    errors::InPython,
    io::{File, Options},
    prelude::*,
};

const SOCKET: &str = "socket:socket";
const GAIERROR: &str = "socket:gaierror";

/// `socket.socket`.
struct Socket {
    /// `None` after `close`. A call that waits keeps the file open until it ends.
    file: Mutex<Option<Arc<OwnedFd>>>,
    family: i32,
    kind: i32,
    protocol: i32,
    /// The limit of each call. `None` waits without an end.
    wait: Mutex<Option<Duration>>,
}

impl Object for Socket {
    fn class(&self) -> &'static str {
        SOCKET
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "family" => self.family.into(),
            "type" => self.kind.into(),
            "proto" => self.protocol.into(),
            "timeout" => seconds(*lock(&self.wait)),
            _ => return None,
        })
    }
}

fn seconds(wait: Option<Duration>) -> Val {
    wait.map_or(Val::None, |wait| Val::Float(wait.as_secs_f64()))
}

fn timed_out() -> Error {
    let error = Error::new("builtins:TimeoutError", "timed out");
    error
        .with_text("timed out")
        .with("errno", Val::None)
        .with("strerror", Val::None)
}

impl Socket {
    fn new(file: OwnedFd, family: i32, kind: i32, protocol: i32) -> Self {
        let file = Arc::new(file);
        descriptors::publish(&file);
        Self {
            file: Mutex::new(Some(file)),
            family,
            kind,
            protocol,
            wait: Mutex::default(),
        }
    }

    fn open(family: i32, kind: i32, protocol: i32) -> Result<Self> {
        let protocol = Some(protocol).filter(|protocol| *protocol != 0);
        let file = System::new(
            Domain::from(family),
            Type::from(kind),
            protocol.map(Protocol::from),
        );
        Ok(Self::new(
            file.here()?.into(),
            family,
            kind,
            protocol.unwrap_or_default(),
        ))
    }

    fn file(&self) -> Result<Arc<OwnedFd>> {
        let file = lock(&self.file).clone();
        file.ok_or_else(|| os_error(Errno::BADF.raw_os_error(), &[]))
    }

    /// Asks the system, without a wait.
    fn ask<T, E: Into<io::Error>>(
        &self,
        work: impl FnOnce(&OwnedFd) -> std::result::Result<T, E>,
    ) -> Result<T> {
        work(&*self.file()?).here()
    }

    /// Does work that can wait for the other side, at most as long as `settimeout` says.
    fn wait_for<T, E: Into<io::Error>>(
        &self,
        what: PollFlags,
        mut work: impl FnMut(&OwnedFd) -> std::result::Result<T, E>,
    ) -> Result<T> {
        let file = self.file()?;
        let wait = lock(&self.wait).filter(|wait| !wait.is_zero());
        let end = wait.map(|wait| Instant::now() + wait);
        loop {
            if let Some(end) = end {
                until(&file, what, end)?;
            }
            match work(&file).map_err(Into::into) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock && end.is_some() => {}
                done => return done.here(),
            }
        }
    }

    fn set_wait(&self, wait: Option<Duration>) -> Result<()> {
        self.ask(|file| SockRef::from(file).set_nonblocking(wait.is_some()))?;
        *lock(&self.wait) = wait;
        Ok(())
    }

    fn connect(&self, address: &SockAddr) -> Result<()> {
        let file = self.file()?;
        let wait = *lock(&self.wait);
        let error = match SockRef::from(&*file).connect(address) {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let is_waiting = error.raw_os_error() == Some(Errno::INPROGRESS.raw_os_error());
        let Some(wait) = wait.filter(|wait| is_waiting && !wait.is_zero()) else {
            return Err(io_error(&error, &[]));
        };
        until(&file, PollFlags::OUT, Instant::now() + wait)?;
        match SockRef::from(&*file).take_error().here()? {
            Some(error) => Err(io_error(&error, &[])),
            None => Ok(()),
        }
    }
}

/// The object for a socket that is open already.
pub(crate) fn of_file(file: OwnedFd) -> Result<Val> {
    let known = SockRef::from(&file);
    let family = known.domain().here()?.into();
    let (kind, protocol) = (known.r#type().here()?, known.protocol().here()?);
    let protocol = protocol.map_or(0, i32::from);
    Ok(Val::object(Socket::new(
        file,
        family,
        kind.into(),
        protocol,
    )))
}

/// Waits until the system can read or write.
fn until(file: &OwnedFd, what: PollFlags, end: Instant) -> Result<()> {
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).ok();
        match poll(&mut [PollFd::new(file, what)], left.as_ref()) {
            Ok(0) => return Err(timed_out()),
            Err(Errno::INTR) => {}
            done => return done.map(drop).here(),
        }
    }
}

/// A number of the system as an argument.
fn small(args: &Args, place: usize, name: &str, usual: i32) -> Result<i32> {
    let number = args.whole(place, name)?.unwrap_or(usual.into());
    i32::try_from(number).map_err(|_| {
        Error::new(
            "builtins:OverflowError",
            "signed integer is greater than maximum",
        )
    })
}

fn make(args: &Args) -> Result<Val> {
    // `-1` is the usual one for the class of Python.
    let usual = |number: i32, usual: i32| if number == -1 { usual } else { number };
    let family = usual(small(args, 0, "family", -1)?, libc::AF_INET);
    let kind = usual(small(args, 1, "type", -1)?, libc::SOCK_STREAM);
    let protocol = usual(small(args, 2, "proto", -1)?, 0);
    let Some(number) = args.given(3, "fileno").and_then(int_of) else {
        return Ok(Val::object(Socket::open(family, kind, protocol)?));
    };
    let number = i32::try_from(number).unwrap_or(-1);
    let file = descriptors::take(number)?;
    let file = Arc::try_unwrap(file).or_else(|file| file.try_clone().here())?;
    Ok(Val::object(Socket::new(file, family, kind, protocol)))
}

/// `socket.fromfd(fd, family, type, proto=0)`: another number for the same connection.
fn from_number(args: &Args) -> Result<Val> {
    let number = small(args, 0, "fd", -1)?;
    let file = descriptors::find(number)?
        .as_fd()
        .try_clone_to_owned()
        .here()?;
    Ok(Val::object(Socket::new(
        file,
        small(args, 1, "family", libc::AF_INET)?,
        small(args, 2, "type", libc::SOCK_STREAM)?,
        small(args, 3, "proto", 0)?,
    )))
}

// Addresses.

fn port_of(call: &str, value: Option<&Val>) -> Result<u16> {
    let port = value.and_then(int_of);
    let port = port.ok_or_else(|| {
        let class = value.map_or("nothing", class_name);
        type_error(format!(
            "'{class}' object cannot be interpreted as an integer"
        ))
    })?;
    u16::try_from(port).map_err(|_| {
        let text = format!("{call}(): port must be 0-65535.");
        Error::new("builtins:OverflowError", text)
    })
}

/// The address that Python has as a tuple, or as a path for a socket of this computer.
fn address_of(call: &str, family: i32, value: &Val) -> Result<SockAddr> {
    if family == libc::AF_UNIX {
        let path = match value {
            Val::Bytes(bytes) => bytes.to_vec(),
            value => text_of(value)
                .ok_or_else(|| {
                    let class = class_name(value);
                    type_error(format!("a bytes-like object is required, not '{class}'"))
                })?
                .into_bytes(),
        };
        return SockAddr::unix(OsStr::from_bytes(&path))
            .map_err(|_| Error::new("builtins:OSError", "AF_UNIX path too long"));
    }
    let name = if family == libc::AF_INET6 {
        "AF_INET6"
    } else {
        "AF_INET"
    };
    let Val::Tuple(parts) = value else {
        let class = class_name(value);
        return Err(type_error(format!(
            "{call}(): {name} address must be tuple, not {class}"
        )));
    };
    let host = parts
        .first()
        .and_then(text_of)
        .ok_or_else(|| type_error("str, bytes or bytearray expected, not NoneType".to_owned()))?;
    let port = port_of(call, parts.get(1))?;
    let ip = match (host.as_str(), family) {
        ("", libc::AF_INET6) => (Ipv6Addr::UNSPECIFIED, 0).into(),
        ("", _) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        ("<broadcast>", libc::AF_INET) => (Ipv4Addr::BROADCAST, 0).into(),
        _ => first_address(&host, family)?,
    };
    let extra = |place: usize| {
        let number = parts.get(place).and_then(int_of);
        number.and_then(|number| u32::try_from(number).ok())
    };
    Ok(match ip {
        SocketAddr::V4(ip) => SocketAddr::from((*ip.ip(), port)).into(),
        SocketAddr::V6(ip) => {
            let scope = extra(3).unwrap_or(ip.scope_id());
            SocketAddrV6::new(*ip.ip(), port, extra(2).unwrap_or_default(), scope).into()
        }
    })
}

/// The address of a host with a name or a number.
fn first_address(host: &str, family: i32) -> Result<SocketAddr> {
    if let Ok(ip) = host.parse::<IpAddr>()
        && ip.is_ipv6() == (family == libc::AF_INET6)
    {
        return Ok((ip, 0).into());
    }
    let hints = AddrInfoHints {
        address: family,
        ..AddrInfoHints::default()
    };
    let found = look_up(Some(host), None, hints)?.into_iter().next();
    found.map(|found| found.sockaddr).ok_or_else(|| {
        Error::new(
            "builtins:OSError",
            "getaddrinfo returns an empty list".to_owned(),
        )
    })
}

fn shown(address: &SockAddr) -> Val {
    if let Some(address) = address.as_socket() {
        return tuple_of(address);
    }
    if let Some(name) = address.as_abstract_namespace() {
        return [&[0], name].concat().into();
    }
    let path = address.as_pathname();
    path.map_or_else(String::new, |path| path.to_string_lossy().into_owned())
        .into()
}

pub(crate) fn tuple_of(address: SocketAddr) -> Val {
    let port = Val::Int(address.port().into());
    match address {
        SocketAddr::V4(address) => Val::tuple([address.ip().to_string().into(), port]),
        SocketAddr::V6(address) => Val::tuple([
            address.ip().to_string().into(),
            port,
            Val::Int(address.flowinfo().into()),
            Val::Int(address.scope_id().into()),
        ]),
    }
}

/// Asks the system for the addresses of a name.
fn look_up(
    host: Option<&str>,
    service: Option<&str>,
    hints: AddrInfoHints,
) -> Result<Vec<AddrInfo>> {
    let ascii = host.map(|host| {
        if host.is_ascii() {
            return Ok(host.to_owned());
        }
        idna::domain_to_ascii(host).map_err(|_| {
            Error::new(
                "builtins:UnicodeError",
                "encoding with 'idna' codec failed (UnicodeError: label empty or too long)",
            )
        })
    });
    let ascii = ascii.transpose()?;
    let found = dns_lookup::getaddrinfo(ascii.as_deref(), service, Some(hints));
    let found = found.map_err(|error| {
        let number = error.error_num();
        let error = io::Error::from(error);
        if number == libc::EAI_SYSTEM {
            return io_error(&error, &[]);
        }
        let text = error.to_string();
        let text = text.rsplit(": ").next().unwrap_or_default().to_owned();
        crate::errors::os_error_as(GAIERROR, number, text, &[])
    })?;
    found.collect::<io::Result<_>>().here()
}

/// A host or a port as an argument: a text, bytes, a number, or `None`.
fn place_of(value: Option<&Val>) -> Option<String> {
    match value? {
        Val::Bytes(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        value => text_of(value).or(int_of(value).map(|number| number.to_string())),
    }
}

/// `getaddrinfo(host, port, family=0, type=0, proto=0, flags=0)`
fn get_address_info(args: &Args) -> Result<Val> {
    let hints = AddrInfoHints {
        address: small(args, 2, "family", 0)?,
        socktype: small(args, 3, "type", 0)?,
        protocol: small(args, 4, "proto", 0)?,
        flags: small(args, 5, "flags", 0)?,
    };
    let (host, port) = (
        place_of(args.given(0, "host")),
        place_of(args.given(1, "port")),
    );
    let found = look_up(host.as_deref(), port.as_deref(), hints)?;
    let rows = found.into_iter().map(|found| {
        Val::tuple([
            found.address.into(),
            found.socktype.into(),
            found.protocol.into(),
            found.canonname.unwrap_or_default().into(),
            tuple_of(found.sockaddr),
        ])
    });
    Ok(rows.collect())
}

/// `create_connection(address, timeout=..., source_address=None)`: the first address of the host that answers.
fn create_connection(args: &Args) -> Result<Val> {
    let Some(Val::Tuple(address)) = args.given(0, "address") else {
        return Err(type_error("cannot unpack non-iterable object"));
    };
    let wait = limit(args.given(1, "timeout"))?;
    let from = args
        .given(2, "source_address")
        .filter(|from| from.is_true());
    let hints = AddrInfoHints {
        socktype: libc::SOCK_STREAM,
        ..AddrInfoHints::default()
    };
    let (host, port) = (place_of(address.first()), place_of(address.get(1)));
    let mut last = Error::new("builtins:OSError", "getaddrinfo returns an empty list");
    for found in look_up(host.as_deref(), port.as_deref(), hints)? {
        let connected =
            Socket::open(found.address, found.socktype, found.protocol).and_then(|socket| {
                if wait.is_some() {
                    socket.set_wait(wait)?;
                }
                if let Some(from) = from {
                    let from = address_of("bind", found.address, from)?;
                    socket.ask(|file| SockRef::from(file).bind(&from))?;
                }
                socket.connect(&found.sockaddr.into())?;
                Ok(socket)
            });
        match connected {
            Ok(socket) => return Ok(Val::object(socket)),
            Err(error) => last = error,
        }
    }
    Err(last)
}

// The methods.

type Me = Arc<Socket>;

fn me(args: &Args) -> Result<Me> {
    args.me::<Socket>()
}

/// The seconds of `settimeout`.
fn limit(value: Option<&Val>) -> Result<Option<Duration>> {
    let Some(value) = value.filter(|value| !value.is_none()) else {
        return Ok(None);
    };
    let wait = crate::arguments::number_of(value).ok_or_else(|| {
        let class = class_name(value);
        type_error(format!(
            "'{class}' object cannot be interpreted as an integer"
        ))
    })?;
    let wait = Duration::try_from_secs_f64(wait);
    wait.map(Some)
        .map_err(|_| value_error("Timeout value out of range"))
}

/// The numbers of an option that the system has as a structure.
fn numbers<const N: usize>(value: &Val) -> [i64; N] {
    let bytes = value.bytes().unwrap_or_default();
    let mut numbers = [0; N];
    if bytes.len() == 4 * N {
        for (number, bytes) in numbers.iter_mut().zip(bytes.as_chunks().0) {
            *number = i32::from_ne_bytes(*bytes).into();
        }
    } else {
        for (number, bytes) in numbers.iter_mut().zip(bytes.as_chunks().0) {
            *number = i64::from_ne_bytes(*bytes);
        }
    }
    numbers
}

fn unknown_option() -> Error {
    os_error(Errno::NOPROTOOPT.raw_os_error(), &[])
}

fn set_option(args: &Args) -> Result<()> {
    let socket = me(args)?;
    let (level, name) = (small(args, 1, "level", 0)?, small(args, 2, "optname", 0)?);
    let value = args.given(3, "value").cloned().unwrap_or_default();
    let number = int_of(&value).unwrap_or_default();
    let is_on = number != 0;
    let size = usize::try_from(number).unwrap_or_default();
    let count = u32::try_from(number).unwrap_or_default();
    let time = Duration::from_secs(count.into());
    let whole = |number: i64| u64::try_from(number).unwrap_or_default();
    let limit = || {
        let [seconds, micros] = numbers::<2>(&value);
        let limit = Duration::from_secs(whole(seconds)) + Duration::from_micros(whole(micros));
        Some(limit).filter(|limit| !limit.is_zero())
    };
    let file = socket.file()?;
    let file = &*file;
    match (level, name) {
        (libc::SOL_SOCKET, libc::SO_REUSEADDR) => sockopt::set_socket_reuseaddr(file, is_on),
        (libc::SOL_SOCKET, libc::SO_REUSEPORT) => sockopt::set_socket_reuseport(file, is_on),
        (libc::SOL_SOCKET, libc::SO_KEEPALIVE) => sockopt::set_socket_keepalive(file, is_on),
        (libc::SOL_SOCKET, libc::SO_BROADCAST) => sockopt::set_socket_broadcast(file, is_on),
        (libc::SOL_SOCKET, libc::SO_RCVBUF) => sockopt::set_socket_recv_buffer_size(file, size),
        (libc::SOL_SOCKET, libc::SO_SNDBUF) => sockopt::set_socket_send_buffer_size(file, size),
        (libc::SOL_SOCKET, libc::SO_RCVTIMEO) => {
            sockopt::set_socket_timeout(file, sockopt::Timeout::Recv, limit())
        }
        (libc::SOL_SOCKET, libc::SO_SNDTIMEO) => {
            sockopt::set_socket_timeout(file, sockopt::Timeout::Send, limit())
        }
        (libc::SOL_SOCKET, libc::SO_LINGER) => {
            let [is_on, seconds] = numbers::<2>(&value);
            let wait = (is_on != 0).then(|| Duration::from_secs(whole(seconds)));
            sockopt::set_socket_linger(file, wait)
        }
        (libc::IPPROTO_TCP, libc::TCP_NODELAY) => sockopt::set_tcp_nodelay(file, is_on),
        (libc::IPPROTO_TCP, libc::TCP_KEEPIDLE) => sockopt::set_tcp_keepidle(file, time),
        (libc::IPPROTO_TCP, libc::TCP_KEEPINTVL) => sockopt::set_tcp_keepintvl(file, time),
        (libc::IPPROTO_TCP, libc::TCP_KEEPCNT) => sockopt::set_tcp_keepcnt(file, count),
        (libc::IPPROTO_IPV6, libc::IPV6_V6ONLY) => sockopt::set_ipv6_v6only(file, is_on),
        _ => return Err(unknown_option()),
    }
    .here()
}

fn get_option(args: &Args) -> Result<Val> {
    let socket = me(args)?;
    let (level, name) = (small(args, 1, "level", 0)?, small(args, 2, "optname", 0)?);
    let file = socket.file()?;
    let file = &*file;
    if (level, name) == (libc::SOL_SOCKET, libc::SO_PEERCRED) {
        let who = sockopt::socket_peercred(file).here()?;
        let parts = [
            who.pid.as_raw_nonzero().get().cast_unsigned(),
            who.uid.as_raw(),
            who.gid.as_raw(),
        ];
        let bytes: Vec<u8> = parts.into_iter().flat_map(u32::to_ne_bytes).collect();
        return Ok(bytes.into());
    }
    let whole = |size: usize| i64::try_from(size).unwrap_or(i64::MAX);
    let seconds = |time: Duration| i64::try_from(time.as_secs()).unwrap_or(i64::MAX);
    let number: i64 = match (level, name) {
        (libc::SOL_SOCKET, libc::SO_REUSEADDR) => sockopt::socket_reuseaddr(file).map(i64::from),
        (libc::SOL_SOCKET, libc::SO_REUSEPORT) => sockopt::socket_reuseport(file).map(i64::from),
        (libc::SOL_SOCKET, libc::SO_KEEPALIVE) => sockopt::socket_keepalive(file).map(i64::from),
        (libc::SOL_SOCKET, libc::SO_RCVBUF) => sockopt::socket_recv_buffer_size(file).map(whole),
        (libc::SOL_SOCKET, libc::SO_SNDBUF) => sockopt::socket_send_buffer_size(file).map(whole),
        (libc::SOL_SOCKET, libc::SO_TYPE) => {
            sockopt::socket_type(file).map(|kind| kind.as_raw().into())
        }
        (libc::SOL_SOCKET, libc::SO_ERROR) => sockopt::socket_error(file)
            .map(|error| error.err().map_or(0, |error| error.raw_os_error().into())),
        (libc::IPPROTO_TCP, libc::TCP_NODELAY) => sockopt::tcp_nodelay(file).map(i64::from),
        (libc::IPPROTO_TCP, libc::TCP_KEEPIDLE) => sockopt::tcp_keepidle(file).map(seconds),
        (libc::IPPROTO_TCP, libc::TCP_KEEPINTVL) => sockopt::tcp_keepintvl(file).map(seconds),
        (libc::IPPROTO_TCP, libc::TCP_KEEPCNT) => sockopt::tcp_keepcnt(file).map(i64::from),
        (libc::IPPROTO_IPV6, libc::IPV6_V6ONLY) => sockopt::ipv6_v6only(file).map(i64::from),
        _ => return Err(unknown_option()),
    }
    .here()?;
    Ok(number.into())
}

fn bind(args: &Args) -> Result<()> {
    let socket = me(args)?;
    let address = address_of("bind", socket.family, args.need(1, "address")?)?;
    socket.ask(|file| SockRef::from(file).bind(&address))
}

/// The port of a `socket.socket`, for a server. It gets a number of its own, so both must close.
pub fn listener(socket: &Val, backlog: i32) -> Result<TcpListener> {
    let socket = socket.as_object::<Socket>();
    let socket =
        socket.ok_or_else(|| Error::new("builtins:TypeError", "a server needs a socket"))?;
    socket.ask(|file| {
        SockRef::from(file).listen(backlog)?;
        Ok::<_, io::Error>(TcpListener::from(file.try_clone()?))
    })
}

fn listen(args: &Args) -> Result<()> {
    let backlog = small(args, 1, "backlog", 128)?.max(0);
    me(args)?.ask(|file| SockRef::from(file).listen(backlog))
}

fn connect(args: &Args) -> Result<()> {
    let socket = me(args)?;
    let address = address_of("connect", socket.family, args.need(1, "address")?)?;
    socket.connect(&address)
}

/// `connect_ex`: the number of the error, and 0 without one.
fn connect_number(args: &Args) -> Result<Val> {
    match connect(args) {
        Ok(()) => Ok(0.into()),
        Err(error) if error.class() == "builtins:TimeoutError" => {
            Ok(error.field("errno").unwrap_or(libc::EAGAIN.into()))
        }
        Err(error) => error.field("errno").ok_or(error),
    }
}

fn accept(args: &Args) -> Result<Val> {
    let socket = me(args)?;
    let (new, from) = socket.wait_for(PollFlags::IN, |file| SockRef::from(file).accept())?;
    let new = Socket::new(new.into(), socket.family, socket.kind, socket.protocol);
    Ok(Val::tuple([Val::object(new), shown(&from)]))
}

fn receive(args: &Args) -> Result<Val> {
    let socket = me(args)?;
    let size = usize::try_from(args.need_whole(1, "bufsize")?)
        .map_err(|_| value_error("negative buffersize in recv"))?;
    let flags = small(args, 2, "flags", 0)?.cast_unsigned();
    let flags = RecvFlags::from_bits_retain(flags);
    let mut bytes = vec![0; size];
    let (_, count) = socket.wait_for(PollFlags::IN, |file| {
        rustix::net::recv(file, bytes.as_mut_slice(), flags)
    })?;
    bytes.truncate(count);
    Ok(bytes.into())
}

fn data_of(args: &Args) -> Result<Vec<u8>> {
    let data = args.need(1, "data")?;
    let bytes = data.bytes().map(<[u8]>::to_vec);
    bytes.ok_or_else(|| {
        let class = class_name(data);
        type_error(format!("a bytes-like object is required, not '{class}'"))
    })
}

fn send(args: &Args, is_all: bool) -> Result<usize> {
    let socket = me(args)?;
    let data = data_of(args)?;
    let flags = small(args, 2, "flags", 0)?.cast_unsigned();
    let flags = SendFlags::from_bits_retain(flags);
    let mut done = 0;
    loop {
        done += socket.wait_for(PollFlags::OUT, |file| {
            rustix::net::send(file, &data[done..], flags)
        })?;
        if !is_all || done >= data.len() {
            return Ok(done);
        }
    }
}

fn shut_down(args: &Args) -> Result<()> {
    use rustix::net::Shutdown;
    let how = match small(args, 1, "how", 0)? {
        libc::SHUT_RD => Shutdown::Read,
        libc::SHUT_WR => Shutdown::Write,
        libc::SHUT_RDWR => Shutdown::Both,
        _ => return Err(os_error(Errno::INVAL.raw_os_error(), &[])),
    };
    me(args)?.ask(|file| rustix::net::shutdown(file, how))
}

fn close(args: &Args) -> Result<()> {
    lock(&me(args)?.file).take();
    Ok(())
}

fn number_of(args: &Args) -> Result<i32> {
    use std::os::fd::AsRawFd;
    let file = lock(&me(args)?.file).clone();
    Ok(file.map_or(-1, |file| file.as_raw_fd()))
}

/// `detach`: the number goes on without this object.
fn detach(args: &Args) -> Result<i32> {
    let Some(file) = lock(&me(args)?.file).take() else {
        return Ok(-1);
    };
    let file = Arc::try_unwrap(file).or_else(|file| file.try_clone().here())?;
    Ok(descriptors::keep(file))
}

/// `makefile(mode="r", buffering=None, *, encoding=None, errors=None, newline=None)`
fn make_file(args: &Args) -> Result<Val> {
    let mode = args.maybe_text(1, "mode").unwrap_or_else(|| "r".into());
    let text = |name| args.named(name).and_then(text_of);
    let (encoding, errors, newline) = (text("encoding"), text("errors"), text("newline"));
    let options = Options::new(
        &mode,
        encoding.as_deref(),
        errors.as_deref(),
        newline.as_deref(),
    )?;
    Ok(Val::object(File::new(
        me(args)?.file()?,
        Val::None,
        &options,
    )))
}

macro_rules! constants {
    ($($name:ident)+) => {
        &[$((concat!("socket:", stringify!($name)), value!(libc::$name))),+]
    };
}

/// The numbers of the system.
pub(crate) static CONSTANTS: Names = constants! {
    AF_UNSPEC AF_INET AF_INET6 AF_UNIX
    SOCK_STREAM SOCK_DGRAM
    SOL_SOCKET SO_REUSEADDR SO_REUSEPORT SO_KEEPALIVE SO_BROADCAST SO_RCVBUF SO_SNDBUF SO_RCVTIMEO SO_SNDTIMEO
    SO_LINGER SO_PEERCRED SO_TYPE SO_ERROR SOMAXCONN
    IPPROTO_TCP IPPROTO_UDP IPPROTO_IPV6 IPV6_V6ONLY
    TCP_NODELAY TCP_KEEPIDLE TCP_KEEPINTVL TCP_KEEPCNT
    MSG_PEEK MSG_DONTWAIT MSG_WAITALL
    SHUT_RD SHUT_WR SHUT_RDWR
    AI_PASSIVE AI_CANONNAME AI_NUMERICHOST AI_NUMERICSERV AI_ADDRCONFIG
    EAI_NONAME EAI_AGAIN EAI_FAIL EAI_FAMILY
};

pub(crate) static NAMES: Names = &[
    (SOCKET, class!(&["builtins:object"], quickly!(make))),
    (GAIERROR, Native::Error(&["builtins:OSError"])),
    ("socket:herror", Native::Error(&["builtins:OSError"])),
    ("socket:timeout", Native::Same("builtins:TimeoutError")),
    ("socket:error", Native::Same("builtins:OSError")),
    ("socket:has_ipv6", value!(true)),
    ("_socket:gethostname", Native::Same("socket:gethostname")),
    (
        "socket:gethostname",
        quick!(|_: &Args| {
            let name = uname().nodename().to_string_lossy().into_owned();
            Ok::<_, Error>(name)
        }),
    ),
    ("socket:getaddrinfo", slow!(get_address_info)),
    ("socket:create_connection", slow!(create_connection)),
    ("socket:fromfd", quick!(from_number)),
    ("socket:socket.setsockopt", quick!(set_option)),
    ("socket:socket.getsockopt", quick!(get_option)),
    ("socket:socket.bind", slow!(bind)),
    ("socket:socket.listen", quick!(listen)),
    ("socket:socket.connect", slow!(connect)),
    ("socket:socket.connect_ex", slow!(connect_number)),
    ("socket:socket.accept", slow!(accept)),
    ("socket:socket.recv", slow!(receive)),
    ("socket:socket.send", slow!(|args| send(args, false))),
    (
        "socket:socket.sendall",
        slow!(|args| send(args, true).map(|_| Val::None)),
    ),
    ("socket:socket.shutdown", quick!(shut_down)),
    ("socket:socket.close", quick!(close)),
    ("socket:socket.detach", quick!(detach)),
    ("socket:socket.fileno", quick!(number_of)),
    ("socket:socket.makefile", quick!(make_file)),
    (
        "socket:socket.setblocking",
        quick!(|args: &Args| {
            let wait = (!args.flag(1, "flag", true)).then_some(Duration::ZERO);
            me(args)?.set_wait(wait)
        }),
    ),
    (
        "socket:socket.settimeout",
        quick!(|args: &Args| me(args)?.set_wait(limit(args.given(1, "value"))?)),
    ),
    (
        "socket:socket.gettimeout",
        quick!(|args: &Args| Ok::<_, Error>(seconds(*lock(&me(args)?.wait)))),
    ),
    (
        "socket:socket.getsockname",
        quick!(|args: &Args| {
            let address = me(args)?.ask(|file| SockRef::from(file).local_addr())?;
            Ok::<_, Error>(shown(&address))
        }),
    ),
    (
        "socket:socket.getpeername",
        quick!(|args: &Args| {
            let address = me(args)?.ask(|file| SockRef::from(file).peer_addr())?;
            Ok::<_, Error>(shown(&address))
        }),
    ),
    (
        "socket:socket.__enter__",
        quick!(|args: &Args| me(args).map(|me| Val::Object(me))),
    ),
    ("socket:socket.__exit__", quick!(close)),
];
