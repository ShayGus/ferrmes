//! `signal`. The store gets the signals from tokio, and a function of Hermes runs on the event loop.
//!
//! Safe Rust cannot give a signal back to the system. So `SIG_DFL` does the usual thing itself (`signal-hook`), and
//! `SIG_IGN` does nothing.

use std::{
    collections::HashMap,
    sync::{LazyLock, PoisonError},
};

use signal_hook::low_level::emulate_default_handler;
use tokio::signal::unix::{SignalKind, signal as listen};

use crate::{arguments::class_name, member::Member, operator::is_same, prelude::*};

const SIGNALS: &str = "signal:Signals";
const HANDLERS: &str = "signal:Handlers";

macro_rules! signals {
    ($($name:ident = $number:literal),* $(,)?) => {
        static KNOWN: LazyLock<Vec<Arc<Member>>> = LazyLock::new(|| {
            let known = [$((stringify!($name), $number)),*];
            let known = known.into_iter().map(|(name, value)| Member { class: SIGNALS, name, value });
            known.map(Arc::new).collect()
        });

        pub(crate) static NAMES: Names = &[
            $(
                (concat!("signal:", stringify!($name)), Native::Value(|| known($number))),
                (concat!("signal:Signals.", stringify!($name)), Native::Value(|| known($number))),
            )*
            ("signal:SIGCLD", Native::Same("signal:SIGCHLD")),
            ("signal:SIGPOLL", Native::Same("signal:SIGIO")),
            ("signal:SIGIOT", Native::Same("signal:SIGABRT")),
            ("signal:SIG_DFL", Native::Value(|| handler(0))),
            ("signal:SIG_IGN", Native::Value(|| handler(1))),
            ("signal:Handlers.SIG_DFL", Native::Same("signal:SIG_DFL")),
            ("signal:Handlers.SIG_IGN", Native::Same("signal:SIG_IGN")),
            ("signal:NSIG", value!(65)),
            (SIGNALS, class!(&["enum:IntEnum"], quickly!(member))),
            (HANDLERS, class!(&["enum:IntEnum"], quickly!(handler_of))),
            ("signal:signal", calls!(async |args: Args, world: &World| handle(&args, world))),
            ("signal:getsignal", calls!(async |args: Args, world: &World| handler_now(&args, world))),
            ("signal:default_int_handler", quick!(interrupt)),
            ("signal:raise_signal", quick!(raise)),
            ("signal:__dict__", Native::Value(module)),
        ];
    };
}

signals! {
    SIGHUP = 1,
    SIGINT = 2,
    SIGQUIT = 3,
    SIGILL = 4,
    SIGTRAP = 5,
    SIGABRT = 6,
    SIGBUS = 7,
    SIGFPE = 8,
    SIGKILL = 9,
    SIGUSR1 = 10,
    SIGSEGV = 11,
    SIGUSR2 = 12,
    SIGPIPE = 13,
    SIGALRM = 14,
    SIGTERM = 15,
    SIGSTKFLT = 16,
    SIGCHLD = 17,
    SIGCONT = 18,
    SIGSTOP = 19,
    SIGTSTP = 20,
    SIGTTIN = 21,
    SIGTTOU = 22,
    SIGURG = 23,
    SIGXCPU = 24,
    SIGXFSZ = 25,
    SIGVTALRM = 26,
    SIGPROF = 27,
    SIGWINCH = 28,
    SIGIO = 29,
    SIGPWR = 30,
    SIGSYS = 31,
    SIGRTMIN = 34,
    SIGRTMAX = 64,
}

fn find(number: i128) -> Option<Val> {
    let found = KNOWN
        .iter()
        .find(|known| i128::from(known.value) == number)?;
    Some(Val::Object(Arc::clone(found) as _))
}

fn known(number: i32) -> Val {
    find(number.into()).unwrap_or_default()
}

fn handler(number: usize) -> Val {
    static KNOWN: LazyLock<[Arc<Member>; 2]> = LazyLock::new(|| {
        [("SIG_DFL", 0), ("SIG_IGN", 1)].map(|(name, value)| {
            Arc::new(Member {
                class: HANDLERS,
                name,
                value,
            })
        })
    });
    let found = KNOWN.get(number).cloned();
    found.map_or(Val::None, |known| Val::Object(known))
}

/// `signal.Signals(number)`.
fn member(args: &Args) -> Result {
    let value = args.need(0, "value")?;
    let found = int_of(value).and_then(find);
    found.ok_or_else(|| value_error(format!("{} is not a valid Signals", value.repr())))
}

