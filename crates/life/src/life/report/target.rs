//! Where the reports go. The address has a password in it, which goes into the head of each request instead.

use percent_encoding::percent_decode_str;

use crate::{
    address::Address,
    pattern::Pattern,
    python::{str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const NAME: &str = "GATEWAY_STATUS_REPORT_URL";
/// The part of the address with the password.
const PASSWORD: &str = "t";
const TARGET: &str = "gateway.status_report.target:ReportTarget";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.target:report_target_from_env",
        |call| async {
            let near = Live::name(call, "gateway.status_report.target:os.environ");
            let names = Live::optional(call, "environ").unwrap_or(near);
            let given = str_of(&names.call("get", (NAME, "")).await?);
            let given = strip(&given);
            if given.is_empty() {
                return Ok(None);
            }
            let target = names.other("gateway.status_report.target:_parse");
            let target = target.make("", [given]).await?;
            if target.is_none() {
                tracing::warn!(
                    "status report: ignoring malformed {NAME} (want an absolute https URL whose `{PASSWORD}` query \
                     parameter holds the credential)"
                );
            }
            Ok::<_, HermesError>(target)
        }
    ),
    flow!(
        "gateway.status_report.target:_parse",
        |call, stamped: String| async {
            let Some(parts) = split(&stamped) else {
                return Ok(None);
            };
            Live::name(call, TARGET).make("", parts).await
        }
    ),
];

/// The address without the password, and the password. The other parts stay as they are, letter for letter.
fn split(address: &str) -> Option<(String, String)> {
    /// Another text could end the line in the head of the request and begin a new one.
    static TOKEN: Pattern = Pattern::new(r"[A-Za-z0-9._~+/-]+=*", "");
    let parts = Address::parse(address)?;
    let has_port = parts.port().ok()? != Some(0);
    let has_user = parts.place.contains('@');
    if parts.scheme != "https" || parts.host().is_none() || has_user || !has_port {
        return None;
    }
    let (mut passwords, mut rest) = (Vec::new(), Vec::new());
    for pair in parts.query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=').unwrap_or((pair, "")) {
            (PASSWORD, value) => passwords.push(value),
            _ => rest.push(pair),
        }
    }
    let [password] = passwords[..] else {
        return None;
    };
    let password = percent_decode_str(password).decode_utf8_lossy();
    TOKEN.fits(&password)?;
    let mut whole = format!("https://{}", parts.place);
    if !parts.path.is_empty() && !parts.path.starts_with('/') {
        whole.push('/');
    }
    whole += &parts.path;
    if !rest.is_empty() {
        whole = format!("{whole}?{}", rest.join("&"));
    }
    Some((whole, password.into_owned()))
}
