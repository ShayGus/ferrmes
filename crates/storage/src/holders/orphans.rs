//! Ends programs of the desktop app that nobody uses any more.

#[cfg(not(target_os = "linux"))]
use std::{path::Path, time::Duration};

#[cfg(not(target_os = "linux"))]
use super::Holder;

/// Hermes starts such a program for the desktop app with `serve --port 0`. If the app ends and the program stays, it
/// would stop each repair of the search indexes. This ends the ones that have no parent, that nobody talks to, and that
/// are old enough. Returns their numbers.
#[cfg(not(target_os = "linux"))]
pub(crate) fn end_orphans(_database: &Path, _holders: &[Holder], _min_age: Duration) -> Vec<u32> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub(crate) use linux::end_orphans;

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        path::{Component, Path, PathBuf},
        thread,
        time::{Duration, Instant},
    };

    use procfs::{
        Current, ProcError, ProcResult, Uptime,
        net::TcpState,
        process::{FDTarget, Process},
        ticks_per_second,
    };
    use rustix::process::{Pid, Signal, kill_process};

    use crate::files::{LOG, SHARED_MEMORY, beside};

    use super::super::{Holder, commands::command_line, foreign::deleted_path};

    const TIME_TO_END: Duration = Duration::from_millis(1500);

    pub(crate) fn end_orphans(database: &Path, holders: &[Holder], min_age: Duration) -> Vec<u32> {
        let orphans = certain_holders(database, holders).into_iter();
        let orphans = orphans.filter_map(|pid| {
            let process = Process::new(i32::try_from(pid).ok()?).ok()?;
            let is_orphan = Facts::of(pid, &process).is_ok_and(|facts| facts.is_orphan(min_age));
            is_orphan.then_some((pid, process))
        });
        end(orphans.collect())
    }

    /// Asks the programs to end, and stops the ones that do not. Returns the ones that it could ask.
    fn end(mut programs: Vec<(u32, Process)>) -> Vec<u32> {
        programs.retain(|(_, process)| send(process, Signal::TERM));
        let ended = programs.iter().map(|(pid, _)| *pid).collect();
        wait_for_end(&mut programs);
        programs.retain(|(_, process)| send(process, Signal::KILL));
        wait_for_end(&mut programs);
        ended
    }

    /// The programs that have a file of the database open for sure.
    fn certain_holders(database: &Path, holders: &[Holder]) -> Vec<u32> {
        let absolute = std::path::absolute(database).unwrap_or_else(|_| database.to_owned());
        let mut database = PathBuf::new();
        for part in absolute.components() {
            if part == Component::ParentDir {
                database.pop();
            } else {
                database.push(part);
            }
        }
        let files: [PathBuf; 3] = [
            database.clone(),
            beside(&database, LOG),
            beside(&database, SHARED_MEMORY),
        ];
        let mut pids = Vec::new();
        for holder in holders {
            let file = Path::new(&holder.file);
            let file = deleted_path(file).unwrap_or(file);
            if let Some(pid) = holder.pid
                && files.iter().any(|known| known == file)
                && !pids.contains(&pid)
            {
                pids.push(pid);
            }
        }
        pids
    }

    /// What must be right before a program is ended.
    struct Facts {
        parent: i32,
        age: Duration,
        is_for_desktop: bool,
        has_client: bool,
    }

    impl Facts {
        fn of(pid: u32, process: &Process) -> ProcResult<Self> {
            let stat = process.stat()?;
            let started = start_time(stat.starttime, ticks_per_second());
            Ok(Self {
                parent: stat.ppid,
                age: Uptime::current()?.uptime_duration().saturating_sub(started),
                is_for_desktop: command_line(pid).is_some_and(|line| is_for_desktop(&line)),
                has_client: has_client(process)?,
            })
        }

        fn is_orphan(&self, min_age: Duration) -> bool {
            matches!(self.parent, 0 | 1)
                && self.age >= min_age
                && self.is_for_desktop
                && !self.has_client
        }
    }

    fn start_time(ticks: u64, rate: u64) -> Duration {
        let nanos = (ticks % rate) * 1_000_000_000 / rate;
        Duration::from_secs(ticks / rate) + Duration::from_nanos(nanos)
    }

    fn is_for_desktop(arguments: &[String]) -> bool {
        let has_command = arguments
            .iter()
            .any(|argument| argument == "serve" || argument == "dashboard");
        let has_free_port = arguments
            .array_windows()
            .any(|[name, value]| name == "--port" && value == "0")
            || arguments.iter().any(|argument| {
                argument
                    .strip_prefix("--port=")
                    .is_some_and(|value| value.trim() == "0")
            });
        has_command && has_free_port
    }

    /// Whether the program has an open connection of the network.
    fn has_client(process: &Process) -> ProcResult<bool> {
        let mut sockets = Vec::new();
        for file in process.fd()? {
            let Ok(file) = file else { return Ok(true) };
            if let FDTarget::Socket(number) = file.target {
                sockets.push(number);
            }
        }
        let ipv4 = process.tcp()?;
        let ipv6 = match process.tcp6() {
            // This system has no IPv6.
            Err(ProcError::NotFound(_)) => Vec::new(),
            connections => connections?,
        };
        Ok(ipv4
            .into_iter()
            .chain(ipv6)
            .filter(|connection| connection.state == TcpState::Established)
            .any(|connection| sockets.contains(&connection.inode)))
    }

    /// Another program can have the number of one that ended, so this asks first if the same one is still there.
    fn send(process: &Process, signal: Signal) -> bool {
        process.is_alive()
            && Pid::from_raw(process.pid).is_some_and(|pid| kill_process(pid, signal).is_ok())
    }

    /// Waits for some time, and keeps only the programs that are still there.
    fn wait_for_end(programs: &mut Vec<(u32, Process)>) {
        let deadline = Instant::now() + TIME_TO_END;
        loop {
            programs.retain(|(_, process)| process.is_alive());
            if programs.is_empty() || Instant::now() >= deadline {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{
            io::{BufRead, BufReader},
            net::{TcpListener, TcpStream},
            process::{Command, Stdio},
        };

        use crate::testing::wait_for_name;

        use super::*;

        /// The rules are those of `_is_ephemeral_port_zero_backend` in Hermes.
        #[test]
        fn only_a_command_with_a_free_port_is_for_the_desktop() {
            for (line, expected) in [
                ("hermes serve --port 0", true),
                ("hermes dashboard --x --port 0 --y", true),
                ("hermes serve --port=0", true),
                ("hermes --port 0 serve", true),
                ("hermes serve --port 8080", false),
                ("hermes serve --port=00", false),
                ("hermes serve --port", false),
                ("hermes serve 0", false),
                ("hermes serve --ports 0", false),
                ("hermes gateway --port 0", false),
                ("", false),
            ] {
                let words: Vec<_> = line.split(' ').map(str::to_owned).collect();
                assert_eq!(is_for_desktop(&words), expected, "{line}");
            }
            let spaces = ["serve", "--port= 0 "].map(str::to_owned);
            assert!(is_for_desktop(&spaces));
        }

        #[test]
        fn a_program_is_ended_only_if_nobody_needs_it() {
            let min_age = Duration::from_mins(1);
            let orphan = || Facts {
                parent: 1,
                age: min_age,
                is_for_desktop: true,
                has_client: false,
            };
            assert!(orphan().is_orphan(min_age));
            assert!(
                Facts {
                    parent: 0,
                    ..orphan()
                }
                .is_orphan(min_age)
            );
            for needed in [
                Facts {
                    parent: 2,
                    ..orphan()
                },
                Facts {
                    age: Duration::from_secs(61)
                        .checked_sub(start_time(101, 100))
                        .unwrap(),
                    ..orphan()
                },
                Facts {
                    is_for_desktop: false,
                    ..orphan()
                },
                Facts {
                    has_client: true,
                    ..orphan()
                },
            ] {
                assert!(!needed.is_orphan(min_age));
            }
        }

        #[test]
        fn only_a_program_with_a_file_of_the_database_is_ended() {
            let holder = |pid, file: &str| Holder {
                pid,
                file: file.into(),
            };
            let holders = [
                holder(Some(3), "/home/state.db-wal (deleted)"),
                holder(Some(3), "/home/state.db"),
                holder(Some(2), "/home/state.db-shm"),
                holder(Some(4), "/other/state.db"),
                holder(Some(5), "uninspectable holder: hermes serve"),
                holder(None, "/home/state.db"),
            ];
            let database = Path::new("/home/state.db");
            assert_eq!(certain_holders(database, &holders), [3, 2]);
            assert_eq!(
                certain_holders(Path::new("/home/profile/../state.db"), &holders),
                [3, 2]
            );
        }

        #[test]
        fn a_parent_step_in_the_database_name_does_not_follow_a_link() -> std::io::Result<()> {
            let home = tempfile::tempdir()?;
            let work = home.path().join("work");
            let data = home.path().join("data");
            std::fs::create_dir(&work)?;
            std::fs::create_dir_all(data.join("sub"))?;
            std::os::unix::fs::symlink(data.join("sub"), work.join("link"))?;
            let database = work.join("link/../state.db");
            for suffix in ["", "-wal (deleted)", "-shm (deleted)"] {
                let holder = |pid, folder: &Path| Holder {
                    pid: Some(pid),
                    file: beside(&folder.join("state.db"), suffix).into_os_string(),
                };
                let holders = [holder(1, &data), holder(2, &work)];
                assert_eq!(certain_holders(&database, &holders), [2]);
            }
            Ok(())
        }

        #[test]
        fn only_the_exact_native_path_counts_as_a_holder() {
            use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

            let path = Path::new(OsStr::from_bytes(b"/home/\xff/state.db"));
            let holders = [Holder {
                pid: Some(42),
                file: beside(path, "-shm (deleted)").into_os_string(),
            }];
            assert_eq!(certain_holders(path, &holders), [42]);
            let lossy = path.to_string_lossy();
            assert_eq!(certain_holders(Path::new(&*lossy), &holders), [0_u32; 0]);
        }

        #[test]
        fn the_system_says_what_a_program_does() {
            let own_pid = std::process::id();
            let own = Process::myself().unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            // A program that waits for clients has none yet.
            assert!(!Facts::of(own_pid, &own).unwrap().has_client);
            let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let facts = Facts::of(own_pid, &own).unwrap();
            assert!(facts.has_client);
            assert!(!facts.age.is_zero() && facts.age < Duration::from_hours(1));

            let mut child = Command::new("sh")
                .args(["-c", "read line", "serve", "--port", "0"])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let process = Process::new(child.id().cast_signed()).unwrap();
            wait_for_name(child.id(), "sh");
            let facts = Facts::of(child.id(), &process).unwrap();
            assert_eq!(facts.parent, own_pid.cast_signed());
            assert!(facts.is_for_desktop && !facts.has_client);
            drop(child.stdin.take());
            child.wait().unwrap();
        }

        #[test]
        fn a_program_that_does_not_end_is_stopped() {
            let mut children = [
                "echo; read line",
                "trap '' TERM; echo; while :; do sleep 0.1; done",
            ]
            .map(|script| {
                let mut child = Command::new("sh")
                    .args(["-c", script])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut output = BufReader::new(child.stdout.take().unwrap());
                output.read_line(&mut String::new()).unwrap();
                child
            });
            let programs = children.iter().map(|child| {
                let process = Process::new(child.id().cast_signed()).unwrap();
                (child.id(), process)
            });
            let pids: Vec<_> = children.iter().map(std::process::Child::id).collect();
            assert_eq!(end(programs.collect()), pids);
            for child in &mut children {
                assert!(child.try_wait().unwrap().is_some());
            }
        }
    }
}
