//! The setup that asks for what Meta shows about the account. It saves each answer at once and does not try the
//! connection, because the gateway and the public address start only after it.
//!
//! Ported from `plugins/platforms/whatsapp_cloud/setup_wizard.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

mod check;
mod prompt;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeMap,
    io::{self, IsTerminal as _, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use ferrmes_storage::disk_space::{disk_notice, no_space_error};
use tokio::task::spawn_blocking;

use self::{
    check::Check,
    prompt::{Answers, Terminal},
};
use super::WhatsAppBusinessChannel;
use crate::{
    env_file::{env_values, save_env_value},
    python::{is_whitespace, strip},
    whatsapp::setup::needs_terminal,
};

const LINE: &str = "──────────────────────────────────────────────────";

const START: &str = "
❖ WhatsApp Business Cloud API Setup
==================================================

This wizard configures ferrmes to talk to WhatsApp via Meta's
official Cloud API. It's the production-grade path:

  • No QR codes, no Node.js bridge subprocess
  • Stable connection — no account-ban risk
  • Business account required (not personal WhatsApp)
  • Public webhook URL required (Cloudflare Tunnel, ngrok,
    or your own reverse proxy with TLS)

If you don't have a Meta app set up yet, follow these steps
FIRST, then come back and re-run this wizard:

  1. https://developers.facebook.com/apps → Create App
     → 'Connect with customers through WhatsApp'
  2. App Dashboard → WhatsApp → API Setup
  3. Click 'Generate access token' (temp 24h token is fine to
     start; switch to a System User permanent token later)
";

const ALLOWLIST: &str = "
  Who is allowed to message the bot? (Comma-separated phone
  numbers with country code, no '+' / spaces / dashes. Use '*'
  to allow anyone — only safe if you've also configured Meta's
  recipient whitelist for app-development mode.)
";

/// A question for one value, and what stands around it.
struct Step {
    /// The line above the question. Without it, the question belongs to the step before.
    title: Option<&'static str>,
    variable: &'static str,
    label: &'static str,
    check: Check,
    help: &'static str,
    secret: Option<Secret>,
    /// What the person reads without a value.
    missing: Option<&'static str>,
    is_needed: bool,
}

struct Secret {
    /// So many characters of the value of now stand in the question.
    shown: usize,
    saved: &'static str,
    kept: &'static str,
}

const ACCOUNT: [Step; 3] = [
    Step {
        title: Some("STEP 1 — Phone Number ID"),
        variable: "WHATSAPP_CLOUD_PHONE_NUMBER_ID",
        label: "Phone Number ID",
        check: check::phone_number_id,
        help: "Found in: App Dashboard → WhatsApp → API Setup, in the
'Send and receive messages' section.
Look BELOW the 'From' dropdown — there's a 'Phone number ID'
line with the value (15-17 digits, e.g. '7794189252778687').
It is NOT the phone number itself (+1 555-...). That's the
single most common setup mistake.",
        secret: None,
        missing: Some("\n✗ Phone Number ID is required. Aborting."),
        is_needed: true,
    },
    Step {
        title: Some("STEP 2 — Access Token"),
        variable: "WHATSAPP_CLOUD_ACCESS_TOKEN",
        label: "Access Token",
        check: check::access_token,
        help: "Two options for getting one:

  (a) TEMP — App Dashboard → WhatsApp → API Setup →
      'Generate access token' button. Lasts 24 hours.
      Fine for testing today; you'll have to regenerate
      tomorrow.

  (b) PERMANENT (production) — System User token. One-time
      setup, never expires:
      • business.facebook.com → Settings → System users →
        Add → Admin role
      • Assign Assets → your app (Manage app), your
        WhatsApp account (Manage WABAs)
      • Generate token → expiration: Never → permissions:
        business_management, whatsapp_business_messaging,
        whatsapp_business_management

Tokens start with 'EAA'.",
        secret: Some(Secret {
            shown: 15,
            saved: "  ✓ Saved (token hidden)",
            kept: "  ✓ Keeping existing token",
        }),
        missing: Some("\n✗ Access Token is required. Aborting."),
        is_needed: true,
    },
    Step {
        title: Some("STEP 3 — App Secret (required for webhook signature verification)"),
        variable: "WHATSAPP_CLOUD_APP_SECRET",
        label: "App Secret",
        check: check::app_secret,
        help: "Found in: App Dashboard → Settings → Basic →
'App secret' field (click 'Show', enter your Facebook password).

If 'Show' doesn't appear, you may need Admin role on the app.
It's a 32-character lowercase hex string.

Without the App Secret, inbound webhook POSTs are refused
with HTTP 503 (we can't verify they actually came from Meta).",
        secret: Some(Secret {
            shown: 8,
            saved: "  ✓ Saved (secret hidden)",
            kept: "  ✓ Keeping existing App Secret",
        }),
        missing: Some(
            "\n⚠ Skipping App Secret — inbound webhooks will be refused\n   until you set WHATSAPP_CLOUD_APP_SECRET manually.",
        ),
        is_needed: false,
    },
];

const APP_ID: Step = Step {
    title: Some("STEP 4 — App ID & WABA ID (optional; WABA ID binds inbound webhooks)"),
    variable: "WHATSAPP_CLOUD_APP_ID",
    label: "App ID (optional, press Enter to skip)",
    check: check::app_id,
    help: "Found in: App Dashboard → Settings → Basic → 'App ID' at the
top of the page. Numeric, ~15-16 digits.
Not required for messaging — useful only for analytics later.",
    secret: None,
    missing: None,
    is_needed: false,
};

const BUSINESS_ID: Step = Step {
    title: None,
    variable: "WHATSAPP_CLOUD_WABA_ID",
    label: "WABA ID (optional, press Enter to skip)",
    check: check::business_id,
    help: "WhatsApp Business Account ID. Found in: App Dashboard →
WhatsApp → API Setup, near the top — 'WhatsApp Business
Account ID'. Numeric, ~15+ digits.
When set, inbound webhooks must match this business account.",
    secret: None,
    missing: None,
    is_needed: false,
};

impl WhatsAppBusinessChannel {
    /// Asks for the settings of an account and saves them in the profile.
    pub async fn setup(home: PathBuf) -> ExitCode {
        if !io::stdin().is_terminal() {
            eprintln!("{}", needs_terminal("whatsapp-cloud"));
            return ExitCode::FAILURE;
        }
        let folder = home.clone();
        let asked = spawn_blocking(move || {
            Wizard {
                variables: read_variables(&folder)?,
                home: &folder,
                answers: &mut Terminal::open()?,
                output: &mut io::stdout(),
            }
            .run()
        });
        match asked.await.map_err(io::Error::other).flatten() {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) if no_space_error(&error) => {
                let notice = disk_notice(&home, "This command could not finish.", None);
                eprintln!("Error: {notice}");
                ExitCode::FAILURE
            }
            Err(error) => {
                eprintln!("Error: {error}");
                ExitCode::FAILURE
            }
        }
    }
}

/// Reads `.env` and the process environment with `get_env_value` precedence: the process environment wins over `.env`.
fn read_variables(home: &Path) -> io::Result<BTreeMap<String, String>> {
    let env: BTreeMap<_, _> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let mut values = env_values(home, &env)?;
    if let Some(dir) = crate::python::managed_dir() {
        values.extend(env_values(&dir, &env)?);
    }
    values.extend(env);
    Ok(values)
}

struct Wizard<'a> {
    home: &'a Path,
    variables: BTreeMap<String, String>,
    answers: &'a mut dyn Answers,
    output: &'a mut dyn Write,
}

