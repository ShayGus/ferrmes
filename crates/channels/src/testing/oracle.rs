//! Optional generated cases run the pinned Python reference locally. After
//! fixing a difference, keep the minimized case in the recorded suite.

use std::{
    cell::RefCell,
    io::{BufRead as _, BufReader, Write as _},
    os::unix::process::CommandExt as _,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use proptest::{
    prelude::*,
    test_runner::{TestError, TestRunner},
};
use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
use serde_json::Value;

pub(crate) struct Oracle {
    process: Child,
    output: BufReader<ChildStdout>,
    home: tempfile::TempDir,
}

impl Oracle {
    pub(crate) fn start(script: &str, arguments: &[&str]) -> Self {
        let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-kit");
        let scratch = kit.parent().unwrap().join("target/channel-kit/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let home = tempfile::Builder::new()
            .prefix("channel-oracle-")
            .tempdir_in(scratch)
            .unwrap();
        let mut process = Command::new(kit.join("venv/bin/python"))
            .current_dir(&kit)
            .process_group(0)
            .arg("-B")
            .arg(script)
            .args(arguments)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HERMES_HOME", home.path())
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .env("HERMES_DISABLE_LAZY_INSTALLS", "1")
            .env("UV_OFFLINE", "1")
            .env("PIP_NO_INDEX", "1")
            .env("PYTHONHASHSEED", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("test-kit/venv could not run {script}: {error}"));
        Self {
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
            home,
        }
    }

    pub(crate) fn answer(&mut self, case: &Value) -> Value {
        writeln!(self.process.stdin.as_mut().unwrap(), "{case}").unwrap();
        let mut line = String::new();
        let count = self.output.read_line(&mut line).unwrap();
        assert!(count > 0, "the reference exited before answering {case}");
        serde_json::from_str(&line)
            .unwrap_or_else(|error| panic!("invalid reference answer {line:?}: {error}"))
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        // EOF lets the recorder exit its Python temporary-directory contexts.
        // An early failure can leave a child running after the recorder exits.
        drop(self.process.stdin.take());
        let pid = Pid::from_raw(i32::try_from(self.process.id()).unwrap()).unwrap();
        for signal in [None, Some(Signal::TERM), Some(Signal::KILL)] {
            if let Some(signal) = signal
                && let Err(error) = kill_process_group(pid, signal)
                && error != rustix::io::Errno::SRCH
            {
                eprintln!("cannot signal recorder group {pid:?}: {error}");
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if matches!(self.process.try_wait(), Ok(Some(_)))
                    && test_kill_process_group(pid) == Err(rustix::io::Errno::SRCH)
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.home.disable_cleanup(true);
        eprintln!(
            "test recorder group {pid:?} failed to exit, kept {}",
            self.home.path().display()
        );
    }
}

pub(crate) fn compare_generated(
    strategy: impl Strategy<Value = Value>,
    oracle: Oracle,
    answer: impl Fn(&Value) -> Value,
) {
    let reference = RefCell::new(oracle);
    let config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    let result = TestRunner::new(config).run(&strategy, |case| {
        let expected = reference.borrow_mut().answer(&case);
        let received = answer(&case);
        if received != expected {
            return Err(TestCaseError::fail(format!(
                "Rust {received}\nHermes {expected}"
            )));
        }
        Ok(())
    });
    match result {
        Ok(()) => {}
        Err(TestError::Fail(message, case)) => panic!("{message}\n\n{case}"),
        Err(TestError::Abort(reason)) => panic!("{reason}"),
    }
}
