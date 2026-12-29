//! The command `python` in the folder of ferrmes. `sys.executable` names it.

use std::process::ExitCode;

fn main() -> ExitCode {
    ferrmes_python_sys::run_command()
}