impl Wizard<'_> {
    /// Returns whether the account has what it needs (`run_whatsapp_cloud_setup`).
    fn run(&mut self) -> io::Result<bool> {
        self.say(START)?;
        let answer = self.answer("Press Enter to continue, or Ctrl+C to abort... ")?;
        if answer.is_none() {
            self.say("\nSetup cancelled.")?;
            return Ok(false);
        }
        self.say("")?;
        for step in &ACCOUNT {
            let value = self.take(step)?;
            if value.is_none() && step.is_needed {
                return Ok(false);
            }
            self.say("")?;
        }
        self.take(&APP_ID)?;
        let business_id = self.take(&BUSINESS_ID)?;
        self.say("")?;
        let token = self.verify_token()?;
        self.allowlist()?;
        self.say(&next_steps(&token, business_id.as_deref()))?;
        Ok(true)
    }

    fn say(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.output, "{text}")
    }

    fn title(&mut self, title: &str) -> io::Result<()> {
        writeln!(self.output, "{LINE}\n{title}\n{LINE}")
    }

    fn answer(&mut self, question: &str) -> io::Result<Option<String>> {
        self.output.flush()?;
        let answer = self.answers.line(question)?;
        Ok(answer.map(|answer| strip(&answer).to_owned()))
    }

    fn of_now(&self, variable: &str) -> Option<String> {
        let value = self.variables.get(variable);
        value.filter(|value| !value.is_empty()).cloned()
    }

    fn save(&self, variable: &str, value: &str) -> io::Result<()> {
        save_env_value(self.home, variable, value)
    }

    /// One step. Returns the value that counts after it.
    fn take(&mut self, step: &Step) -> io::Result<Option<String>> {
        if let Some(title) = step.title {
            self.title(title)?;
        }
        let of_now = self.of_now(step.variable);
        let shown = of_now.as_ref().map(|value| match &step.secret {
            Some(secret) => first(value, secret.shown) + "...",
            None => value.clone(),
        });
        for line in step.help.lines() {
            writeln!(self.output, "  {line}")?;
        }
        if let Some(value) = self.valid(step, shown.as_deref())? {
            self.save(step.variable, &value)?;
            match &step.secret {
                Some(secret) => self.say(secret.saved)?,
                None => writeln!(self.output, "  ✓ Saved: {value}")?,
            }
            return Ok(Some(value));
        }
        match (&of_now, &step.secret) {
            (Some(_), Some(secret)) => self.say(secret.kept)?,
            (Some(value), None) => writeln!(self.output, "  ✓ Keeping existing: {value}")?,
            (None, _) => {
                if let Some(missing) = step.missing {
                    self.say(missing)?;
                }
            }
        }
        Ok(of_now)
    }

    /// Asks until the answer can be right. `None`: the person gives none (`_prompt_validated`).
    fn valid(&mut self, step: &Step, shown: Option<&str>) -> io::Result<Option<String>> {
        let shown = shown.map_or_default(|value| format!(" [{value}]"));
        let question = format!("  → {}{shown}", step.label);
        let mut tries = 0;
        loop {
            self.output.flush()?;
            let answer = if step.secret.is_some() {
                self.answers
                    .secret(&format!("{question} (input hidden): "))?
            } else {
                self.answers.line(&format!("{question}: "))?
            };
            let Some(answer) = answer else {
                self.say("")?;
                return Ok(None);
            };
            let answer = strip(&answer);
            if answer.is_empty() {
                return Ok(None);
            }
            let Err(reason) = (step.check)(answer) else {
                return Ok(Some(answer.to_owned()));
            };
            writeln!(self.output, "    ✗ {reason}")?;
            tries += 1;
            if tries == 3 {
                let again = self.answer("    Try again, or press Enter to skip: ")?;
                if again.is_none_or(|again| again.is_empty()) {
                    return Ok(None);
                }
                tries = 0;
            }
        }
    }

    /// The word that Meta says when it checks the address (`_step_verify_token`).
    fn verify_token(&mut self) -> io::Result<String> {
        const VARIABLE: &str = "WHATSAPP_CLOUD_VERIFY_TOKEN";
        self.title("STEP 5 — Verify Token (auto-generated)")?;
        let of_now = self.of_now(VARIABLE);
        if let Some(token) = &of_now {
            let start = first(token, 8);
            writeln!(
                self.output,
                "  An existing verify token is already set ({start}...)."
            )?;
            let answer = self.answer("  Generate a new one? [y/N]: ")?;
            let wants_new =
                answer.is_some_and(|answer| ["y", "yes"].contains(&&*answer.to_lowercase()));
            if !wants_new {
                self.say("  ✓ Keeping existing verify token")?;
                self.say(COPY_TOKEN)?;
                return Ok(token.clone());
            }
        }
        let token = BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        self.save(VARIABLE, &token)?;
        let label = if of_now.is_some() {
            "New verify token"
        } else {
            "Generated"
        };
        writeln!(self.output, "  ✓ {label}: {token}")?;
        self.say(COPY_TOKEN)?;
        Ok(token)
    }

    /// Who may write (`_step_allowlist`).
    fn allowlist(&mut self) -> io::Result<()> {
        const VARIABLE: &str = "WHATSAPP_CLOUD_ALLOWED_USERS";
        self.title("STEP 6 — Recipient Allowlist")?;
        self.say(ALLOWLIST)?;
        let of_now = self.of_now(VARIABLE).unwrap_or_default();
        let shown = if of_now.is_empty() {
            String::new()
        } else {
            format!(" [{of_now}]")
        };
        let answer = self.answer(&format!("  → Allowed users{shown}: "))?;
        let people =
            answer.map_or_default(|answer| if answer.is_empty() { of_now } else { answer });
        if people.is_empty() {
            self.say("  ⚠ No allowlist — every inbound message will be denied.\n    Re-run this wizard or set WHATSAPP_CLOUD_ALLOWED_USERS manually.")?;
        } else {
            let people = people.split(',').filter(|one| !strip(one).is_empty());
            let people: Vec<String> = people
                .map(|one| one.replace(|sign| is_whitespace(sign) || "-+".contains(sign), ""))
                .collect();
            let people = people.join(",");
            self.save(VARIABLE, &people)?;
            writeln!(self.output, "  ✓ Saved: {people}")?;
        }
        self.say("")
    }
}

