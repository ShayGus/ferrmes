//! `sys`: the values of the program that Hermes looks at. `sys.modules` belongs to the store.

use std::sync::LazyLock;

use crate::{io::File, prelude::*, record::Record};

/// Values that Hermes can change, such as `sys.stdout`.
struct Changing(LazyLock<Mutex<Val>>);

impl Changing {
    const fn new(first: fn() -> Mutex<Val>) -> Self {
        Self(LazyLock::new(first))
    }

    fn get(&self) -> Val {
        lock(&self.0).clone()
    }
}

fn standard(number: i32, name: &str) -> Mutex<Val> {
    Mutex::new(File::standard(number, name).unwrap_or_default())
}

static INPUT: Changing = Changing::new(|| standard(0, "<stdin>"));
static OUTPUT: Changing = Changing::new(|| standard(1, "<stdout>"));
static ERRORS: Changing = Changing::new(|| standard(2, "<stderr>"));
static ARGUMENTS: Changing = Changing::new(|| {
    let all = std::env::args_os().map(|word| word.to_string_lossy().into_owned());
    Mutex::new(all.collect())
});
static PROGRAM: Changing = Changing::new(|| {
    let program = std::env::current_exe().unwrap_or_default();
    Mutex::new(program.to_string_lossy().into_owned().into())
});
static PLACES: Changing = Changing::new(|| Mutex::new(Val::from_iter::<[Val; 0]>([])));

pub(crate) fn output() -> Val {
    OUTPUT.get()
}

pub(crate) fn errors() -> Val {
    ERRORS.get()
}

/// `sys.stdout = value` and the like. `false` means that there is no such value here.
pub fn set(name: &str, value: Val) -> bool {
    let place = match name {
        "stdin" => &INPUT,
        "stdout" => &OUTPUT,
        "stderr" => &ERRORS,
        "argv" => &ARGUMENTS,
        "executable" => &PROGRAM,
        "path" => &PLACES,
        _ => return false,
    };
    *lock(&place.0) = value;
    true
}

fn exit(args: &Args) -> Result<()> {
    let code = args.given(0, "status").cloned();
    let args = code.clone().map_or_else(Vec::new, |code| vec![code]);
    Err(Error::with_args("builtins:SystemExit", args).with("code", code.unwrap_or_default()))
}

fn version() -> Val {
    let items = vec![3.into(), 14.into(), 6.into(), "final".into(), 0.into()];
    let names = &["major", "minor", "micro", "releaselevel", "serial"];
    Val::object(Record::new("sys:version_info", names, items))
}

pub(crate) static NAMES: Names = &[
    ("sys:platform", value!("linux")),
    (
        "sys:byteorder",
        value!(if cfg!(target_endian = "little") {
            "little"
        } else {
            "big"
        }),
    ),
    ("sys:maxsize", value!(i64::MAX)),
    ("sys:maxunicode", value!(0x0010_ffff)),
    ("sys:version_info", value!(version())),
    ("sys:stdin", value!(INPUT.get())),
    ("sys:stdout", value!(OUTPUT.get())),
    ("sys:stderr", value!(ERRORS.get())),
    ("sys:__stdout__", value!(File::standard(1, "<stdout>").ok())),
    ("sys:__stderr__", value!(File::standard(2, "<stderr>").ok())),
    ("sys:argv", value!(ARGUMENTS.get())),
    ("sys:executable", value!(PROGRAM.get())),
    ("sys:path", value!(PLACES.get())),
    ("sys:exit", quick!(exit)),
    ("sys:getfilesystemencoding", quick!(|_: &Args| Ok("utf-8"))),
    ("sys:getdefaultencoding", quick!(|_: &Args| Ok("utf-8"))),
];
