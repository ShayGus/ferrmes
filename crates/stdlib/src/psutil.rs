//! `psutil`: running programs, as the crate `procfs` reads them. Only Linux.

use std::{collections::HashMap, net::SocketAddr, time::Duration};

use futures_util::future::BoxFuture;
use procfs::{
    Current as _, Meminfo, ProcError, ProcResult,
    net::{TcpNetEntry, TcpState},
    process::{FDTarget, Process as Program, Stat, all_processes},
};
use tokio::time::{Instant, sleep};

use crate::{arguments::class_name, prelude::*, record::Record};

const PROCESS: &str = "psutil:Process";
const GONE: &str = "psutil:NoSuchProcess";

/// A program with its start. Another program can get the same number later.
struct Process {
    pid: i32,
    start: u64,
    /// The name, once somebody asked for it. The errors show it.
    name: Mutex<Option<String>>,
    /// What `wait_procs` writes.
    code: Mutex<Option<Val>>,
}

/// An error of psutil with the program that it is about.
fn wrong(class: &str, pid: i64, name: Option<&str>, text: &str) -> Error {
    let shown = name.map(|name| format!(", name={}", Val::from(name).repr()));
    let shown = format!("(pid={pid}{})", shown.unwrap_or_default());
    let space = if text.is_empty() { "" } else { " " };
    Error::with_args(class, Vec::new())
        .with_text(format!("{text}{space}{shown}"))
        .with("pid", pid)
        .with("name", name)
        .with("msg", text)
}

fn status_of(letter: char) -> &'static str {
    match letter {
        'R' => "running",
        'S' => "sleeping",
        'D' => "disk-sleep",
        'T' => "stopped",
        't' => "tracing-stop",
        'Z' => "zombie",
        'X' | 'x' => "dead",
        'K' => "wake-kill",
        'W' => "waking",
        'I' => "idle",
        'P' => "parked",
        _ => "?",
    }
}

/// Seconds from the start of the computer.
#[expect(clippy::cast_precision_loss, reason = "both numbers are small")]
fn seconds(start: u64) -> f64 {
    start as f64 / procfs::ticks_per_second() as f64
}

#[expect(clippy::cast_precision_loss, reason = "the number is small")]
fn boot_time() -> Result<f64> {
    let boot = procfs::boot_time_secs();
    boot.map(|boot| boot as f64)
        .map_err(|error| Error::new("builtins:RuntimeError", error.to_string()))
}

