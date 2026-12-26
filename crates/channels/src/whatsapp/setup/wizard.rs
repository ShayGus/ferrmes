//! Wording from `hermes_cli/main_platform_setup.py` (see `hermes/whatsapp_LICENSE`).
use std::io::{self, BufRead, Write};

use serde_json::Value;

use super::environment::Environment;
use crate::whatsapp::{
    s,
    settings::{Mode, list},
};

const CHOOSE: &str = "
How will you use WhatsApp with Hermes?

  1. Separate bot number (recommended)
     People message the bot's number directly — cleanest experience.
     Requires a second phone number with WhatsApp installed on a device.

  2. Personal number (self-chat)
     You message yourself to talk to the agent.
     Quick to set up, but the UX is less intuitive.
";

const BOT: &str = "  ✓ Mode: separate bot number

  ┌─────────────────────────────────────────────────┐
  │  Getting a second number for the bot:           │
  │                                                 │
  │  Easiest: Install WhatsApp Business (free app)  │
  │  on your phone with a second number:            │
  │    • Dual-SIM: use your 2nd SIM slot            │
  │    • Google Voice: free US number (voice.google) │
  │    • Prepaid SIM: $3-10, verify once            │
  │                                                 │
  │  WhatsApp Business runs alongside your personal │
  │  WhatsApp — no second phone needed.             │
  └─────────────────────────────────────────────────┘";

const CUSTOMER: &str = "
  ⚠ This bot answers anyone and has no home channel. Before opening it to customers, see
    https://hermes-agent.nousresearch.com/docs/user-guide/messaging/whatsapp/#customer-facing-bot";

pub(super) struct Terminal<'a> {
    pub(super) input: &'a mut dyn BufRead,
    pub(super) output: &'a mut dyn Write,
}

impl Terminal<'_> {
    pub(super) fn ask(&mut self, prompt: &str) -> io::Result<Option<String>> {
        write!(self.output, "{prompt}")?;
        self.output.flush()?;
        let mut answer = String::new();
        match self.input.read_line(&mut answer) {
            Ok(0) => Ok(None),
            Ok(_) => Ok(Some(answer.trim().to_owned())),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn confirm(&mut self, prompt: &str) -> io::Result<bool> {
        Ok(self
            .ask(prompt)?
            .is_some_and(|answer| matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes")))
    }

    fn mode(&mut self, env: &mut Environment) -> io::Result<Option<Mode>> {
        let current = env.value("WHATSAPP_MODE");
        if !current.is_empty() {
            let mode = if current == "bot" {
                Mode::Bot
            } else {
                Mode::SelfChat
            };
            let label = if mode == Mode::Bot {
                "separate bot number"
            } else {
                "personal number (self-chat)"
            };
            writeln!(self.output, "\n✓ Mode: {label}")?;
            return Ok(Some(mode));
        }
        writeln!(self.output, "{CHOOSE}")?;
        let Some(choice) = self.ask("  Choose [1/2]: ")? else {
            writeln!(self.output, "\nSetup cancelled.")?;
            return Ok(None);
        };
        if choice == "1" {
            env.save("WHATSAPP_MODE", "bot")?;
            writeln!(self.output, "{BOT}")?;
            Ok(Some(Mode::Bot))
        } else {
            env.save("WHATSAPP_MODE", "self-chat")?;
            writeln!(self.output, "  ✓ Mode: personal number (self-chat)")?;
            Ok(Some(Mode::SelfChat))
        }
    }

    fn allowlist(&mut self, env: &mut Environment, mode: Mode) -> io::Result<()> {
        let users = env.value("WHATSAPP_ALLOWED_USERS");
        let update = !users.is_empty();
        if update {
            writeln!(self.output, "✓ Allowed users: {users}")?;
            if !self.confirm("\n  Update allowed users? [y/N] ")? {
                return Ok(());
            }
        } else {
            writeln!(self.output)?;
        }
        let prompt = match (mode, update) {
            (Mode::Bot, true) => "  Phone numbers that can message the bot (comma-separated): ",
            (Mode::Bot, false) => {
                writeln!(self.output, "  Who should be allowed to message the bot?")?;
                "  Phone numbers (comma-separated, or * for anyone): "
            }
            (Mode::SelfChat, _) => "  Your phone number (e.g. 15551234567): ",
        };
        if let Some(phone) = self.ask(prompt)?.filter(|s| !s.is_empty()) {
            env.save("WHATSAPP_ALLOWED_USERS", &phone.replace(' ', ""))?;
            let label = if update {
                "Updated to"
            } else {
                "Allowed users set"
            };
            writeln!(self.output, "  ✓ {label}: {phone}")?;
        } else if !update {
            writeln!(
                self.output,
                "  ⚠ No allowlist — the agent will respond to ALL incoming messages"
            )?;
        }
        Ok(())
    }

    pub(super) fn configure(&mut self, env: &mut Environment) -> io::Result<Option<Mode>> {
        let Some(mode) = self.mode(env)? else {
            return Ok(None);
        };
        writeln!(self.output)?;
        if env.value("WHATSAPP_ENABLED").eq_ignore_ascii_case("true") {
            writeln!(self.output, "✓ WhatsApp is already enabled")?;
        }
        self.allowlist(env, mode)?;
        if mode == Mode::Bot && customer_facing(env) {
            writeln!(self.output, "{CUSTOMER}")?;
        }
        Ok(Some(mode))
    }
}

fn customer_facing(env: &Environment) -> bool {
    let ids = env
        .extra
        .get("allow_from")
        .or_else(|| env.extra.get("allowFrom"))
        .map_or_else(
            || list(&Value::String(env.value("WHATSAPP_ALLOWED_USERS").into())),
            list,
        );
    let open = matches!(
        env.value("WHATSAPP_ALLOW_ALL_USERS")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "true" | "1" | "yes" | "on"
    );
    (ids.contains("*") || open)
        && env.value("WHATSAPP_HOME_CHANNEL").trim().is_empty()
        && env
            .extra
            .get("home_channel")
            .is_none_or(|v| s(&v["chat_id"]).trim().is_empty())
}

pub(super) fn instructions(mode: Mode) {
    println!("\n{}", "─".repeat(50));
    if mode == Mode::Bot {
        println!(
            "📱 Open WhatsApp (or WhatsApp Business) on the\n   phone with the BOT's number, then scan:"
        );
    } else {
        println!("📱 Open WhatsApp on your phone, then scan:");
    }
    println!(
        "\n   Settings → Linked Devices → Link a Device\n{}\n",
        "─".repeat(50)
    );
}

pub(super) fn success(mode: Mode) {
    println!(
        "✓ WhatsApp paired successfully!\n\n  Next steps:\n    1. Start the gateway:  hermes gateway"
    );
    if mode == Mode::Bot {
        println!(
            "    2. Send a message to the bot's WhatsApp number\n    3. The agent will reply automatically\n\n  Tip: Agent responses are prefixed with '☤ Hermes Agent'"
        );
    } else {
        println!(
            "    2. Open WhatsApp → Message Yourself\n    3. Type a message — the agent will reply\n\n  Tip: Agent responses are prefixed with '☤ Hermes Agent'\n  so you can tell them apart from your own messages."
        );
    }
    println!("\n  Or install as a service: hermes gateway install");
}
