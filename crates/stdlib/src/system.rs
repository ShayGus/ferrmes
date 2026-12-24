//! What Hermes asks the system: `errno`, `fcntl`, `platform` and `resource`.

use rustix::{
    fs::FlockOperation,
    io::Errno,
    process::{Resource, Rlimit},
};

use crate::{descriptors, errors::InPython as _, prelude::*};

macro_rules! numbers {
    ($($name:ident = $error:ident),* $(,)?) => {
        fn errorcode() -> Val {
            let all = [$((Val::from(Errno::$error.raw_os_error()), Val::from(stringify!($name)))),*];
            Val::from_iter::<Vec<(Val, Val)>>(all.into())
        }

        pub(crate) static ERRNO: Names = &[
            $((concat!("errno:", stringify!($name)), value!(Errno::$error.raw_os_error())),)*
            ("errno:errorcode", Native::Value(errorcode)),
        ];
    };
}

numbers! {
    EPERM = PERM,
    ENOENT = NOENT,
    ESRCH = SRCH,
    EINTR = INTR,
    EIO = IO,
    ENXIO = NXIO,
    E2BIG = TOOBIG,
    ENOEXEC = NOEXEC,
    EBADF = BADF,
    ECHILD = CHILD,
    EWOULDBLOCK = WOULDBLOCK,
    EAGAIN = AGAIN,
    ENOMEM = NOMEM,
    EACCES = ACCESS,
    EFAULT = FAULT,
    EBUSY = BUSY,
    EEXIST = EXIST,
    EXDEV = XDEV,
    ENODEV = NODEV,
    ENOTDIR = NOTDIR,
    EISDIR = ISDIR,
    EINVAL = INVAL,
    ENFILE = NFILE,
    EMFILE = MFILE,
    ENOTTY = NOTTY,
    ETXTBSY = TXTBSY,
    EFBIG = FBIG,
    ENOSPC = NOSPC,
    ESPIPE = SPIPE,
    EROFS = ROFS,
    EMLINK = MLINK,
    EPIPE = PIPE,
    EDEADLK = DEADLK,
    ENAMETOOLONG = NAMETOOLONG,
    ENOSYS = NOSYS,
    ENOTEMPTY = NOTEMPTY,
    ELOOP = LOOP,
    EPROTO = PROTO,
    ENOTSOCK = NOTSOCK,
    EMSGSIZE = MSGSIZE,
    EOPNOTSUPP = OPNOTSUPP,
    ENOTSUP = NOTSUP,
    EAFNOSUPPORT = AFNOSUPPORT,
    EADDRINUSE = ADDRINUSE,
    EADDRNOTAVAIL = ADDRNOTAVAIL,
    ENETDOWN = NETDOWN,
    ENETUNREACH = NETUNREACH,
    ECONNABORTED = CONNABORTED,
    ECONNRESET = CONNRESET,
    ENOBUFS = NOBUFS,
    EISCONN = ISCONN,
    ENOTCONN = NOTCONN,
    ESHUTDOWN = SHUTDOWN,
    ETIMEDOUT = TIMEDOUT,
    ECONNREFUSED = CONNREFUSED,
    EHOSTDOWN = HOSTDOWN,
    EHOSTUNREACH = HOSTUNREACH,
    EALREADY = ALREADY,
    EINPROGRESS = INPROGRESS,
    ESTALE = STALE,
    EDQUOT = DQUOT,
    ECANCELED = CANCELED,
}

const SHARED: i64 = 1;
const EXCLUSIVE: i64 = 2;
const AT_ONCE: i64 = 4;
const UNLOCK: i64 = 8;

