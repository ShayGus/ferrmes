//! `hermes sessions recover`.

use std::{
    cell::RefCell,
    fs,
    io::{self, Write as _},
    ops::ControlFlow,
    path::Path,
};

use ferrmes_storage::{
    CopyProgress, Recovery, RecoveryError, RecoveryReport, StoreError, inspect_for_recovery,
    recover, with_user_home,
};

use super::{Arguments, python_path};
use crate::{
    cli::terminal::{INTERRUPTED, Terminal, with_commas},
    gateway::CommandHome,
};

pub(super) fn run(home: &CommandHome, arguments: &Arguments, terminal: &Terminal) -> u8 {
    let path = |name| arguments.path(name).map(|path| python_path(&path));
    let source = path("--source").unwrap_or_default();
    let output = path("--output");
    let work_folder = path("--work-dir");
    let is_inspection = arguments.has("--inspect-only");
    let allow_partial = arguments.has("--allow-partial");
    let report_path = path("--report").or_else(|| {
        let output = output.as_deref().filter(|_| !is_inspection)?;
        let mut name = output.file_name()?.to_owned();
        name.push(".recovery.json");
        Some(output.with_file_name(name))
    });
    let mistake = if is_inspection && output.is_some() {
        Some("--output cannot be used with --inspect-only.".to_owned())
    } else if is_inspection && allow_partial {
        Some("--allow-partial cannot be used with --inspect-only.".to_owned())
    } else if !is_inspection && output.is_none() {
        Some("--output is required unless --inspect-only is used.".to_owned())
    } else {
        report_path
            .as_deref()
            .filter(|path| fs::symlink_metadata(with_user_home(path)).is_ok())
            .map(|path| format!("refusing to overwrite existing report: {}", path.display()))
    };
    if let Some(mistake) = mistake {
        println!("Error: {mistake}");
        return 2;
    }

    // Ctrl-C ends the work at a moment when the private copy of the file can go away.
    terminal.listen();
    let result = match &output {
        None => inspect_for_recovery(&source, work_folder.as_deref(), &home.options, &|| {
            go_on(terminal)
        }),
        Some(output) => {
            println!("Recovering canonical session data into a new database…");
            let recovery = Recovery {
                source: &source,
                output,
                work_folder: work_folder.as_deref(),
                chunk_size: arguments.integer("--chunk-size").unwrap_or(1000),
                allow_partial,
            };
            save(&recovery, home, terminal)
        }
    };
    let report = match result {
        Ok(report) => report,
        Err(RecoveryError::Stopped) => return INTERRUPTED,
        Err(RecoveryError::Store(error @ StoreError::UnknownProvider { .. })) => {
            return super::fail(&error);
        }
        Err(error) => {
            println!(
                "Error: session recovery failed: {error}\nThe supplied source database was not replaced or deleted."
            );
            return 1;
        }
    };
    match report_path.map(|path| report.save(&path)) {
        None => println!("{}", report.to_json()),
        Some(Ok(path)) => println!("Recovery report: {}", path.display()),
        Some(Err(error)) => {
            println!("Error: could not write recovery report: {error}");
            return 1;
        }
    }
    match &output {
        None => u8::from(!report.is_recoverable()),
        Some(output) => show_verdict(&report, output, allow_partial),
    }
}

fn go_on(terminal: &Terminal) -> ControlFlow<()> {
    if terminal.must_stop() {
        ControlFlow::Break(())
    } else {
        ControlFlow::Continue(())
    }
}

fn save(
    recovery: &Recovery<'_>,
    home: &CommandHome,
    terminal: &Terminal,
) -> Result<RecoveryReport, RecoveryError> {
    let progress = RefCell::new(Progress::default());
    let report = recover(recovery, &home.options, &|step| {
        if let Some(step) = step {
            progress.borrow_mut().show(step);
        }
        go_on(terminal)
    })?;
    progress.borrow().end_line();
    Ok(report)
}

/// One line for each table. It writes over itself.
#[derive(Default)]
struct Progress {
    table: Option<&'static str>,
}

impl Progress {
    fn show(&mut self, step: CopyProgress) {
        let table = step.table;
        if self.table != Some(table) {
            self.end_line();
            print!("  {table}: ");
            self.table = Some(table);
        }
        let total = step.total.map_or_else(String::new, |total| {
            format!("/{}", with_commas(total.unsigned_abs()))
        });
        print!("\r  {table}: {}{total}", with_commas(step.copied));
        io::stdout().flush().ok();
    }

    fn end_line(&self) {
        if self.table.is_some() {
            println!();
        }
    }
}

fn show_verdict(report: &RecoveryReport, output: &Path, allow_partial: bool) -> u8 {
    let output = output.display();
    if report.is_complete() {
        println!(
            "✓ Recovered database verified at: {output}\n  The active session database was not changed.\n  Review the \
             JSON report before installing this database."
        );
        return 0;
    }
    if !allow_partial || !report.is_verified() {
        println!(
            "✗ Recovery output did not pass every verification check.\n  Do not install it. Review the JSON report for \
             partial data or errors."
        );
        return 1;
    }
    if report.is_best_effort() {
        println!(
            "✓ BEST-EFFORT page-level salvage verified at: {output}\n  The source table schemas were unreadable; rows \
             were rebuilt from raw pages via sqlite3 .recover and mapped heuristically."
        );
    } else {
        println!("✓ Partial recovery output verified at: {output}");
    }
    println!(
        "  Recovered {} sessions and {} messages.\n  The active session database was not changed.\n  This output is \
         incomplete. Review every skipped range and orphan count in the JSON report before installing it.",
        with_commas(report.count("sessions")),
        with_commas(report.count("messages"))
    );
    0
}