fn handler_of(args: &Args) -> Result {
    let value = args.need(0, "value")?;
    let found = int_of(value)
        .and_then(|value| usize::try_from(value).ok())
        .map(handler);
    let found = found.filter(|found| !found.is_none());
    found.ok_or_else(|| value_error(format!("{} is not a valid Handlers", value.repr())))
}

/// How `subprocess` shows the signal that ended a program.
pub(crate) fn shown(number: i32) -> Option<String> {
    find(number.into()).map(|known| known.repr())
}

/// `vars(signal)`, for the numbers of the signals.
fn module() -> Val {
    let handlers = [handler(0), handler(1)].into_iter();
    let handlers = ["SIG_DFL", "SIG_IGN"].into_iter().zip(handlers);
    let signals = KNOWN
        .iter()
        .map(|known| (known.name, Val::Object(Arc::clone(known) as _)));
    let more = [
        ("SIGCLD", known(17)),
        ("SIGPOLL", known(29)),
        ("SIGIOT", known(6)),
    ];
    let all = signals.chain(more).chain(handlers);
    all.map(|(name, value)| (Val::from(name), value)).collect()
}

/// The function for each signal that has one. A signal that is not here is as at the start of a Python program.
static WORK: Mutex<Option<HashMap<i32, Val>>> = Mutex::new(None);

fn number_of(args: &Args) -> Result<i32> {
    let value = args.need(0, "signalnum")?;
    let number = int_of(value).ok_or_else(|| {
        let class = class_name(value);
        type_error(format!(
            "'{class}' object cannot be interpreted as an integer"
        ))
    })?;
    let number = i32::try_from(number).ok();
    let number = number.filter(|number| (1..=64).contains(number));
    number.ok_or_else(|| value_error("signal number out of range"))
}

/// The function that a signal has now.
fn now(number: i32, world: &World) -> Result {
    let known = WORK.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = known.as_ref().and_then(|known| known.get(&number)) {
        return Ok(known.clone());
    }
    Ok(match number {
        2 => world.name("signal:default_int_handler")?,
        // Python ignores a closed pipe and a file that is too large, and gives an error instead.
        13 | 25 => handler(1),
        _ => handler(0),
    })
}

fn handler_now(args: &Args, world: &World) -> Result {
    now(number_of(args)?, world)
}

/// `signal.signal(number, function)`. It gives the function from before.
fn handle(args: &Args, world: &World) -> Result {
    let number = number_of(args)?;
    let new = args.need(1, "handler")?.clone();
    let is_number = |value: &Val| int_of(value).is_some();
    let new = match int_of(&new) {
        Some(0) => handler(0),
        Some(1) => handler(1),
        None if matches!(new, Val::Object(_)) && !is_number(&new) => new,
        _ => {
            return Err(type_error(
                "signal handler must be signal.SIG_IGN, signal.SIG_DFL, or a callable object",
            ));
        }
    };
    if [9, 19].contains(&number) {
        return Err(os_error(22, &[]));
    }
    let old = now(number, world)?;
    let mut work = lock(&WORK);
    let known = work.get_or_insert_default().insert(number, new);
    drop(work);
    if known.is_some() {
        return Ok(old);
    }
    let mut signals =
        listen(SignalKind::from_raw(number)).map_err(|error| io_error(&error, &[]))?;
    let owner = world.clone();
    tokio::spawn(async move {
        while signals.recv().await.is_some() {
            arrive(number, &owner).await;
        }
    });
    Ok(old)
}

/// Does what the program wants for a signal that came.
async fn arrive(number: i32, world: &World) {
    let function = now(number, world).unwrap_or_default();
    if is_same(&function, &handler(1)) {
        return;
    }
    let done = if is_same(&function, &handler(0)) {
        let done = emulate_default_handler(number);
        done.map_err(|error| io_error(&error, &[]))
    } else {
        let owner = world.clone();
        let args = Args::new([known(number), Val::None]);
        let work = async move { owner.call(&function, "__call__", args).await };
        world.on_loop(work).await.map(drop)
    };
    if let Err(error) = done {
        tracing::error!(%error, number, "the function for a signal failed");
    }
}

fn interrupt(_: &Args) -> Result<()> {
    Err(Error::with_args("builtins:KeyboardInterrupt", Vec::new()))
}

fn raise(args: &Args) -> Result<()> {
    crate::os::send_signal(std::process::id().into(), number_of(args)?.into())
}
