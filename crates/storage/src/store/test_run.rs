//! Keeps a test run away from the real database of the user.
//!
//! A test sets a home of its own in the environment. If it starts a program without this environment, the program would
//! write the chats of the test into the real file. So a program of a test run cannot open that file. The rules are those
//! of `_state/guard.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    env,
    path::{Component, Path},
    sync::LazyLock,
};

use crate::{StoreError, files::resolved};

/// Lets a test open the real database.
const BYPASS: &str = "HERMES_STATE_DB_GUARD_BYPASS";
/// Pytest sets the first two, and the tests of Hermes the last one.
const TEST_RUNS: [&str; 3] = [
    "PYTEST_CURRENT_TEST",
    "PYTEST_VERSION",
    "HERMES_TEST_ISOLATION",
];
const PYTEST: [&str; 4] = ["pytest", "py.test", "pytest.exe", "py.test.exe"];
/// The program that runs all tests of Hermes. It counts only as the script of a Python: an editor can have the same name
/// in its command line.
const TEST_RUNNER: &str = "run_tests_parallel.py";

pub(super) fn check(database: &Path) -> Result<(), StoreError> {
    let is_set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    if is_set(BYPASS) || !(TEST_RUNS.into_iter().any(is_set) || *IN_PYTEST) {
        return Ok(());
    }
    let Some(home) = env::home_dir() else {
        return Ok(());
    };
    let root = resolved(&home.join(".hermes"));
    // Python takes `~` as the home here.
    let path = match database.strip_prefix("~") {
        Ok(rest) => resolved(&home.join(rest)),
        Err(_) => resolved(database),
    };
    if is_real(&path, &root) {
        return Err(StoreError::TestRun { path, root });
    }
    Ok(())
}

/// Whether the file is in the home of the user, or in the one of a profile. A test can use other folders in there.
fn is_real(database: &Path, root: &Path) -> bool {
    let Some(Ok(folder)) = database.parent().map(|folder| folder.strip_prefix(root)) else {
        return false;
    };
    let mut parts = folder.components();
    match parts.next() {
        None => true,
        Some(first) => {
            first == Component::Normal("profiles".as_ref())
                && parts.next().is_some()
                && parts.next().is_none()
        }
    }
}

/// Whether a parent of this program is a test run. This stays true when somebody clears the environment.
static IN_PYTEST: LazyLock<bool> = LazyLock::new(|| parents().any(is_pytest));

/// A program whose command line nobody can read is no test run.
fn is_pytest(pid: u32) -> bool {
    arguments(pid).is_some_and(|arguments| is_test_run(&arguments))
}

/// The numbers of the program that started this one, of the one that started that, and so on. Only Linux and macOS give
/// them here.
fn parents() -> impl Iterator<Item = u32> {
    std::iter::successors(Some(std::process::id()), |pid| parent(*pid)).skip(1)
}

fn parent(pid: u32) -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        let process = procfs::process::Process::new(i32::try_from(pid).ok()?);
        let parent = process.ok()?.stat().ok()?.ppid;
        u32::try_from(parent).ok().filter(|pid| *pid != 0)
    }
    #[cfg(target_os = "macos")]
    {
        macos::parent(pid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}

fn arguments(pid: u32) -> Option<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        macos::arguments(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::holders::command_line(pid)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use libproc::{
        bsd_info::BSDInfo,
        proc_pid::pidinfo,
        processes::{ProcFilter, pids_by_type},
    };
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    /// The system says nothing about a program of another user, such as `login` or `sudo`. But it lists the children of
    /// each program.
    pub(super) fn parent(pid: u32) -> Option<u32> {
        let parent = match pidinfo::<BSDInfo>(i32::try_from(pid).ok()?, 0) {
            Ok(info) => Some(info.pbi_ppid),
            Err(_) => pids_by_type(ProcFilter::All)
                .ok()?
                .into_iter()
                .find(|ppid| {
                    pids_by_type(ProcFilter::ByParentProcess { ppid: *ppid })
                        .is_ok_and(|children| children.contains(&pid))
                }),
        };
        parent.filter(|parent| *parent != 0)
    }

    pub(super) fn arguments(pid: u32) -> Option<Vec<String>> {
        let pid = Pid::from_u32(pid);
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            false,
            ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
        );
        let arguments = system.process(pid)?.cmd().iter();
        let arguments = arguments.map(|argument| argument.to_string_lossy().into_owned());
        Some(arguments.collect())
    }
}