const COPY_TOKEN: &str = "
  → COPY THIS TOKEN NOW. You'll paste it into Meta's webhook
    configuration dialog (next step).
";

fn first(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

fn next_steps(token: &str, business_id: Option<&str>) -> String {
    let (query, choose) = match business_id {
        Some(id) => (format!("?waba_id={id}"), ""),
        None => (
            String::new(),
            "        (select your WhatsApp Business Account on that page)\n",
        ),
    };
    format!(
        "{LINE}
SETUP COMPLETE — Next steps
{LINE}

  ferrmes needs a public HTTPS URL to receive WhatsApp messages.
  The recommended path is Cloudflare Tunnel (free, no port
  forwarding, no DNS setup).

    1. Install cloudflared (one-time, if you don't have it):
         Windows:  winget install Cloudflare.cloudflared
         macOS:    brew install cloudflared
         Linux:    https://github.com/cloudflare/cloudflared/releases

       Alternatives: ngrok, or your own domain + reverse proxy
       with TLS.

    2. Start the tunnel in a separate terminal:
         cloudflared tunnel --url http://localhost:8090
       Note the printed https://<random>.trycloudflare.com URL.

    3. Start the ferrmes gateway in another terminal:
         ferrmes gateway run

    4. Verify your local config is reachable. From a third
       terminal, with the tunnel URL substituted:

         curl 'https://YOUR-TUNNEL.trycloudflare.com/whatsapp/webhook?\\
               hub.mode=subscribe&hub.verify_token={token}&\\
               hub.challenge=hello'

       Expected: HTTP 200 with body 'hello'.
       Also try: curl https://YOUR-TUNNEL.trycloudflare.com/health
       (should return JSON with verify_token_configured: true).

    5. Configure Meta to point at your tunnel:
         App Dashboard → WhatsApp → Configuration → Edit webhook
         Callback URL: <tunnel-url>/whatsapp/webhook
         Verify Token: {token}
         → Click 'Verify and save'
         → Then 'Manage' webhook fields → subscribe to 'messages'

    6. Add your phone to Meta's recipient list:
         App Dashboard → WhatsApp → API Setup → 'To' →
         'Manage phone number list'

    7. DM the bot's test number from your phone.

{LINE}
Optional: polish your bot's WhatsApp profile
{LINE}

  WhatsApp shows a display name and profile picture for your bot
  in every chat header and contact list. These are set in Meta's
  Business Manager, not via this wizard — but here's where to do
  it once you're up and running:

    • Display name + profile picture:
        https://business.facebook.com/wa/manage/phone-numbers/{query}
{choose}        Display-name changes go through a ~24-48h Meta review.

    • About, description, website, hours, business category:
        Same page → click your phone number → 'Edit profile'.

    • Verified badge (the green check):
        Requires Meta's business verification process —
        Business Manager → Security Center → Start Verification.
"
    )
}
