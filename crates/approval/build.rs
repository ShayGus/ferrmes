//! Tells the tests where libpython is: the file tools behind the gate link it. The library itself needs no Python, and
//! `pyo3-build-config` works only for a package that does.

use std::{env, error::Error, process::Command};

const ASK: &str = "import sysconfig; print(sysconfig.get_config_var('LIBDIR'))";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=PYO3_PYTHON");
    let python = env::var_os("PYO3_PYTHON").ok_or(".cargo/config.toml names no PYO3_PYTHON")?;
    let answer = Command::new(python).args(["-c", ASK]).output()?;
    if !answer.status.success() {
        return Err(String::from_utf8(answer.stderr)?.into());
    }
    let folder = String::from_utf8(answer.stdout)?;
    println!(
        "cargo::rustc-link-arg-tests=-Wl,-rpath,{}",
        folder.trim_end()
    );
    Ok(())
}
