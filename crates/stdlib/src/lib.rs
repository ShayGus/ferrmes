//! The standard library of Python, as far as the gateway of Hermes uses it.
//!
//! The rules name a function of Python by its module, such as `os.path:join`. [`NAMES`] has these functions in Rust, and
//! a store of live objects ([`ferrmes_objects::World`]) finds them there. Each result is the same as the one of
//! Python 3.14, and `tests/python.rs` compares them.
//!
//! A method of an object is a name too: `pathlib:Path.exists` gets the path as its first argument.

// The files of `log` name this package as all others do that `test-kit/port.py` writes.
extern crate self as ferrmes_stdlib;

mod arguments;
pub mod atexit;
mod base64;
mod callers;
mod clock;
pub mod code;
mod collections;
mod contextlib;
mod copy;
mod datetime;
mod descriptors;
pub mod environ;
mod errors;
mod faulthandler;
mod fcntl;
mod fnmatch;
mod forms;
mod functools;
mod hashlib;
mod inspect;
mod io;
mod ipaddress;
mod iterate;
mod itertools;
pub mod json;
mod log;
mod member;
mod operator;
mod os;
mod os_path;
mod pathlib;
mod prelude;
mod psutil;
mod queue;
mod random;
mod re;
mod record;
mod shutil;
mod signal;
pub mod socket;
mod sqlite3;
mod stat;
mod streams;
mod subprocess;
pub mod sys;
mod system;
mod tempfile;
mod texts;
mod time;
mod traceback;
mod types;
pub mod urllib_parse;
mod weakref;

use ferrmes_objects::Names;

/// All lists of names, for [`ferrmes_objects::World::new`].
pub static NAMES: &[Names] = &[
    atexit::NAMES,
    base64::NAMES,
    callers::NAMES,
    collections::NAMES,
    contextlib::NAMES,
    copy::NAMES,
    datetime::NAMES,
    environ::NAMES,
    faulthandler::NAMES,
    fcntl::NAMES,
    fnmatch::NAMES,
    functools::NAMES,
    hashlib::NAMES,
    inspect::NAMES,
    io::NAMES,
    ipaddress::NAMES,
    itertools::NAMES,
    json::NAMES,
    log::NAMES[0],
    log::NAMES[1],
    operator::NAMES,
    os::NAMES,
    os_path::NAMES,
    pathlib::NAMES,
    psutil::NAMES,
    psutil::WORDS,
    queue::NAMES,
    random::NAMES,
    re::NAMES,
    shutil::NAMES,
    signal::NAMES,
    sqlite3::ALL[0],
    sqlite3::ALL[1],
    socket::CONSTANTS,
    socket::NAMES,
    socket::CONSTANTS,
    socket::NAMES,
    signal::NAMES,
    sqlite3::ALL[0],
    sqlite3::ALL[1],
    socket::CONSTANTS,
    socket::NAMES,
    socket::CONSTANTS,
    socket::NAMES,
    signal::NAMES,
    sqlite3::ALL[0],
    sqlite3::ALL[1],
    stat::NAMES,
    streams::NAMES,
    subprocess::NAMES,
    sys::NAMES,
    system::ERRNO,
    system::NAMES,
    tempfile::NAMES,
    texts::NAMES,
    time::NAMES,
    traceback::NAMES,
    types::NAMES,
    urllib_parse::NAMES,
    weakref::NAMES,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    #[test]
    fn no_name_is_there_twice() {
        let mut names = HashSet::new();
        for (name, _) in super::NAMES.iter().copied().flatten() {
            assert!(names.insert(*name), "{name}");
        }
    }
}
