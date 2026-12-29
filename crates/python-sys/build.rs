//! Compiles the module `_sqlite3` of Python against the SQLite that rusqlite builds.

use std::{env, error::Error, path::PathBuf};

/// The version of the code in `cpython`. That code uses private headers of Python, which another version may change.
const PYTHON: &str = "3.14.9";
const ASK: &str = "import platform, sysconfig; print(platform.python_version(), sysconfig.get_path('include'), sep='\\n')";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=cpython");
    println!("cargo::rerun-if-changed=python.sh");
    println!("cargo::rerun-if-changed=src/open.c");
    println!("cargo::rerun-if-changed=src/gil.c");

    let answer = pyo3_build_config::get().run_python_script(ASK)?;
    let (version, headers) = answer
        .trim_end()
        .split_once('\n')
        .ok_or("Python did not say where its headers are")?;
    if version != PYTHON {
        return Err(format!(
            "this package needs Python {PYTHON}, and PYO3_PYTHON is Python {version}"
        )
        .into());
    }
    let headers = PathBuf::from(headers);
    let sqlite = env::var("DEP_SQLITE3_INCLUDE")?;

    let mut module = cc::Build::new();
    module
        .files([
            "cpython/_sqlite/blob.c",
            "cpython/_sqlite/connection.c",
            "cpython/_sqlite/cursor.c",
            "cpython/_sqlite/microprotocols.c",
            "cpython/_sqlite/module.c",
            "cpython/_sqlite/prepare_protocol.c",
            "cpython/_sqlite/row.c",
            "cpython/_sqlite/statement.c",
            "cpython/_sqlite/util.c",
        ])
        .include(&sqlite)
        .include(&headers)
        .include(headers.join("internal"))
        .define("Py_BUILD_CORE_MODULE", "1")
        .define("PY_SQLITE_ENABLE_LOAD_EXTENSION", "1")
        // libpython has a function with the old name.
        .define("PyInit__sqlite3", "ferrmes_PyInit__sqlite3")
        .define("sqlite3_open_v2", "ferrmes_sqlite3_open_v2")
        .warnings(false)
        .compile("ferrmes_sqlite3_module");
    cc::Build::new()
        .file("src/open.c")
        .include(&sqlite)
        .compile("ferrmes_sqlite3_open");

    cc::Build::new()
        .file("src/gil.c")
        .include(&headers)
        .include(headers.join("internal"))
        .compile("ferrmes_python_gil");

    pyo3_build_config::add_libpython_rpath_link_args();
    Ok(())
}
