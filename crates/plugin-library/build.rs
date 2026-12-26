//! Builds the package again when a file of the library is added or removed. `include_dir!` sees only changes in the files
//! that it has.

fn main() {
    println!("cargo::rerun-if-changed=library");
}
