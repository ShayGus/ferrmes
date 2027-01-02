//! The command line of `hermes_cli/subcommands/whatsapp.py` in Hermes v1.0.8.
//! The help and diagnostic text is covered by test-kit/HERMES-LICENSE.

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

use clap::Args;
use ferrmes_channels::{WhatsAppBusinessChannel, WhatsAppChannel};

use super::USAGE;

pub(super) const HELP: &str = "usage: ferrmes whatsapp [-h] [--passkey-browser EXECUTABLE]

Configure WhatsApp and pair via QR code

options:
  -h, --help            show this help message and exit
  --passkey-browser EXECUTABLE
                        Local Chrome/Edge executable for interactive passkey
                        verification";

pub(super) const BUSINESS_HELP: &str = "usage: ferrmes whatsapp-cloud [-h]

Configure the official Meta WhatsApp Business Cloud API adapter (Business
account required, public webhook URL required). Distinct from `ferrmes
whatsapp` which sets up the Baileys bridge for personal accounts.

options:
  -h, --help  show this help message and exit";

#[derive(Debug, Args)]
pub(super) struct Setup {
    #[expect(
        clippy::option_option,
        reason = "clap distinguishes an absent flag, a missing argument and an explicit path"
    )]
    #[arg(long, value_name = "EXECUTABLE", num_args = 0..=1, overrides_with = "passkey_browser")]
    passkey_browser: Option<Option<PathBuf>>,
    #[arg(hide = true, allow_hyphen_values = true)]
    unexpected: Vec<OsString>,
}

impl Setup {
    pub(super) async fn run(self, home: PathBuf) -> ExitCode {
        let browser = match self.passkey_browser {
            None => None,
            Some(Some(path)) => Some(path),
            Some(None) => {
                eprintln!(
                    "usage: ferrmes whatsapp [-h] [--passkey-browser EXECUTABLE]\nferrmes whatsapp: error: argument --passkey-browser: expected one argument"
                );
                return ExitCode::from(2);
            }
        };
        match refusal_of(&self.unexpected) {
            Some(refusal) => refusal,
            None => WhatsAppChannel::setup(home, browser).await,
        }
    }
}

#[derive(Debug, Args)]
pub(super) struct BusinessSetup {
    #[arg(hide = true, allow_hyphen_values = true)]
    unexpected: Vec<OsString>,
}

impl BusinessSetup {
    pub(super) async fn run(self, home: PathBuf) -> ExitCode {
        match refusal_of(&self.unexpected) {
            Some(refusal) => refusal,
            None => WhatsAppBusinessChannel::setup(home).await,
        }
    }
}

fn refusal_of(unexpected: &[OsString]) -> Option<ExitCode> {
    if unexpected.is_empty() {
        return None;
    }
    let args = unexpected.join(std::ffi::OsStr::new(" "));
    eprintln!(
        "{USAGE}\nferrmes: error: unrecognized arguments: {}",
        args.to_string_lossy()
    );
    Some(ExitCode::from(2))
}
