//! Tells the programs where libpython is.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // In the folder of ferrmes, see crates/program-folder. This place comes first.
    #[cfg(target_os = "linux")]
    println!("cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN/../lib");
    // For the programs in `target`, on the computer that built them.
    pyo3_build_config::add_libpython_rpath_link_args();
}