/// A named tuple of psutil.
fn tuple(class: &'static str, names: &'static [&'static str], items: Vec<Val>) -> Val {
    Val::object(Record::new(class, names, items))
}

impl Process {
    fn new(pid: i64) -> Result<Self> {
        let small = i32::try_from(pid);
        let small = small.map_err(|_| wrong(GONE, pid, None, "process PID out of range"))?;
        let stat = Program::new(small).and_then(|program| program.stat());
        let stat = stat.map_err(|_| wrong(GONE, pid, None, "process PID not found"))?;
        Ok(Self {
            pid: small,
            start: stat.starttime,
            name: Mutex::default(),
            code: Mutex::default(),
        })
    }

    fn wrong(&self, class: &str, text: &str) -> Error {
        wrong(class, self.pid.into(), lock(&self.name).as_deref(), text)
    }

    fn gone(&self) -> Error {
        self.wrong(GONE, "process no longer exists")
    }

    /// Reads something about the program.
    fn read<T>(&self, work: impl FnOnce(Program) -> ProcResult<T>) -> Result<T> {
        Program::new(self.pid)
            .and_then(work)
            .map_err(|error| match error {
                ProcError::PermissionDenied(_) => self.wrong("psutil:AccessDenied", ""),
                _ => self.gone(),
            })
    }

    fn stat(&self) -> Result<Stat> {
        self.read(|program| program.stat())
    }

    /// Whether this program still runs, also as a zombie.
    fn is_running(&self) -> bool {
        self.stat().is_ok_and(|stat| stat.starttime == self.start)
    }

    fn need_same(&self) -> Result<()> {
        match self.stat() {
            Ok(stat) if stat.starttime != self.start => {
                let text = "process no longer exists and its PID has been reused";
                Err(self.wrong(GONE, text))
            }
            _ => Ok(()),
        }
    }

    fn create_time(&self) -> Result<f64> {
        Ok(seconds(self.start) + boot_time()?)
    }

    fn cmdline(&self) -> Result<Vec<String>> {
        self.read(|program| {
            let words = program.cmdline()?;
            Ok(match words.as_slice() {
                // A program that changes its own line writes spaces.
                [line] if line.contains(' ') => line.split(' ').map(str::to_owned).collect(),
                _ => words,
            })
        })
    }

    fn name(&self) -> Result<String> {
        let mut name = self.stat()?.comm;
        // The system keeps only the first 15 letters.
        if name.len() >= 15
            && let Some(first) = self
                .cmdline()
                .ok()
                .and_then(|words| words.into_iter().next())
            && let Some(long) = first
                .rsplit('/')
                .next()
                .filter(|long| long.starts_with(&name))
        {
            long.clone_into(&mut name);
        }
        *lock(&self.name) = Some(name.clone());
        Ok(name)
    }

    fn uids(&self) -> Result<[u32; 3]> {
        let status = self.read(|program| program.status())?;
        Ok([status.ruid, status.euid, status.suid])
    }

    fn username(&self) -> Result<String> {
        let [own, ..] = self.uids()?;
        let user = uzers::get_user_by_uid(own);
        Ok(user.map_or_else(
            || own.to_string(),
            |user| user.name().to_string_lossy().into_owned(),
        ))
    }

    fn memory(&self) -> Result<Val> {
        let pages = self.read(|program| program.statm())?;
        let of = |pages: u64| Val::from(pages * procfs::page_size());
        let names = &["rss", "vms", "shared", "text", "lib", "data", "dirty"];
        let items = vec![
            of(pages.resident),
            of(pages.size),
            of(pages.shared),
            of(pages.text),
            of(pages.lib),
            of(pages.data),
            of(pages.dt),
        ];
        Ok(tuple("psutil._ntuples:pmem", names, items))
    }

    /// The programs that this one started, with `is_deep` also theirs.
    fn children(&self, is_deep: bool) -> Result<Val> {
        self.need_same()?;
        Self::new(self.pid.into())?;
        let mut below: HashMap<i32, Vec<Self>> = HashMap::new();
        let all = all_processes().map_err(|_| self.gone())?;
        for stat in all.flatten().filter_map(|program| program.stat().ok()) {
            below.entry(stat.ppid).or_default().push(Self {
                pid: stat.pid,
                start: stat.starttime,
                name: Mutex::default(),
                code: Mutex::default(),
            });
        }
        let (mut found, mut next) = (Vec::new(), vec![self.pid]);
        while let Some(parent) = next.pop() {
            for child in below.remove(&parent).unwrap_or_default() {
                // An older program got its number before.
                if child.start < self.start {
                    continue;
                }
                if is_deep {
                    next.push(child.pid);
                }
                found.push(Val::object(child));
            }
        }
        Ok(found.into_iter().collect())
    }

    fn signal(&self, number: i64) -> Result<()> {
        self.need_same()?;
        crate::os::send_signal(self.pid.into(), number).map_err(|error| match error.class() {
            "builtins:ProcessLookupError" => self.gone(),
            "builtins:PermissionError" => self.wrong("psutil:AccessDenied", ""),
            _ => error,
        })
    }

    /// The code of a program that ended. `None` means that it still runs. A child that ended stays a
    /// zombie until its owner asks for it, so the code comes from the system and not from a `wait`.
    fn ended(&self) -> Option<Val> {
        let stat = match self.stat() {
            Ok(stat) if stat.starttime == self.start => stat,
            _ => return Some(Val::None),
        };
        if stat.state != 'Z' || stat.ppid != i32::try_from(std::process::id()).unwrap_or_default() {
            return None;
        }
        let code = stat.exit_code.map(|code| match code & 0x7f {
            0 => code >> 8 & 0xff,
            signal => -signal,
        });
        Some(code.into())
    }

    /// The program that started this one. A younger program only has the number of one that is gone.
    fn parent(&self) -> Result<Option<Self>> {
        let parent = Self::new(self.stat()?.ppid.into()).ok();
        Ok(parent.filter(|parent| parent.start <= self.start))
    }

    async fn wait(&self, args: &Args) -> Result {
        let end = end_of(args, 0)?;
        let mut pause = Duration::from_micros(100);
        loop {
            if let Some(code) = self.ended() {
                return Ok(code);
            }
            if end.is_some_and(|end| Instant::now() >= end) {
                let seconds = args.given(0, "timeout").cloned().unwrap_or_default();
                let text = format!("timeout after {} seconds", seconds.repr());
                let error = self.wrong("psutil:TimeoutExpired", &text);
                return Err(error.with("seconds", seconds));
            }
            sleep(pause).await;
            pause = (pause * 2).min(Duration::from_millis(40));
        }
    }
}

impl Object for Process {
    fn class(&self) -> &'static str {
        PROCESS
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "pid" => Some(self.pid.into()),
            "returncode" => lock(&self.code).clone(),
            "_proc" => Some(Val::object(Inner(self.start))),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "returncode" {
            *lock(&self.code) = Some(value);
        }
        name == "returncode"
    }

    fn has(&self, name: &str) -> bool {
        METHODS.contains(&name)
    }

    fn repr(&self) -> Option<String> {
        let mut parts = vec![format!("pid={}", self.pid)];
        if let (Ok(name), Ok(stat)) = (self.name(), self.stat()) {
            parts.push(format!("name={}", Val::from(name).repr()));
            parts.push(format!("status='{}'", status_of(stat.state)));
        }
        Some(format!("psutil.Process({})", parts.join(", ")))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            PROCESS.into(),
            self.pid.into(),
            self.start.into(),
        ]))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "is_running" => self.is_running().into(),
                "status" => status_of(self.stat()?.state).into(),
                "create_time" => self.create_time()?.into(),
                "ppid" => {
                    self.need_same()?;
                    self.stat()?.ppid.into()
                }
                "name" => self.name()?.into(),
                "cmdline" => self.cmdline()?.into_iter().map(Val::from).collect(),
                "exe" => {
                    let path = self.read(|program| program.exe())?;
                    path.to_string_lossy().into_owned().into()
                }
                "cwd" => {
                    let path = self.read(|program| program.cwd())?;
                    path.to_string_lossy().into_owned().into()
                }
                "username" => self.username()?.into(),
                "uids" => tuple(
                    "psutil._ntuples:puids",
                    &["real", "effective", "saved"],
                    self.uids()?.map(Val::from).into(),
                ),
                "memory_info" => self.memory()?,
                "children" => {
                    let is_deep = args.flag(0, "recursive", false);
                    crate::forms::apart(move || self.children(is_deep)).await?
                }
                "parent" => self.parent()?.map(Val::object).into(),
                "parents" => {
                    let mut above = Vec::new();
                    let mut next = self.parent()?;
                    while let Some(process) = next {
                        next = process.parent()?;
                        above.push(Val::object(process));
                    }
                    above.into_iter().collect()
                }
                "terminate" => self.signal(15)?.into(),
                "kill" => self.signal(9)?.into(),
                "suspend" => self.signal(19)?.into(),
                "resume" => self.signal(18)?.into(),
                "send_signal" => self.signal(args.need_whole(0, "sig")?)?.into(),
                "wait" => self.wait(&args).await?,
                "oneshot" => {
                    let scope = world.name("contextlib:nullcontext")?;
                    world.run(&scope, Args::default()).await?
                }
                _ => return Err(Error::no_field(PROCESS, name)),
            })
        })
    }
}

