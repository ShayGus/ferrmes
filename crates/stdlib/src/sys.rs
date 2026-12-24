//! `sys`: the values of the program that Hermes looks at. `sys.modules` belongs to the store.

use std::{collections::HashMap, path::PathBuf, sync::LazyLock};

use tokio::task;

use crate::{io::File, prelude::*, record::Record, types::Fields};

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

/// The folders of `sys.path`.
pub(crate) fn places() -> Vec<Val> {
    crate::record::items_of(&PLACES.get()).unwrap_or_default()
}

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

/// The error that the `except` block of a task handles.
static HANDLED: LazyLock<Mutex<HashMap<Option<task::Id>, Error>>> = LazyLock::new(Mutex::default);

/// The next `sys.exception()` of this task gives the error.
pub fn handles(error: &Error) {
    lock(&HANDLED).insert(task::try_id(), error.clone());
}

fn exit(args: &Args) -> Result<()> {
    let code = args.given(0, "status").cloned();
    let args = code.clone().map_or_else(Vec::new, |code| vec![code]);
    Err(Error::with_args("builtins:SystemExit", args).with("code", code.unwrap_or_default()))
}

/// `importlib.util.find_spec(name)`: whether the Python of Hermes has a module, in the folders of
/// `sys.path`.
fn find_spec(args: &Args) -> Result<Val> {
    let name = args.text(0, "name")?;
    let places = places();
    let places = places.iter().filter_map(text_of).map(PathBuf::from);
    let found = places
        .map(|place| place.join(name.replace('.', "/")))
        .find_map(|place| {
            let own = [place.join("__init__.py"), place.with_extension("py")];
            own.into_iter().find(|file| file.is_file())
        });
    Ok(found.map_or(Val::None, |file| {
        let fields = ferrmes_objects::Dict::default();
        fields.put("name", name);
        fields.put("origin", file.to_string_lossy().into_owned());
        Val::object(Fields::new("importlib.machinery:ModuleSpec", fields))
    }))
}

fn version() -> Val {
    let items = vec![3.into(), 14.into(), 6.into(), "final".into(), 0.into()];
    let names = &["major", "minor", "micro", "releaselevel", "serial"];
    Val::object(Record::new("sys:version_info", names, items))
}

/// `sys.flags` of a Python that starts without options.
fn flags() -> Val {
    let names = &[
        "debug",
        "inspect",
        "interactive",
        "optimize",
        "dont_write_bytecode",
        "no_user_site",
        "no_site",
        "ignore_environment",
        "verbose",
        "bytes_warning",
        "quiet",
        "hash_randomization",
        "isolated",
        "dev_mode",
        "utf8_mode",
        "warn_default_encoding",
        "safe_path",
        "int_max_str_digits",
    ];
    let value = |name: &&str| match *name {
        "hash_randomization" => 1.into(),
        "dev_mode" | "safe_path" => false.into(),
        "int_max_str_digits" => 4300.into(),
        _ => 0.into(),
    };
    Val::object(Record::new(
        "sys:flags",
        names,
        names.iter().map(value).collect(),
    ))
}

pub(crate) static NAMES: Names = &[
    ("importlib.util:find_spec", slow!(find_spec)),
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
    ("sys:flags", value!(flags())),
    ("sys:stdin", Native::Changing(|| INPUT.get())),
    ("sys:stdout", Native::Changing(|| OUTPUT.get())),
    ("sys:stderr", Native::Changing(|| ERRORS.get())),
    ("sys:__stdout__", value!(File::standard(1, "<stdout>").ok())),
    ("sys:__stderr__", value!(File::standard(2, "<stderr>").ok())),
    ("sys:argv", Native::Changing(|| ARGUMENTS.get())),
    ("sys:executable", Native::Changing(|| PROGRAM.get())),
    ("sys:path", Native::Changing(|| PLACES.get())),
    ("sys:exit", quick!(exit)),
    (
        "sys:exception",
        quick!(|_: &Args| Ok(lock(&HANDLED).remove(&task::try_id()).map(Val::from))),
    ),
    // The gateway is no program of a virtual environment, and it has no compiled files of Python.
    ("sys:prefix", value!("/usr")),
    ("sys:base_prefix", value!("/usr")),
    ("sys:pycache_prefix", value!(())),
    ("sys:dont_write_bytecode", value!(true)),
    ("sys:orig_argv", Native::Changing(|| ARGUMENTS.get())),
    (
        "sys:_getframe",
        calls!(async |args: Args, world: &World| {
            let depth = args
                .given(0, "depth")
                .and_then(Val::int)
                .unwrap_or_default();
            ferrmes_objects::frame(usize::try_from(depth).unwrap_or_default(), world)
                .ok_or_else(|| value_error("call stack is not deep enough"))
        }),
    ),
    ("sys:getfilesystemencoding", quick!(|_: &Args| Ok("utf-8"))),
    ("sys:getdefaultencoding", quick!(|_: &Args| Ok("utf-8"))),
    ("sys:implementation.name", value!("cpython")),
    (
        "sys:getrefcount",
        quick!(|args: &Args| {
            let count = match args.need(0, "object")? {
                Val::Object(object) => Arc::strong_count(object),
                _ => 1, // a plain value has no owners
            };
            Ok::<_, Error>(count)
        }),
    ),
    (
        "sysconfig:get_platform",
        quick!(|_: &Args| Ok::<_, Error>(format!("linux-{}", std::env::consts::ARCH))),
    ),
];
