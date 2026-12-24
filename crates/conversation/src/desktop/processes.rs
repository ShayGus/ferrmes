//! The programs of a screen: whether they run, and how they end.

use std::time::{Duration, Instant};

use ferrmes_commands::function;
use procfs::process::{ProcState, Process};
use rustix::{
    io::Errno,
    process::{Pid, Signal, kill_process, kill_process_group, test_kill_process_group},
};
use serde_json::Value;
use tokio::time::sleep;

use crate::{
    rules::{Call, Rule, live::Live, macros::plain},
    step::{Step, except},
};

pub const RULES: &[Rule] = &[
    plain!("bots.desktop.runtime:_pid_alive", &[], |call, pid: i32| {
        is_alive(pid)
    }),
    plain!(
        "bots.desktop.runtime:_create_time",
        &[],
        |call, pid: i32| start(pid)
    ),
    function!("bots.desktop.runtime:_kill_group_then_wait", |call| {
        let (group, pid): (Option<i32>, i32) = (call.get("pgid")?, call.get("pid")?);
        let grace: f64 = call.get("grace")?;
        end(&near(&call), group, pid, grace).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "bots.desktop.runtime:os.waitpid")
}

/// Whether the program runs. One that ended, and whose parent does not know it yet, does not run.
pub(super) fn is_alive(pid: i32) -> bool {
    let state = Process::new(pid).and_then(|process| process.stat()?.state());
    state.is_ok_and(|state| state != ProcState::Zombie)
}

/// When the program started, in seconds since 1970. With the number it names one program.
#[expect(clippy::cast_precision_loss, reason = "the numbers are far below 2^52")]
pub(super) fn start(pid: i32) -> Option<f64> {
    let ticks = Process::new(pid).ok()?.stat().ok()?.starttime;
    let boot = procfs::boot_time_secs().ok()?;
    Some(ticks as f64 / procfs::ticks_per_second() as f64 + boot as f64)
}

/// The command of a program with its arguments.
pub(super) fn command(pid: i32) -> Option<Vec<String>> {
    Process::new(pid).ok()?.cmdline().ok()
}

/// The first program whose command is the right one.
pub(super) fn find(is_it: impl Fn(&[String]) -> bool) -> Option<i32> {
    let all = procfs::process::all_processes().ok()?;
    let mut numbers = all.flatten().map(|process| process.pid());
    numbers.find(|pid| command(*pid).is_some_and(|command| is_it(&command)))
}

/// Ends the group of programs, or the one program: first it asks, and after `grace` seconds it does not ask.
pub(super) async fn end(near: &Live<'_>, group: Option<i32>, pid: i32, grace: f64) -> Step<()> {
    let group = group.and_then(Pid::from_raw);
    let Some(one) = Pid::from_raw(pid) else {
        return Ok(());
    };
    let send = |signal: Signal| match group {
        Some(group) => kill_process_group(group, signal).ok(),
        None => kill_process(one, signal).ok(),
    };
    // The first program of the group often ends before the others.
    let is_left = || match group {
        Some(group) => test_kill_process_group(group) != Err(Errno::SRCH),
        None => is_alive(pid),
    };
    // The program that started it must take its result, or it stays in the list of programs.
    let take = async || {
        let result = near.call::<Value>("", (pid, 1)).await;
        except(result).map(|_| ())
    };
    send(Signal::TERM);
    let start = Instant::now();
    let time = Duration::try_from_secs_f64(grace).unwrap_or_default();
    loop {
        take().await?;
        if !is_left() {
            return Ok(());
        }
        if start.elapsed() >= time {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    send(Signal::KILL);
    sleep(Duration::from_millis(100)).await;
    take().await
}