const METHODS: &[&str] = &[
    "is_running",
    "status",
    "create_time",
    "ppid",
    "name",
    "cmdline",
    "exe",
    "cwd",
    "username",
    "uids",
    "memory_info",
    "children",
    "parent",
    "parents",
    "terminate",
    "kill",
    "suspend",
    "resume",
    "send_signal",
    "wait",
    "oneshot",
];

/// `process._proc`, where Hermes asks for the start without the clock of the computer.
struct Inner(u64);

impl Object for Inner {
    fn class(&self) -> &'static str {
        "psutil._pslinux:Process"
    }

    fn has(&self, name: &str) -> bool {
        name == "create_time"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "create_time" {
                return Err(Error::no_field(self.class(), name));
            }
            let own = seconds(self.0);
            Ok(if args.flag(0, "monotonic", false) {
                own.into()
            } else {
                (own + boot_time()?).into()
            })
        })
    }
}

/// The moment when the time of `timeout` is over.
fn end_of(args: &Args, place: usize) -> Result<Option<Instant>> {
    let Some(limit) = args.float(place, "timeout")? else {
        return Ok(None);
    };
    let length = Duration::try_from_secs_f64(limit).map_err(|_| {
        let limit = args.given(place, "timeout").map_or_default(Val::repr);
        value_error(format!("timeout must be a positive integer, got {limit}"))
    })?;
    Ok(Some(Instant::now() + length))
}