fn is_test_run(arguments: &[String]) -> bool {
    let name = |argument: &str| {
        let argument = argument.trim_matches('"').trim_matches('\'');
        let name = argument.rsplit(['/', '\\']).next();
        name.unwrap_or_default().to_lowercase()
    };
    // A program can write a title in place of its arguments. `psutil` splits it only on Linux.
    let names: Vec<_> = match arguments {
        [title] if cfg!(not(target_os = "macos")) => title.split(' ').map(name).collect(),
        arguments => arguments.iter().map(|argument| name(argument)).collect(),
    };
    if names.iter().any(|name| PYTEST.contains(&name.as_str())) {
        return true;
    }
    let Some((program, rest)) = names.split_first() else {
        return false;
    };
    let script = rest.iter().find(|name| !name.starts_with('-'));
    program.starts_with("python") && script.is_some_and(|script| script == TEST_RUNNER)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::{fs::symlink, process::CommandExt},
        process::Command,
    };

    use crate::testing::{FILE, result_of_work, working_program};

    use super::*;

    /// The lines are those of `test_live_db_guard_ancestry.py` of Hermes.
    #[test]
    fn a_test_run_has_a_known_command_line() {
        for (line, expected) in [
            (&["/usr/bin/python", "-m", "pytest", "tests/"][..], true),
            (&["/venv/bin/pytest", "-q"], true),
            (&[r"C:\venv\Scripts\pytest.exe", "-q"], true),
            (&["/usr/bin/py.test", "tests/"], true),
            (&["pytest tests/a.py"], cfg!(target_os = "linux")),
            (
                &[
                    "/venv/bin/python",
                    "/repo/scripts/run_tests_parallel.py",
                    "-q",
                ],
                true,
            ),
            (&["python3.14", "-u", "scripts/run_tests_parallel.py"], true),
            (&["hermes", "gateway", "start"], false),
            (
                &[
                    "/usr/bin/python",
                    "-m",
                    "hermes_cli.main",
                    "sessions",
                    "list",
                ],
                false,
            ),
            (
                &[
                    "hermes",
                    "run",
                    "--file",
                    "/tmp/pytest-of-dev/test0/input.txt",
                ],
                false,
            ),
            (
                &[
                    "hermes",
                    "chat",
                    "-q",
                    "fix the timeout in scripts/run_tests_parallel.py",
                ],
                false,
            ),
            (&["nvim", "scripts/run_tests_parallel.py"], false),
            (
                &[
                    "/usr/bin/python",
                    "-m",
                    "hermes_cli.main",
                    "chat",
                    "-q",
                    "scripts/run_tests_parallel.py",
                ],
                false,
            ),
            (&["python3"], false),
            (&[], false),
        ] {
            let arguments: Vec<_> = line.iter().map(ToString::to_string).collect();
            assert_eq!(is_test_run(&arguments), expected, "{line:?}");
        }
    }

    /// A program of a user with this home. The environment says nothing about a test.
    fn opener(home: &Path, database: &str) -> Command {
        let mut program = working_program(&home.join(database), "open");
        for name in TEST_RUNS.into_iter().chain([BYPASS]) {
            program.env_remove(name);
        }
        program.env("HOME", home);
        program
    }

    fn user() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        for folder in ["profiles/work/tests", "worktrees/one"] {
            fs::create_dir_all(home.path().join(".hermes").join(folder)).unwrap();
        }
        home
    }

    /// The error has the text of Hermes.
    #[test]
    fn a_test_run_cannot_open_the_file_of_the_user() {
        let home = user();
        let home = home.path().canonicalize().unwrap();
        let real = home.join(".hermes");
        symlink(&real, home.join("link")).unwrap();
        for (name, database, path) in [
            (TEST_RUNS[0], ".hermes/state.db", "state.db"),
            (TEST_RUNS[1], ".hermes/state.db", "state.db"),
            (TEST_RUNS[2], ".hermes/state.db", "state.db"),
            (TEST_RUNS[2], ".hermes/other.db", "other.db"),
            (
                TEST_RUNS[2],
                ".hermes/profiles/work/state.db",
                "profiles/work/state.db",
            ),
            (
                TEST_RUNS[2],
                ".hermes/profiles/new/state.db",
                "profiles/new/state.db",
            ),
            (TEST_RUNS[2], "missing/../.hermes/state.db", "state.db"),
            (TEST_RUNS[2], "link/state.db", "state.db"),
        ] {
            let output = opener(&home, database).env(name, "1").output().unwrap();
            let error = result_of_work(output).unwrap_err();
            let expected = format!(
                "live-system guard: test attempted to open production state.db at {} (under real Hermes root {}). Tests \
                 must run against a temporary HERMES_HOME — pass an explicit tmp db_path or let the hermetic conftest \
                 redirect HERMES_HOME. If this test genuinely needs the live database, mark it with \
                 @pytest.mark.live_system_guard_bypass — or, for a spawned child process, export \
                 HERMES_STATE_DB_GUARD_BYPASS=1 in its environment.",
                real.join(path).display(),
                real.display(),
            );
            assert!(error.contains(&expected), "{error}");
            assert_eq!(fs::read_dir(&real).unwrap().count(), 2, "{database}");
            assert!(!real.join("profiles/new").exists());
        }
    }

    /// Python takes `~` as the home, and it follows a link also if its target is missing.
    #[test]
    fn another_name_for_the_file_of_the_user_does_not_help() {
        let assert_refused = |home: &Path, database: &Path| {
            let mut program = opener(home, "");
            program.env(FILE, database).env(TEST_RUNS[2], "1");
            let output = program.current_dir(home).output().unwrap();
            let error = result_of_work(output).unwrap_err();
            assert!(error.contains("live-system guard"), "{error}");
        };
        let home = user();
        assert_refused(home.path(), Path::new("~/.hermes/state.db"));
        assert_refused(home.path(), Path::new("~/.hermes/profiles/work/state.db"));
        let home = tempfile::tempdir().unwrap();
        let disk = home.path().join("disk");
        symlink(&disk, home.path().join(".hermes")).unwrap();
        assert_refused(home.path(), &home.path().join(".hermes/state.db"));
        assert_refused(home.path(), &disk.join("state.db"));
        assert!(!disk.exists());
    }

    /// `psutil` also knows the parent of a program of another user. `ps` can look at all of them.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_of_the_system_has_a_parent_too() {
        let output = Command::new("ps")
            .args(["-axo", "uid=,pid=,ppid="])
            .output();
        let output = String::from_utf8(output.unwrap().stdout).unwrap();
        // The first ones start with the system and stay.
        let [_, pid, expected] = output
            .lines()
            .map(|line| {
                let numbers = line
                    .split_whitespace()
                    .map(|number| number.parse().unwrap());
                <[u32; 3]>::try_from(numbers.collect::<Vec<_>>()).unwrap()
            })
            .find(|[user, pid, _]| *user == 0 && *pid > 1)
            .unwrap();
        assert_eq!(parent(pid), Some(expected));
        assert_eq!(parent(1), None);
    }

    #[test]
    fn a_program_that_nobody_can_read_is_no_test_run() {
        assert_eq!(arguments(u32::MAX), None);
        assert!(!is_pytest(u32::MAX));
    }

    #[test]
    fn a_test_run_can_open_each_other_file() {
        for database in [
            "state.db",
            ".hermes/worktrees/one/state.db",
            ".hermes/profiles/work/tests/state.db",
        ] {
            let home = user();
            let output = opener(home.path(), database)
                .env(TEST_RUNS[2], "1")
                .output();
            assert_eq!(result_of_work(output.unwrap()), Ok(()), "{database}");
        }
    }

    #[test]
    fn a_user_can_open_the_own_file_and_a_test_with_the_bypass_too() {
        for variables in [
            &[][..],
            &[(TEST_RUNS[0], ""), (TEST_RUNS[1], ""), (TEST_RUNS[2], "")],
            &[(TEST_RUNS[2], "1"), (BYPASS, "1")],
        ] {
            let home = user();
            let mut program = opener(home.path(), ".hermes/state.db");
            let output = program.envs(variables.iter().copied()).output().unwrap();
            assert_eq!(result_of_work(output), Ok(()), "{variables:?}");
        }
    }

    /// Somebody cleared the environment. The parent of the parent is the test run.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_program_of_a_test_run_is_known_by_its_parents() {
        let home = user();
        let runner = home.path().join("run_tests_parallel.py");
        fs::write(&runner, "sh -c '\"$@\"; exit $?' sh \"$@\"; exit $?").unwrap();
        for (name, bypass, is_refused) in [
            ("pytest", "", true),
            ("python3", "", true),
            ("editor", "", false),
            ("pytest", "1", false),
        ] {
            let program = opener(home.path(), ".hermes/state.db");
            let mut parent = Command::new("sh");
            parent.arg0(name).arg(&runner);
            parent.arg(program.get_program()).args(program.get_args());
            for (name, value) in program.get_envs() {
                match value {
                    Some(value) => parent.env(name, value),
                    None => parent.env_remove(name),
                };
            }
            let result = result_of_work(parent.env(BYPASS, bypass).output().unwrap());
            assert_eq!(result.is_err(), is_refused, "{name}: {result:?}");
        }
    }
}
