//! The command line of `hermes_cli/subcommands/whatsapp.py` in Hermes v1.0.8.
//! The help and diagnostic text is covered by test-kit/HERMES-LICENSE.

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

use clap::Args;
use ferrmes_channels::WhatsAppChannel;

use super::USAGE;
use crate::gateway::{GatewayError, HomeSources};

pub(super) const HELP: &str = "usage: hermes whatsapp [-h] [--passkey-browser EXECUTABLE]

Configure WhatsApp and pair via QR code

options:
  -h, --help            show this help message and exit
  --passkey-browser EXECUTABLE
                        Local Chrome/Edge executable for interactive passkey
                        verification";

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
    pub(super) async fn run(self, home: HomeSources) -> Result<ExitCode, GatewayError> {
        let browser = match self.passkey_browser {
            None => None,
            Some(Some(path)) => Some(path),
            Some(None) => {
                eprintln!(
                    "usage: hermes whatsapp [-h] [--passkey-browser EXECUTABLE]\nhermes whatsapp: error: argument --passkey-browser: expected one argument"
                );
                return Ok(ExitCode::from(2));
            }
        };
        if !self.unexpected.is_empty() {
            let args = self.unexpected.join(std::ffi::OsStr::new(" "));
            eprintln!(
                "{USAGE}\nhermes: error: unrecognized arguments: {}",
                args.to_string_lossy()
            );
            return Ok(ExitCode::from(2));
        }
        Ok(WhatsAppChannel::setup(home.setup_path().await?, browser).await)
    }
}