/// `fcntl.flock(file, operation)`. The file is a number, or it has a `fileno()`.
async fn flock(args: Args, world: &World) -> Result<()> {
    let file = args.need(0, "fd")?;
    let number = match int_of(file) {
        Some(number) => Some(number),
        None => int_of(&world.call(file, "fileno", Args::default()).await?),
    };
    let number = number.and_then(|number| i32::try_from(number).ok());
    let number =
        number.ok_or_else(|| value_error("file descriptor cannot be a negative integer"))?;
    let how = args.need_whole(1, "operation")?;
    let how = match (how & !AT_ONCE, how & AT_ONCE != 0) {
        (SHARED, false) => FlockOperation::LockShared,
        (SHARED, true) => FlockOperation::NonBlockingLockShared,
        (EXCLUSIVE, false) => FlockOperation::LockExclusive,
        (EXCLUSIVE, true) => FlockOperation::NonBlockingLockExclusive,
        (UNLOCK, _) => FlockOperation::Unlock,
        _ => return Err(os_error(Errno::INVAL.raw_os_error(), &[])),
    };
    let file = descriptors::find(number)?;
    crate::forms::apart(move || rustix::fs::flock(file, how).here()).await
}

const LIMITS: [(&str, i64, Resource); 6] = [
    ("resource:RLIMIT_CPU", 0, Resource::Cpu),
    ("resource:RLIMIT_CORE", 4, Resource::Core),
    ("resource:RLIMIT_NPROC", 6, Resource::Nproc),
    ("resource:RLIMIT_NOFILE", 7, Resource::Nofile),
    ("resource:RLIMIT_MEMLOCK", 8, Resource::Memlock),
    ("resource:RLIMIT_AS", 9, Resource::As),
];

fn limit(args: &Args) -> Result<Resource> {
    let number = args.need_whole(0, "resource")?;
    let known = LIMITS.into_iter().find(|(_, known, _)| *known == number);
    known
        .map(|(_, _, limit)| limit)
        .ok_or_else(|| value_error("invalid resource specified"))
}

/// `resource.getrlimit(resource)`: the limit now, and the highest one. -1 is no limit.
fn getrlimit(args: &Args) -> Result<Val> {
    let limits = rustix::process::getrlimit(limit(args)?);
    let shown = |limit: Option<u64>| limit.map_or_else(|| (-1).into(), Val::from);
    Ok(Val::tuple([shown(limits.current), shown(limits.maximum)]))
}

fn setrlimit(args: &Args) -> Result<()> {
    let limit = limit(args)?;
    let given = crate::record::items_of(args.need(1, "limits")?);
    let given = given.filter(|given| given.len() == 2);
    let given = given.ok_or_else(|| value_error("expected a tuple of 2 integers"))?;
    let read = |value: &Val| value.int().and_then(|number| u64::try_from(number).ok());
    let limits = Rlimit {
        current: read(&given[0]),
        maximum: read(&given[1]),
    };
    rustix::process::setrlimit(limit, limits).here()
}

fn uname(part: fn(&rustix::system::Uname) -> &std::ffi::CStr) -> String {
    let all = rustix::system::uname();
    part(&all).to_string_lossy().into_owned()
}

macro_rules! uname {
    ($part:ident) => {
        quick!(|_: &Args| Ok::<_, Error>(uname(|all| all.$part())))
    };
}

pub(crate) static NAMES: Names = &[
    ("fcntl:LOCK_SH", value!(SHARED)),
    ("fcntl:LOCK_EX", value!(EXCLUSIVE)),
    ("fcntl:LOCK_NB", value!(AT_ONCE)),
    ("fcntl:LOCK_UN", value!(UNLOCK)),
    ("fcntl:flock", calls!(flock)),
    ("platform:system", uname!(sysname)),
    ("platform:node", uname!(nodename)),
    ("platform:release", uname!(release)),
    ("platform:version", uname!(version)),
    ("platform:machine", uname!(machine)),
    (
        "platform:python_version",
        quick!(|_: &Args| Ok::<_, Error>("3.14.6")),
    ),
    ("resource:RLIMIT_CPU", value!(LIMITS[0].1)),
    ("resource:RLIMIT_CORE", value!(LIMITS[1].1)),
    ("resource:RLIMIT_NPROC", value!(LIMITS[2].1)),
    ("resource:RLIMIT_NOFILE", value!(LIMITS[3].1)),
    ("resource:RLIMIT_MEMLOCK", value!(LIMITS[4].1)),
    ("resource:RLIMIT_AS", value!(LIMITS[5].1)),
    ("resource:RLIM_INFINITY", value!(-1)),
    ("resource:getrlimit", quick!(getrlimit)),
    ("resource:setrlimit", quick!(setrlimit)),
    ("resource:error", Native::Same("builtins:OSError")),
];