fn process(args: &Args) -> Result<Val> {
    let pid = match args.given(0, "pid").filter(|pid| !pid.is_none()) {
        None => std::process::id().into(),
        Some(pid @ Val::Text(_)) => {
            let class = class_name(pid);
            return Err(type_error(format!(
                "'<' not supported between instances of '{class}' and 'int'"
            )));
        }
        Some(_) => args.need_whole(0, "pid")?,
    };
    if pid < 0 {
        return Err(value_error(format!(
            "pid must be a positive integer (got {pid})"
        )));
    }
    Process::new(pid).map(Val::object)
}

/// `psutil.wait_procs(processes, timeout)`: the ones that ended, and the ones that still run.
async fn wait_procs(args: Args, world: &World) -> Result {
    let mut living = world.items(args.need(0, "procs")?).await?;
    let end = end_of(&args, 1)?;
    let note = args.given(2, "callback").filter(|note| !note.is_none());
    let mut gone = Vec::new();
    loop {
        for (place, one) in std::mem::take(&mut living).into_iter().enumerate() {
            let known = one.as_object::<Process>();
            let known = known.ok_or_else(|| type_error(format!("thing {place} is no Process")))?;
            let Some(code) = known.ended() else {
                living.push(one);
                continue;
            };
            world.set(&one, "returncode", code).await?;
            if let Some(note) = note {
                world.run(note, Args::new([one.clone()])).await?;
            }
            gone.push(one);
        }
        if living.is_empty() || end.is_some_and(|end| Instant::now() >= end) {
            let [gone, living] = [gone, living].map(|all| all.into_iter().collect::<Val>());
            return Ok(Val::tuple([gone, living]));
        }
        sleep(Duration::from_millis(10)).await;
    }
}

fn virtual_memory(_: &Args) -> Result<Val> {
    let info = Meminfo::current();
    let info = info.map_err(|error| Error::new("builtins:OSError", error.to_string()))?;
    let total = info.mem_total;
    let free = info.mem_free;
    let available = info.mem_available.unwrap_or(free);
    let used = total.saturating_sub(available);
    let slab = info.s_reclaimable.unwrap_or_default();
    #[expect(clippy::cast_precision_loss, reason = "a part of 100")]
    let percent = (used as f64 / total as f64 * 1000.0).round_ties_even() / 10.0;
    let names = &[
        "total",
        "available",
        "percent",
        "used",
        "free",
        "active",
        "inactive",
        "buffers",
        "cached",
        "shared",
        "slab",
    ];
    let items = vec![
        total.into(),
        available.into(),
        percent.into(),
        used.into(),
        free.into(),
        info.active.into(),
        info.inactive.into(),
        info.buffers.into(),
        (info.cached + slab).into(),
        info.shmem.into(),
        info.slab.into(),
    ];
    Ok(tuple("psutil._ntuples:svmem", names, items))
}

fn state_of(state: &TcpState) -> &'static str {
    match state {
        TcpState::Established => "ESTABLISHED",
        TcpState::SynSent => "SYN_SENT",
        TcpState::SynRecv | TcpState::NewSynRecv => "SYN_RECV",
        TcpState::FinWait1 => "FIN_WAIT1",
        TcpState::FinWait2 => "FIN_WAIT2",
        TcpState::TimeWait => "TIME_WAIT",
        TcpState::Close => "CLOSE",
        TcpState::CloseWait => "CLOSE_WAIT",
        TcpState::LastAck => "LAST_ACK",
        TcpState::Listen => "LISTEN",
        TcpState::Closing => "CLOSING",
    }
}

fn place_of(address: SocketAddr) -> Val {
    if address.port() == 0 {
        return Val::tuple([]);
    }
    let items = vec![address.ip().to_string().into(), address.port().into()];
    tuple("psutil._ntuples:addr", &["ip", "port"], items)
}

