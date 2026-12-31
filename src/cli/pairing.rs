//! `hermes pairing`: the list of the people who asked for access, and the approval of the owner.
//!
//! The options, the help and the texts are those of `hermes_cli/subcommands/pairing.py` and `hermes_cli/pairing.py` of
//! Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{ffi::OsString, path::Path, path::PathBuf, process::ExitCode};

use clap::Args;

use super::argparse::{Arguments, Command, Stop, unknown};
use crate::gateway::{PairingError, PairingStore, start_log};

const ROOT: Command = Command {
    name: "ferrmes pairing",
    help: include_str!("pairing/help/pairing.txt"),
    options: &[],
    words: &[],
};
const LIST: Command = Command {
    name: "ferrmes pairing list",
    help: include_str!("pairing/help/list.txt"),
    options: &[],
    words: &[],
};
const APPROVE: Command = Command {
    name: "ferrmes pairing approve",
    help: include_str!("pairing/help/approve.txt"),
    options: &[],
    words: &[("platform", &[]), ("request-id|code", &[])],
};
const REVOKE: Command = Command {
    name: "ferrmes pairing revoke",
    help: include_str!("pairing/help/revoke.txt"),
    options: &[],
    words: &[("platform", &[]), ("user_id", &[])],
};
const CLEAR_PENDING: Command = Command {
    name: "ferrmes pairing clear-pending",
    help: include_str!("pairing/help/clear-pending.txt"),
    options: &[],
    words: &[],
};

type Run = fn(&PairingStore, &Arguments) -> Result<(), PairingError>;

#[derive(Debug, Args)]
pub(super) struct Options {
    #[arg(hide = true, allow_hyphen_values = true)]
    words: Vec<OsString>,
}

impl Options {
    pub(super) async fn run(self, home: PathBuf) -> Result<ExitCode, String> {
        let (run, arguments) = match parse(self.words) {
            Ok(action) => action,
            Err(stop) => return Ok(stop.end()),
        };
        start_log(&home).await;
        let work = move || run_in(&home, run, &arguments);
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        Ok(ExitCode::SUCCESS)
    }
}

fn run_in(home: &Path, run: Run, arguments: &Arguments) -> Result<(), PairingError> {
    run(&PairingStore::of_command(home)?, arguments)
}

fn parse(words: Vec<OsString>) -> Result<(Run, Arguments), Stop> {
    let is_action = |word: &OsString| !word.to_string_lossy().starts_with('-');
    let at = words.iter().position(is_action).unwrap_or(words.len());
    let mut before = words;
    let mut words = before.split_off(at).into_iter();
    let before = ROOT.parse(before)?.unknown;
    let name = words.next();
    let (command, run): (&Command, Run) = match name.as_deref().map(|name| name.to_string_lossy()) {
        None => (&ROOT, usage),
        Some(name) => match &*name {
            "list" => (&LIST, list),
            "approve" => (&APPROVE, approve),
            "revoke" => (&REVOKE, revoke),
            "clear-pending" => (&CLEAR_PENDING, clear_pending),
            name => {
                return Err(Stop::Mistake(format!(
                    "ferrmes pairing: '{name}' is not a `ferrmes pairing` command.\nRun `ferrmes pairing --help` to see all commands."
                )));
            }
        },
    };
    let mut arguments = command.parse(words)?;
    arguments.unknown.splice(..0, before);
    if arguments.unknown.is_empty() {
        Ok((run, arguments))
    } else {
        Err(unknown(&arguments.unknown))
    }
}

#[expect(clippy::unnecessary_wraps, reason = "each action has this form")]
fn usage(_: &PairingStore, _: &Arguments) -> Result<(), PairingError> {
    println!("Usage: ferrmes pairing {{list|approve|revoke|clear-pending}}");
    println!("Run 'ferrmes pairing --help' for details.");
    Ok(())
}

fn list(store: &PairingStore, _: &Arguments) -> Result<(), PairingError> {
    let pending = store.list_pending()?;
    let approved = store.list_approved()?;
    if pending.is_empty() && approved.is_empty() {
        println!("No pairing data found. No one has tried to pair yet~");
        return Ok(());
    }
    if pending.is_empty() {
        println!("\n  No pending pairing requests.");
    } else {
        println!("\n  Pending Pairing Requests ({}):", pending.len());
        let row = |platform: &str, request: &str, user: &str, name: &str, age: &str| {
            println!("  {platform:<12} {request:<18} {user:<20} {name:<20} {age}");
        };
        row("Platform", "Request ID", "User ID", "Name", "Age");
        row("--------", "----------", "-------", "----", "---");
        for one in &pending {
            let request = Some(one.request_id.as_str()).filter(|id| !id.is_empty());
            row(
                &one.platform,
                request.unwrap_or("-"),
                &one.user_id,
                &one.user_name,
                &format!("{}m ago", one.age_minutes),
            );
        }
        println!("\n  Approve with: ferrmes pairing approve <platform> <request-id>");
        println!("  The code the bot DM'd the user also works if they relay it.");
    }
    if approved.is_empty() {
        println!("\n  No approved users.");
    } else {
        println!("\n  Approved Users ({}):", approved.len());
        let row = |platform: &str, user: &str, name: &str| {
            println!("  {platform:<12} {user:<20} {name:<20}");
        };
        row("Platform", "User ID", "Name");
        row("--------", "-------", "----");
        for one in &approved {
            row(&one.platform, &one.user_id, &one.user_name);
        }
    }
    println!();
    Ok(())
}

fn platform_of(arguments: &Arguments) -> String {
    arguments.word(0).to_lowercase().trim().to_owned()
}

fn approve(store: &PairingStore, arguments: &Arguments) -> Result<(), PairingError> {
    let platform = platform_of(arguments);
    let code = arguments.word(1).trim();
    let approved = if PairingStore::is_request_id(code) {
        store.approve_request(&platform, code)?
    } else {
        store.approve_code(&platform, code)?
    };
    if let Some(user) = approved {
        let id = user.user_id;
        let shown = if user.user_name.is_empty() {
            id
        } else {
            format!("{} ({id})", user.user_name)
        };
        println!("\n  Approved! User {shown} on {platform} can now use the bot~");
        println!("  They'll be recognized automatically on their next message.\n");
    } else if let Some(seconds) = store.lockout_seconds(&platform) {
        println!(
            "\n  Platform '{platform}' is locked out after too many failed approval attempts."
        );
        println!("  Lockout clears in ~{} minute(s).", seconds / 60);
        println!(
            "  To reset sooner, delete the '_lockout:{platform}' entry from ~/.hermes/platforms/pairing/_rate_limits.json\n"
        );
    } else {
        println!(
            "\n  Pairing request or code '{code}' not found or expired for platform '{platform}'."
        );
        println!("  Run 'ferrmes pairing list' to see pending requests.\n");
    }
    Ok(())
}

fn revoke(store: &PairingStore, arguments: &Arguments) -> Result<(), PairingError> {
    let platform = platform_of(arguments);
    let user = arguments.word(1);
    if store.revoke(&platform, user)? {
        println!("\n  Revoked access for user {user} on {platform}.\n");
    } else {
        println!("\n  User {user} not found in approved list for {platform}.\n");
    }
    Ok(())
}

fn clear_pending(store: &PairingStore, _: &Arguments) -> Result<(), PairingError> {
    match store.clear_pending()? {
        0 => println!("\n  No pending requests to clear.\n"),
        count => println!("\n  Cleared {count} pending pairing request(s).\n"),
    }
    Ok(())
}
