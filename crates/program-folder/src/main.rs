//! `ferrmes-program-folder FOLDER` makes the folder in which ferrmes runs, with the programs that `cargo build` made.

use std::{env, error::Error, path::Path, process::ExitCode};

use ferrmes_program_folder::{Programs, make};

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let (Some(folder), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: ferrmes-program-folder FOLDER");
        return ExitCode::from(2);
    };
    match run(folder.as_ref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ferrmes-program-folder: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(folder: &Path) -> Result<(), Box<dyn Error>> {
    // Cargo puts all programs of a build into one folder.
    let built = env::current_exe()?;
    let [ferrmes, python] = ["ferrmes", "ferrmes-python"].map(|name| built.with_file_name(name));
    for program in [&ferrmes, &python] {
        if !program.exists() {
            return Err(
                format!("{} is missing. Run `cargo build` first", program.display()).into(),
            );
        }
    }
    let folder = make(
        folder,
        Programs {
            ferrmes: &ferrmes,
            python: &python,
        },
    )?;
    println!("{}", folder.hermes().display());
    Ok(())
}
