//! Process termination for a watchdog that cannot wait for application shutdown handlers.

/// Ends the process without invoking shutdown handlers, as `os._exit` does in Hermes.
#[expect(unsafe_code, reason = "_exit takes only a status and cannot return")]
pub fn exit(code: u8) -> ! {
    unsafe { libc::_exit(i32::from(code)) }
}

#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
mod stacks;

#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
pub use stacks::before_exit as capture_stacks_before_exit;

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn capture_stacks_before_exit() -> std::io::Result<String> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "native thread stack capture",
    ))
}

#[cfg(all(
    test,
    any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
))]
mod tests {
    use std::{io::Write, process::Command, sync::mpsc, thread, time::Duration};

    // WD-005: native frames must come from another thread as well as the sampler.
    #[test]
    fn disk_watchdog_samples_a_parked_thread() {
        const CHILD: &str = "FERRMES_TEST_NATIVE_STACKS_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let result = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::disk_watchdog_samples_a_parked_thread",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert_eq!(result.status.code(), Some(75), "{result:?}");
            let dump = String::from_utf8(result.stdout).unwrap();
            assert!(
                dump.split("Thread ")
                    .filter(|stack| stack.contains("  0x"))
                    .count()
                    > 1,
                "{dump}"
            );
            return;
        }
        let (ready, waiting) = mpsc::channel();
        thread::spawn(move || {
            ready.send(()).unwrap();
            thread::park();
        });
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        thread::spawn(|| {
            thread::park_timeout(Duration::from_secs(10));
            super::exit(42);
        });
        let dump = super::capture_stacks_before_exit().unwrap();
        writeln!(std::io::stdout().lock(), "{dump}").unwrap();
        super::exit(75);
    }
}
