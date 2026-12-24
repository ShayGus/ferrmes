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
pub use errors::os_error;
mod faulthandler;
mod fcntl;
mod fnmatch;
mod forms;
mod functools;
mod gettext;
mod hashlib;
mod inspect;
mod io;
mod ipaddress;
mod iterate;
mod itertools;
pub mod json;
mod member;
mod operator;
mod os;
mod os_path;
mod packages;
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
pub mod streams;
mod structs;
mod subprocess;
pub mod sys;
mod system;
mod tempfile;
mod texts;
mod time;
mod traceback;
mod types;
mod unicodedata;
pub mod urllib_parse;
mod weakref;
mod written;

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
    gettext::NAMES,
    hashlib::NAMES,
    inspect::NAMES,
    io::NAMES,
    ipaddress::NAMES,
    itertools::NAMES,
    json::NAMES,
    operator::NAMES,
    os::NAMES,
    os_path::NAMES,
    packages::NAMES,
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
    sqlite3::ALL[2],
    socket::CONSTANTS,
    socket::NAMES,
    stat::NAMES,
    structs::NAMES,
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
    unicodedata::NAMES,
    urllib_parse::NAMES,
    weakref::NAMES,
    written::NAMES[0],
    written::NAMES[1],
    written::NAMES[2],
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