/// `psutil.net_connections(kind="tcp")`.
fn net_connections(args: &Args) -> Result<Val> {
    let kind = args
        .maybe_text(0, "kind")
        .unwrap_or_else(|| "inet".to_owned());
    let (is_4, is_6) = match kind.as_str() {
        "tcp" => (true, true),
        "tcp4" => (true, false),
        "tcp6" => (false, true),
        _ => {
            let text = "the gateway knows only the connections of kind tcp, tcp4 and tcp6";
            return Err(Error::new("builtins:NotImplementedError", text));
        }
    };
    let mut owners = HashMap::new();
    for program in all_processes().into_iter().flatten().flatten() {
        // The files of the programs of other people stay secret.
        for file in program.fd().into_iter().flatten().flatten() {
            if let FDTarget::Socket(socket) = file.target {
                owners.entry(socket).or_insert((program.pid(), file.fd));
            }
        }
    }
    let empty = |all: ProcResult<Vec<TcpNetEntry>>| all.unwrap_or_default();
    let four = if is_4 {
        empty(procfs::net::tcp())
    } else {
        Vec::new()
    };
    let six = if is_6 {
        empty(procfs::net::tcp6())
    } else {
        Vec::new()
    };
    let all = four.into_iter().chain(six).map(|one| {
        let owner = owners.get(&one.inode);
        let family = if one.local_address.is_ipv4() { 2 } else { 10 };
        let names = &["fd", "family", "type", "laddr", "raddr", "status", "pid"];
        let items = vec![
            owner.map_or(-1, |(_, file)| *file).into(),
            family.into(),
            1.into(),
            place_of(one.local_address),
            place_of(one.remote_address),
            state_of(&one.state).into(),
            owner.map(|(pid, _)| *pid).into(),
        ];
        tuple("psutil._ntuples:sconn", names, items)
    });
    Ok(all.collect())
}

macro_rules! words {
    ($($name:ident = $word:literal),* $(,)?) => {
        pub(crate) static WORDS: Names = &[
            $((concat!("psutil:", stringify!($name)), value!($word)),)*
        ];
    };
}

words! {
    STATUS_RUNNING = "running",
    STATUS_SLEEPING = "sleeping",
    STATUS_DISK_SLEEP = "disk-sleep",
    STATUS_STOPPED = "stopped",
    STATUS_TRACING_STOP = "tracing-stop",
    STATUS_ZOMBIE = "zombie",
    STATUS_DEAD = "dead",
    STATUS_IDLE = "idle",
    CONN_ESTABLISHED = "ESTABLISHED",
    CONN_LISTEN = "LISTEN",
    CONN_CLOSE = "CLOSE",
    CONN_TIME_WAIT = "TIME_WAIT",
    CONN_NONE = "NONE",
    LINUX = true,
    POSIX = true,
    MACOS = false,
    WINDOWS = false,
}

pub(crate) static NAMES: Names = &[
    (PROCESS, class!(&[], quickly!(process))),
    ("psutil:Error", Native::Error(&["builtins:Exception"])),
    (GONE, Native::Error(&["psutil:Error"])),
    ("psutil:ZombieProcess", Native::Error(&[GONE])),
    ("psutil:AccessDenied", Native::Error(&["psutil:Error"])),
    ("psutil:TimeoutExpired", Native::Error(&["psutil:Error"])),
    (
        "psutil:pid_exists",
        quick!(|args: &Args| {
            let pid = i32::try_from(args.need_whole(0, "pid")?);
            Ok::<_, Error>(pid.is_ok_and(|pid| pid >= 0 && Program::new(pid).is_ok()))
        }),
    ),
    ("psutil:boot_time", quick!(|_: &Args| boot_time())),
    ("psutil:virtual_memory", quick!(virtual_memory)),
    ("psutil:net_connections", slow!(net_connections)),
    ("psutil:wait_procs", calls!(wait_procs)),
];

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_program_that_listens_is_found_with_its_number() {
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = Val::from(open.local_addr().unwrap().port());
        let all = net_connections(&Args::new(["tcp".into()])).unwrap();
        let Val::List(all) = all else {
            panic!("a list is needed");
        };
        let all = all.items().clone();
        let own = all
            .iter()
            .filter_map(Val::as_object::<Record>)
            .filter(|one| {
                let place = one
                    .get("laddr")
                    .and_then(|place| place.as_object::<Record>());
                place
                    .and_then(|place| place.get("port"))
                    .is_some_and(|known| known.is_equal(&port))
            });
        let own: Vec<_> = own.collect();
        let [one] = own.as_slice() else {
            panic!("there are {} connections", own.len());
        };
        assert_eq!(one.text("status"), "LISTEN");
        assert!(one.get("raddr").unwrap().is_equal(&Val::tuple([])));
        assert!(one.get("pid").unwrap().is_equal(&std::process::id().into()));
        let parts = one.parts().unwrap();
        assert_eq!(parts[6].0, "pid");
    }
}
